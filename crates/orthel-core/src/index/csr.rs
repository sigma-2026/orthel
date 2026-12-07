//! Cache-friendly Compressed Sparse Row (CSR) adjacency store.
//!
//! Replaces `Vec<Vec<T>>` (which performs `O(V)` heap allocations and pointer chasing)
//! with exactly two contiguous `Vec`s (`offsets` + `data`), improving CPU cache locality
//! and eliminating thousands of heap allocations on 1,000+ node graphs.

use alloc::vec;
use alloc::vec::Vec;

/// Contiguous immutable-shape adjacency table indexed by `row in 0..row_count`.
pub(crate) struct Csr<T> {
    offsets: Vec<usize>,
    data: Vec<T>,
}

/// Non-generic prefix-sum builder shared across all `Csr<T>` instantiations.
#[inline(never)]
fn offsets_from_counts(counts: &[usize]) -> (Vec<usize>, Vec<usize>, usize) {
    let mut offsets = Vec::with_capacity(counts.len() + 1);
    let mut total = 0_usize;
    offsets.push(0);
    for &c in counts {
        total += c;
        offsets.push(total);
    }
    let cursors = offsets[..counts.len()].to_vec();
    (offsets, cursors, total)
}

impl<T: Copy> Csr<T> {
    /// Allocate a CSR from exact per-row element counts.
    /// Returns `(csr, cursors)` where `cursors[r]` starts at `offsets[r]`.
    #[inline(never)]
    pub(crate) fn allocate(counts: &[usize], fill: T) -> (Self, Vec<usize>) {
        let (offsets, cursors, total) = offsets_from_counts(counts);
        let data = vec![fill; total];
        (Self { offsets, data }, cursors)
    }

    /// Write `val` into the next free slot of `row`.
    #[inline(never)]
    pub(crate) fn push_at(&mut self, cursors: &mut [usize], row: usize, val: T) {
        if let Some(slot) = cursors.get_mut(row) {
            let idx = *slot;
            if let Some(dst) = self.data.get_mut(idx) {
                *dst = val;
            }
            *slot = idx + 1;
        }
    }

    /// Return the contiguous slice of items belonging to `row`.
    #[inline(never)]
    pub(crate) fn row(&self, row: usize) -> &[T] {
        match (self.offsets.get(row), self.offsets.get(row + 1)) {
            (Some(&start), Some(&end)) => self.data.get(start..end).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// Return a mutable slice of items belonging to `row`.
    #[inline(never)]
    pub(crate) fn row_mut(&mut self, row: usize) -> &mut [T] {
        match (self.offsets.get(row), self.offsets.get(row + 1)) {
            (Some(&start), Some(&end)) => self.data.get_mut(start..end).unwrap_or(&mut []),
            _ => &mut [],
        }
    }
}
