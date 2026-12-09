//! Cohesive index for Mental-Map prior layout lookups and churn measurement.

use alloc::vec::Vec;

use crate::geom::math::sqrt_f32;
use crate::model::{Graph, NodePlacement, PreviousNodePos};

use super::sort::sort_usize_by;

/// Read-only index from `Node::id` to its [`PreviousNodePos`] snapshot.
#[derive(Debug, Clone, Default)]
pub struct MentalMapIndex {
    nodes: Vec<PreviousNodePos>,
}

impl MentalMapIndex {
    /// Build a Mental-Map lookup index from `graph.previous_layout`.
    #[inline(never)]
    #[must_use]
    pub fn from_graph(graph: &Graph) -> Self {
        let Some(prev) = graph.previous_layout.as_ref() else {
            return Self { nodes: Vec::new() };
        };
        let src = &prev.nodes;
        if src.is_empty() {
            return Self { nodes: Vec::new() };
        }
        let mut order = super::sort::iota(src.len());
        sort_usize_by(&mut order, &mut |a, b| {
            src[a].node_id.cmp(&src[b].node_id).then_with(|| a.cmp(&b))
        });
        let mut nodes: Vec<PreviousNodePos> = Vec::with_capacity(src.len());
        for idx in order {
            let p = src[idx];
            if let Some(last) = nodes.last_mut() {
                if last.node_id == p.node_id {
                    *last = p;
                    continue;
                }
            }
            nodes.push(p);
        }
        Self { nodes }
    }

    /// Returns `true` when no prior layout history was supplied.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Look up the previous placement for a node by its stable user `node_id`.
    #[inline(never)]
    #[must_use]
    pub fn get(&self, node_id: u32) -> Option<&PreviousNodePos> {
        let mut lo = 0_usize;
        let mut hi = self.nodes.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.nodes[mid].node_id < node_id {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo < self.nodes.len() && self.nodes[lo].node_id == node_id {
            Some(&self.nodes[lo])
        } else {
            None
        }
    }

    /// Compute the average Euclidean displacement across nodes present in both
    /// the previous layout and `placed`.
    #[inline(never)]
    #[must_use]
    pub fn mean_displacement(&self, graph: &Graph, placed: &[NodePlacement]) -> f32 {
        if self.is_empty() {
            return 0.0;
        }
        let mut total = 0.0_f32;
        let mut matched = 0_u32;
        for (idx, node) in graph.nodes.iter().enumerate() {
            if let Some(prev) = self.get(node.id) {
                let dx = placed[idx].x - prev.x;
                let dy = placed[idx].y - prev.y;
                total += sqrt_f32(dx * dx + dy * dy);
                matched += 1;
            }
        }
        if matched == 0 {
            0.0
        } else {
            total / (matched as f32)
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use crate::model::{Graph, Node, NodePlacement, PreviousLayout, PreviousNodePos};

    use super::MentalMapIndex;

    fn prev(node_id: u32, x: f32, y: f32, layer: u32, order: u32) -> PreviousNodePos {
        PreviousNodePos {
            node_id,
            x,
            y,
            layer,
            order,
        }
    }

    #[test]
    fn lookup_finds_every_exact_key_and_no_neighbouring_key() {
        // Sorted keys 10, 20, 30. A `<` / `<=` binary-search regression makes the probe drift
        // one slot to the right, which silently returns the *next* node's history.
        let graph = Graph {
            previous_layout: Some(PreviousLayout {
                nodes: vec![
                    prev(30, 3.0, 3.0, 0, 0),
                    prev(10, 1.0, 1.0, 0, 1),
                    prev(20, 2.0, 2.0, 0, 2),
                ],
            }),
            ..Graph::default()
        };
        let idx = MentalMapIndex::from_graph(&graph);

        for (id, x) in [(10_u32, 1.0_f32), (20, 2.0), (30, 3.0)] {
            let hit = idx
                .get(id)
                .unwrap_or_else(|| panic!("node {id} must be found"));
            assert_eq!(hit.node_id, id, "lookup returned a neighbouring node");
            assert!(
                (hit.x - x).abs() < 1e-6,
                "node {id} returned another node's x"
            );
        }

        // Keys that are absent must not resolve to a neighbouring entry.
        for missing in [0_u32, 9, 11, 19, 21, 29, 31, u32::MAX] {
            assert!(
                idx.get(missing).is_none(),
                "absent node {missing} must not resolve to another node's history"
            );
        }
    }

    #[test]
    fn duplicate_previous_entries_keep_the_last_position() {
        let graph = Graph {
            previous_layout: Some(PreviousLayout {
                nodes: vec![prev(7, 1.0, 1.0, 0, 0), prev(7, 9.0, 9.0, 3, 4)],
            }),
            ..Graph::default()
        };
        let idx = MentalMapIndex::from_graph(&graph);
        let hit = idx.get(7).expect("deduplicated entry must exist");
        assert!(
            (hit.x - 9.0).abs() < 1e-6 && hit.layer == 3,
            "later duplicate must win, got {hit:?}"
        );
    }

    #[test]
    fn mean_displacement_averages_only_matched_nodes() {
        let graph = Graph {
            nodes: vec![Node::new(1, 10.0, 10.0), Node::new(2, 10.0, 10.0)],
            previous_layout: Some(PreviousLayout {
                // Only node 1 is present in history and sits 3 units away from (0, 0).
                nodes: vec![prev(1, 3.0, 0.0, 0, 0)],
            }),
            ..Graph::default()
        };
        let idx = MentalMapIndex::from_graph(&graph);
        let placed = [
            NodePlacement {
                id: 1,
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
                layer: 0,
                order: 0,
            },
            // Node 2 has no history and must not contribute (nor crash anything).
            NodePlacement {
                id: 2,
                x: 500.0,
                y: 500.0,
                width: 10.0,
                height: 10.0,
                layer: 0,
                order: 1,
            },
        ];
        let d = idx.mean_displacement(&graph, &placed);
        assert!(
            (d - 3.0).abs() < 1e-4,
            "displacement must average matched nodes only, got {d}"
        );
    }

    #[test]
    fn mean_displacement_is_zero_when_history_matches_nothing() {
        // A non-empty index whose ids are entirely absent from the graph: the `matched == 0`
        // guard must return 0.0 rather than dividing by zero (NaN) or panicking.
        let graph = Graph {
            nodes: vec![Node::new(1, 10.0, 10.0)],
            previous_layout: Some(PreviousLayout {
                nodes: vec![prev(999, 50.0, 50.0, 0, 0)],
            }),
            ..Graph::default()
        };
        let idx = MentalMapIndex::from_graph(&graph);
        assert!(!idx.is_empty(), "index itself must not be empty");

        let placed = [NodePlacement {
            id: 1,
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
            layer: 0,
            order: 0,
        }];
        let d = idx.mean_displacement(&graph, &placed);
        assert!(
            d.is_finite() && d.abs() < 1e-6,
            "no matched nodes must yield exactly 0.0, got {d}"
        );
    }

    #[test]
    fn absent_or_empty_history_yields_an_empty_index() {
        assert!(MentalMapIndex::from_graph(&Graph::default()).is_empty());
        let empty = Graph {
            previous_layout: Some(PreviousLayout { nodes: vec![] }),
            ..Graph::default()
        };
        assert!(MentalMapIndex::from_graph(&empty).is_empty());
    }
}
