//! Computed layout output structures and diagnostic quality metrics.

use alloc::vec::Vec;

use super::{Point, PortSide, PreviousLayout, PreviousNodePos};

/// Computed placement for a single node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodePlacement {
    /// User-assigned node ID.
    pub id: u32,
    /// Top-left X coordinate.
    pub x: f32,
    /// Top-left Y coordinate.
    pub y: f32,
    /// Node width.
    pub width: f32,
    /// Node height.
    pub height: f32,
    /// Assigned topological layer index.
    pub layer: u32,
    /// Assigned order index within the layer.
    pub order: u32,
}

/// Computed anchor position for a single port.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortPlacement {
    /// User-assigned port ID.
    pub id: u32,
    /// Owning node index.
    pub node_index: u32,
    /// Resolved boundary side.
    pub side: PortSide,
    /// Absolute X coordinate of the port anchor.
    pub x: f32,
    /// Absolute Y coordinate of the port anchor.
    pub y: f32,
}

/// Computed orthogonal polyline route for an edge.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeRoute {
    /// User-assigned edge ID.
    pub id: u32,
    /// Ordered polyline vertices from source anchor to target anchor.
    /// Every consecutive pair `(p[i], p[i+1])` is strictly horizontal or vertical.
    pub points: Vec<Point>,
    /// Whether this edge was temporarily reversed during cycle breaking.
    pub was_reversed: bool,
    /// Optional top-left position placed for the edge's label (`Some` when label width & height > 0).
    pub label_pos: Option<Point>,
}

/// Computed bounding box for a lightweight node group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupBounds {
    /// Group identifier.
    pub group_id: u32,
    /// Top-left X coordinate.
    pub x: f32,
    /// Top-left Y coordinate.
    pub y: f32,
    /// Bounding box width.
    pub width: f32,
    /// Bounding box height.
    pub height: f32,
}

/// Diagnostic metrics produced alongside the layout result.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LayoutMetrics {
    /// Total number of layers created.
    pub layer_count: u32,
    /// Number of edges reversed during cycle breaking.
    pub reversed_edges: u32,
    /// Estimated pairwise edge crossings after sweep minimization.
    pub crossings: u32,
    /// Average Euclidean node displacement relative to `PreviousLayout` (`0.0` if none provided).
    pub mean_displacement: f32,
}

/// Complete output returned by [`crate::layout`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutResult {
    /// Total bounding box width including padding.
    pub width: f32,
    /// Total bounding box height including padding.
    pub height: f32,
    /// Placed nodes in the same order as `Graph::nodes`.
    pub nodes: Vec<NodePlacement>,
    /// Placed ports in the same order as `Graph::ports`.
    pub ports: Vec<PortPlacement>,
    /// Routed orthogonal edges in the same order as `Graph::edges`.
    pub edges: Vec<EdgeRoute>,
    /// Computed bounding boxes for any non-empty `group_id`s.
    pub groups: Vec<GroupBounds>,
    /// Layout quality and incremental-churn metrics.
    pub metrics: LayoutMetrics,
}

impl LayoutResult {
    /// Extract a compact [`PreviousLayout`] snapshot to pass into the next
    /// incremental [`crate::layout`] call for Mental-Map preservation.
    #[must_use]
    pub fn to_previous_layout(&self) -> PreviousLayout {
        PreviousLayout {
            nodes: self
                .nodes
                .iter()
                .map(|n| PreviousNodePos {
                    node_id: n.id,
                    x: n.x,
                    y: n.y,
                    layer: n.layer,
                    order: n.order,
                })
                .collect(),
        }
    }
}
