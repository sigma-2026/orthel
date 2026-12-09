//! Tiny deterministic sorted-vector associative map (`O(log N)` lookup, zero `BTreeMap` bloat).

use alloc::vec::Vec;

use super::sort::sort_by;

/// Deterministic sorted associative map backed by a contiguous `Vec<(K, V)>`.
#[derive(Debug, Clone)]
pub(crate) struct SortedMap<K, V> {
    entries: Vec<(K, V)>,
}

impl<K: Ord, V> SortedMap<K, V> {
    /// Construct an empty map.
    #[cfg(test)]
    pub(crate) const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Construct a sorted map from an unsorted list of `(key, value)` pairs.
    /// If duplicate keys appear, later entries overwrite earlier ones.
    pub(crate) fn from_unsorted(entries: Vec<(K, V)>) -> Self {
        let mut indexed: Vec<(K, usize, V)> = entries
            .into_iter()
            .enumerate()
            .map(|(i, (k, v))| (k, i, v))
            .collect();
        sort_by(&mut indexed, |a, b| {
            a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
        });
        let mut deduped: Vec<(K, V)> = Vec::with_capacity(indexed.len());
        for (k, _, v) in indexed {
            if let Some(last) = deduped.last_mut() {
                if last.0 == k {
                    last.1 = v;
                    continue;
                }
            }
            deduped.push((k, v));
        }
        Self { entries: deduped }
    }

    /// Returns `true` if the map contains no entries.
    #[allow(dead_code)]
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look up the value associated with `key` via binary search.
    #[inline]
    pub(crate) fn get(&self, key: &K) -> Option<&V> {
        self.entries
            .binary_search_by(|(k, _)| k.cmp(key))
            .ok()
            .map(|idx| &self.entries[idx].1)
    }

    /// Insert or update `key`, returning a mutable reference to its stored value.
    #[cfg(test)]
    pub(crate) fn entry_or_insert_with(&mut self, key: K, init: impl FnOnce() -> V) -> &mut V {
        match self.entries.binary_search_by(|(k, _)| k.cmp(&key)) {
            Ok(idx) => &mut self.entries[idx].1,
            Err(idx) => {
                self.entries.push((key, init()));
                let mut i = self.entries.len() - 1;
                while i > idx {
                    self.entries.swap(i - 1, i);
                    i -= 1;
                }
                &mut self.entries[idx].1
            }
        }
    }

    /// Consume the map into its sorted `(key, value)` pairs.
    #[cfg(test)]
    pub(crate) fn into_vec(self) -> Vec<(K, V)> {
        self.entries
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn from_unsorted_deduplicates_last_wins() {
        let map = SortedMap::from_unsorted(vec![(3_u32, "a"), (1, "b"), (3, "c")]);
        assert_eq!(map.get(&1), Some(&"b"));
        assert_eq!(map.get(&3), Some(&"c"));
        assert_eq!(map.get(&2), None);
    }

    #[test]
    fn entry_or_insert_keeps_sorted_order() {
        let mut map = SortedMap::new();
        *map.entry_or_insert_with(10_u32, || 0_u32) += 1;
        *map.entry_or_insert_with(2_u32, || 0_u32) += 5;
        *map.entry_or_insert_with(10_u32, || 0_u32) += 2;
        assert_eq!(map.into_vec(), vec![(2, 5), (10, 3)]);
    }
}
