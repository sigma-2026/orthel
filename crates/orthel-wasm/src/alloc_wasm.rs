//! Clean-room, zero-dependency coalescing free-list allocator for `wasm32` `no_std`.
//!
//! Replaces `std`'s `dlmalloc` + `std::panicking` + `core::fmt` overhead (~30 KB)
//! with a compact textbook address-ordered first-fit coalescing allocator (~1.5 KB)
//! backed solely by baseline MVP `wasm32::memory_grow` (no SIMD or Reference Types).

#![cfg(target_arch = "wasm32")]

use core::alloc::{GlobalAlloc, Layout};
use core::arch::wasm32;
use core::cell::UnsafeCell;
use core::ptr;

const PAGE_SIZE: usize = 65_536;
const MIN_ALIGN: usize = 8;
const HEADER_SIZE: usize = core::mem::size_of::<FreeBlock>();
const MIN_SPLIT: usize = HEADER_SIZE + MIN_ALIGN;

#[repr(C, align(8))]
struct FreeBlock {
    /// Total byte size of this block INCLUDING the header.
    size: usize,
    next: *mut FreeBlock,
}

pub(crate) struct WasmFreeListAlloc {
    head: UnsafeCell<*mut FreeBlock>,
}

// SAFETY: WebAssembly linear-memory instances execute on a single thread.
unsafe impl Sync for WasmFreeListAlloc {}

impl WasmFreeListAlloc {
    pub(crate) const fn new() -> Self {
        Self {
            head: UnsafeCell::new(ptr::null_mut()),
        }
    }

    #[inline]
    fn align_up(val: usize, align: usize) -> usize {
        (val + align - 1) & !(align - 1)
    }

    /// Insert `block` into the address-ordered free list and coalesce adjacent neighbors.
    unsafe fn insert_and_coalesce(&self, block: *mut FreeBlock) {
        let head_ptr = self.head.get();
        let mut prev: *mut FreeBlock = ptr::null_mut();
        let mut cur = *head_ptr;

        while !cur.is_null() && (cur as usize) < (block as usize) {
            prev = cur;
            cur = (*cur).next;
        }

        // Coalesce with right neighbor (`cur`) if immediately adjacent.
        if !cur.is_null() && (block as usize) + (*block).size == (cur as usize) {
            (*block).size += (*cur).size;
            (*block).next = (*cur).next;
        } else {
            (*block).next = cur;
        }

        // Coalesce with left neighbor (`prev`) if immediately adjacent.
        if !prev.is_null() {
            if (prev as usize) + (*prev).size == (block as usize) {
                (*prev).size += (*block).size;
                (*prev).next = (*block).next;
            } else {
                (*prev).next = block;
            }
        } else {
            *head_ptr = block;
        }
    }

    /// Grow linear memory by enough 64 KiB WASM pages to satisfy `needed` bytes.
    unsafe fn grow_heap(&self, needed: usize) -> bool {
        let pages = needed.div_ceil(PAGE_SIZE).max(1);
        let prev_pages = wasm32::memory_grow(0, pages);
        if prev_pages == usize::MAX {
            return false;
        }
        let base = prev_pages * PAGE_SIZE;
        let total_bytes = pages * PAGE_SIZE;
        let block = base as *mut FreeBlock;
        (*block).size = total_bytes;
        (*block).next = ptr::null_mut();
        self.insert_and_coalesce(block);
        true
    }
}

unsafe impl GlobalAlloc for WasmFreeListAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let align = layout.align().max(MIN_ALIGN);
        // Reserve extra bytes when `align > MIN_ALIGN` so we can store the original block
        // pointer immediately before the aligned payload pointer.
        let extra_align = if align > MIN_ALIGN { align } else { 0 };
        let needed = Self::align_up(HEADER_SIZE + layout.size().max(1) + extra_align, MIN_ALIGN);

        for attempt in 0..2 {
            let head_ptr = self.head.get();
            let mut prev: *mut FreeBlock = ptr::null_mut();
            let mut cur = *head_ptr;

            while !cur.is_null() {
                let bsize = (*cur).size;
                if bsize >= needed {
                    let remainder = bsize - needed;
                    let next_free = if remainder >= MIN_SPLIT {
                        let split = ((cur as usize) + needed) as *mut FreeBlock;
                        (*split).size = remainder;
                        (*split).next = (*cur).next;
                        (*cur).size = needed;
                        split
                    } else {
                        (*cur).next
                    };

                    if prev.is_null() {
                        *head_ptr = next_free;
                    } else {
                        (*prev).next = next_free;
                    }

                    let raw_payload = (cur as usize) + HEADER_SIZE;
                    if align <= MIN_ALIGN {
                        return raw_payload as *mut u8;
                    }
                    // Store pointer to `cur` in the 4 bytes right before aligned return addr.
                    let aligned =
                        Self::align_up(raw_payload + core::mem::size_of::<usize>(), align);
                    *((aligned - core::mem::size_of::<usize>()) as *mut usize) = cur as usize;
                    return aligned as *mut u8;
                }
                prev = cur;
                cur = (*cur).next;
            }

            if attempt == 0 && !self.grow_heap(needed) {
                return ptr::null_mut();
            }
        }

        ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let align = layout.align().max(MIN_ALIGN);
        let block = if align <= MIN_ALIGN {
            ((ptr as usize) - HEADER_SIZE) as *mut FreeBlock
        } else {
            let stored = *((ptr as usize - core::mem::size_of::<usize>()) as *const usize);
            stored as *mut FreeBlock
        };
        self.insert_and_coalesce(block);
    }
}

#[global_allocator]
static ALLOCATOR: WasmFreeListAlloc = WasmFreeListAlloc::new();

#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    wasm32::unreachable()
}
