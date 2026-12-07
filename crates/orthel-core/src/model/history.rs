//! Mental-Map prior layout history types for incremental layout stability.

use alloc::vec::Vec;

/// Snapshot of a prior node position used for Mental-Map preservation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviousNodePos {
    /// Node `id` (matched against `Node::id`).
    pub node_id: u32,
    /// Previous X coordinate.
    pub x: f32,
    /// Previous Y coordinate.
    pub y: f32,
    /// Previous assigned layer index.
    pub layer: u32,
    /// Previous order index within the layer.
    pub order: u32,
}

/// Prior layout state supplied on incremental canvas edits to minimize layout churn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PreviousLayout {
    /// Previous node placements keyed by `Node::id`.
    pub nodes: Vec<PreviousNodePos>,
}
