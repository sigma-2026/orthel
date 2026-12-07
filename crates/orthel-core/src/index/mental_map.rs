//! Cohesive index for Mental-Map prior layout lookups and churn measurement.

use alloc::vec::Vec;

use crate::geom::math::sqrt_f32;
use crate::model::{Graph, NodePlacement, PreviousNodePos};

use super::SortedMap;

/// Read-only index from `Node::id` to its [`PreviousNodePos`] snapshot.
#[derive(Debug, Clone)]
pub struct MentalMapIndex {
    by_node_id: SortedMap<u32, PreviousNodePos>,
}

impl MentalMapIndex {
    /// Build a Mental-Map lookup index from `graph.previous_layout`.
    #[must_use]
    pub fn from_graph(graph: &Graph) -> Self {
        let entries: Vec<(u32, PreviousNodePos)> = graph
            .previous_layout
            .as_ref()
            .map(|prev| prev.nodes.iter().map(|&p| (p.node_id, p)).collect())
            .unwrap_or_default();
        Self {
            by_node_id: SortedMap::from_unsorted(entries),
        }
    }

    /// Returns `true` when no prior layout history was supplied.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_node_id.is_empty()
    }

    /// Look up the previous placement for a node by its stable user `node_id`.
    #[inline]
    #[must_use]
    pub fn get(&self, node_id: u32) -> Option<&PreviousNodePos> {
        self.by_node_id.get(&node_id)
    }

    /// Compute the average Euclidean displacement across nodes present in both
    /// the previous layout and `placed`.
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
