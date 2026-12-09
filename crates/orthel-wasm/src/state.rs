//! Encapsulated single-threaded WASM linear-memory response store and status codes.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

/// Layout succeeded; inspect `orthel_result_ptr` / `orthel_result_len`.
pub const STATUS_OK: u32 = 0;
/// Input buffer could not be decoded as a valid `OTHL` v1 request.
pub const STATUS_ABI_ERROR: u32 = 1;
/// Graph failed structural validation in `orthel-core`.
pub const STATUS_LAYOUT_ERROR: u32 = 2;

/// Single-threaded response buffer storage avoiding `static mut` UB warnings.
///
/// # Safety
/// WebAssembly linear-memory instances are single-threaded per module instance.
/// Native tests calling into FFI must serialize access if run concurrently.
pub(crate) struct ResultStore {
    inner: UnsafeCell<Vec<u8>>,
}

// SAFETY: WASM execution is single-threaded per instance.
unsafe impl Sync for ResultStore {}

impl ResultStore {
    pub(crate) const fn new() -> Self {
        Self {
            inner: UnsafeCell::new(Vec::new()),
        }
    }

    /// Replace the stored response bytes.
    ///
    /// # Safety
    /// Caller must ensure no concurrent reads or writes are active.
    pub(crate) unsafe fn store(&self, bytes: Vec<u8>) {
        *self.inner.get() = bytes;
    }

    /// Clear and release any stored response buffer.
    ///
    /// # Safety
    /// Caller must ensure no concurrent reads or writes are active.
    pub(crate) unsafe fn clear(&self) {
        *self.inner.get() = Vec::new();
    }

    /// Return the pointer to the stored response buffer.
    ///
    /// # Safety
    /// Caller must ensure no concurrent writes are active.
    pub(crate) unsafe fn as_ptr(&self) -> *const u8 {
        (*self.inner.get()).as_ptr()
    }

    /// Return the byte length of the stored response buffer.
    ///
    /// # Safety
    /// Caller must ensure no concurrent writes are active.
    pub(crate) unsafe fn len(&self) -> usize {
        (*self.inner.get()).len()
    }
}
