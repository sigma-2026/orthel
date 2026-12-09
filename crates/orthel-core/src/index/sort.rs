//! Compact deterministic `O(N log N)` sorting with zero per-type code duplication.
//!
//! All slice element types share a single non-generic index-based heapsort core
//! (`sort_indices`) so sorting 10+ different tuple/struct types costs only ~600 bytes
//! total in WASM instead of ~8 KB per `(T, F)` monomorphization.

use core::cmp::Ordering;

/// Deterministically sort `slice` in `O(N log N)` worst-case time with minimal code size.
#[inline]
pub(crate) fn sort_by<T, F>(slice: &mut [T], mut cmp: F)
where
    F: FnMut(&T, &T) -> Ordering,
{
    let len = slice.len();
    if len <= 1 {
        return;
    }
    // Safety-free index callbacks using raw pointer? No — `#![forbid(unsafe_code)]`!
    // Use `sort_indices` via `core::cell::RefCell`? Even simpler: pass `&mut [T]`
    // to tiny 2-line thunks is impossible because `cmp` borrows `&slice` while `swap`
    // needs `&mut slice`. Instead, use a single `dyn FnMut(usize, usize, bool) -> Ordering`
    // where `do_swap == false` compares `(i, j)` and `do_swap == true` swaps `(i, j)`!
    sort_indexed(len, &mut |i, j, do_swap| {
        if i >= slice.len() || j >= slice.len() {
            return Ordering::Equal;
        }
        if do_swap {
            slice.swap(i, j);
            Ordering::Equal
        } else {
            cmp(&slice[i], &slice[j])
        }
    });
}

/// Build `[0, 1, ..., n - 1]` in one shared non-inlined function to avoid
/// repeating `Range::collect()` monomorphization across call sites in WASM.
#[inline(never)]
pub(crate) fn iota(n: usize) -> alloc::vec::Vec<usize> {
    let mut out = alloc::vec::Vec::with_capacity(n);
    for i in 0..n {
        out.push(i);
    }
    out
}

/// Deterministically sort a `usize` slice without duplicating swap/bounds-check code at every call site.
#[inline(never)]
pub(crate) fn sort_usize_by(slice: &mut [usize], cmp: &mut dyn FnMut(usize, usize) -> Ordering) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    sort_indexed(len, &mut |i, j, do_swap| {
        if do_swap {
            slice.swap(i, j);
            Ordering::Equal
        } else {
            cmp(slice[i], slice[j])
        }
    });
}

/// Shared small-slice `f32` insertion sort to avoid duplicating sort loops across modules.
#[inline(never)]
pub(crate) fn sort_f32(vals: &mut [f32]) {
    for i in 1..vals.len() {
        let mut j = i;
        while j > 0 && vals[j] < vals[j - 1] {
            vals.swap(j, j - 1);
            j -= 1;
        }
    }
}

/// Deterministically sort `slice` using natural [`Ord`].
#[inline]
pub(crate) fn sort_ord<T: Ord>(slice: &mut [T]) {
    sort_by(slice, Ord::cmp);
}

#[inline(never)]
fn sort_indexed(len: usize, op: &mut dyn FnMut(usize, usize, bool) -> Ordering) {
    // Bottom-up Floyd heapify
    let mut start = len / 2;
    while start > 0 {
        start -= 1;
        sift_down(start, len, op);
    }

    // Extract max elements in descending order
    let mut end = len;
    while end > 1 {
        end -= 1;
        op(0, end, true);
        sift_down(0, end, op);
    }
}

fn sift_down(mut root: usize, end: usize, op: &mut dyn FnMut(usize, usize, bool) -> Ordering) {
    loop {
        let left = root * 2 + 1;
        if left >= end {
            break;
        }
        let mut largest = root;
        if op(largest, left, false) == Ordering::Less {
            largest = left;
        }
        let right = left + 1;
        if right < end && op(largest, right, false) == Ordering::Less {
            largest = right;
        }
        if largest == root {
            break;
        }
        op(root, largest, true);
        root = largest;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    #[test]
    fn sorts_small_and_large_slices_correctly() {
        let mut small = [5_u32, 2, 9, 1, 5, 6];
        sort_ord(&mut small);
        assert_eq!(small, [1, 2, 5, 5, 6, 9]);

        let mut large: Vec<u32> = (0..100).rev().collect();
        sort_ord(&mut large);
        let expected: Vec<u32> = (0..100).collect();
        assert_eq!(large, expected);
    }
}
