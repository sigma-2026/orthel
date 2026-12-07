//! Compact deterministic `O(N log N)` sorting avoiding Rust `driftsort`/`ipnsort`
//! WASM monomorphization bloat (~8 KB per `(T, F)` pair).
//!
//! Uses a single `dyn FnMut` inner implementation per element type `T` with
//! guaranteed `O(N log N)` worst-case runtime (in-place Heapsort + small-slice
//! insertion sort).

use core::cmp::Ordering;

/// Deterministically sort `slice` in `O(N log N)` worst-case time with minimal code size.
#[inline]
pub(crate) fn sort_by<T, F>(slice: &mut [T], mut cmp: F)
where
    F: FnMut(&T, &T) -> Ordering,
{
    sort_by_dyn(slice, &mut cmp);
}

/// Deterministically sort `slice` using natural [`Ord`].
#[inline]
pub(crate) fn sort_ord<T: Ord>(slice: &mut [T]) {
    sort_by_dyn(slice, &mut Ord::cmp);
}

fn sort_by_dyn<T>(slice: &mut [T], cmp: &mut dyn FnMut(&T, &T) -> Ordering) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    if len <= 20 {
        insertion_sort(slice, cmp);
        return;
    }

    // Build max-heap (bottom-up Floyd heapify)
    let mut start = len / 2;
    while start > 0 {
        start -= 1;
        sift_down(slice, start, len, cmp);
    }

    // Extract elements from heap in descending order
    let mut end = len;
    while end > 1 {
        end -= 1;
        slice.swap(0, end);
        sift_down(slice, 0, end, cmp);
    }
}

fn insertion_sort<T>(slice: &mut [T], cmp: &mut dyn FnMut(&T, &T) -> Ordering) {
    for i in 1..slice.len() {
        let mut j = i;
        while j > 0 && cmp(&slice[j], &slice[j - 1]) == Ordering::Less {
            slice.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn sift_down<T>(
    slice: &mut [T],
    mut root: usize,
    end: usize,
    cmp: &mut dyn FnMut(&T, &T) -> Ordering,
) {
    loop {
        let left = root * 2 + 1;
        if left >= end {
            break;
        }
        let mut largest = root;
        if cmp(&slice[largest], &slice[left]) == Ordering::Less {
            largest = left;
        }
        let right = left + 1;
        if right < end && cmp(&slice[largest], &slice[right]) == Ordering::Less {
            largest = right;
        }
        if largest == root {
            break;
        }
        slice.swap(root, largest);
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
