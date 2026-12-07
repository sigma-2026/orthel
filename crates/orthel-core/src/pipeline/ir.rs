//! Typed Stage-Transition Intermediate Representations (IR) for the 5-stage pipeline.
//!
//! Each pipeline stage consumes the previous stage's typed IR and emits the next,
//! making inter-stage invariants explicit at compile time and eliminating loose
//! parallel arrays.

use alloc::vec::Vec;

use crate::index::MentalMapIndex;
use crate::model::{Graph, GroupBounds, LayoutOptions, NodePlacement, Point, PortPlacement};

/// Immutable execution context shared by all pipeline stages.
#[derive(Debug)]
pub struct PipelineContext<'a> {
    /// Validated input graph.
    pub graph: &'a Graph,
    /// Validated layout options.
    pub options: &'a LayoutOptions,
    /// Pre-indexed Mental-Map prior placements.
    pub mental_map: &'a MentalMapIndex,
}

/// Internal directed edge representation after cycle breaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkingEdge {
    /// Original index in `Graph::edges`.
    pub original_index: usize,
    /// Working source node index (oriented acyclic direction).
    pub source: usize,
    /// Working target node index (oriented acyclic direction).
    pub target: usize,
    /// `true` if this edge was temporarily reversed to break a cycle.
    pub reversed: bool,
    /// `true` if `source == target`.
    pub is_self_loop: bool,
}

/// Output of Stage 1 ([`super::CycleBreaker`]): acyclic working edge set.
#[derive(Debug, Clone)]
pub struct AcyclicGraph {
    /// Directed edges oriented so all non-self-loop edges form a DAG.
    pub edges: Vec<WorkingEdge>,
    /// Number of edges reversed to break cycles.
    pub reversed_count: u32,
}

/// Proper adjacent-layer segment edge (`layer[target] == layer[source] + 1`).
///
/// Created in Stage 2 by splitting long edges (`span > 1`) through dummy waypoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentEdge {
    /// Index in `Graph::edges` that produced this segment.
    pub original_edge_index: usize,
    /// Segment source vertex (`< real_node_count` for real node, `>= real_node_count` for dummy).
    pub source: usize,
    /// Segment target vertex (`< real_node_count` for real node, `>= real_node_count` for dummy).
    pub target: usize,
    /// `true` when both `source` and `target` are dummy waypoints (inner segment for Brandes–Köpf).
    pub is_inner_segment: bool,
}

/// Output of Stage 2 ([`super::LayerAssigner`]): proper layered graph with dummy waypoints.
#[derive(Debug, Clone)]
pub struct LayeredGraph {
    /// Acyclic working graph from Stage 1.
    pub acyclic: AcyclicGraph,
    /// Number of real input nodes (`0..real_node_count`).
    pub real_node_count: usize,
    /// Total vertices including dummy waypoints (`real_node_count..total_node_count`).
    pub total_node_count: usize,
    /// `layers[l]` holds real and dummy vertex indices assigned to layer `l`.
    pub layers: Vec<Vec<usize>>,
    /// `layer_of_node[v]` is the layer index `l` containing vertex `v` (`len == total_node_count`).
    pub layer_of_node: Vec<usize>,
    /// Proper 1-layer segment edges connecting consecutive layers `(l, l + 1)`.
    pub segment_edges: Vec<SegmentEdge>,
    /// For each `original_edge_index`, the ordered dummy vertex indices along the oriented acyclic edge.
    pub edge_chains: Vec<Vec<usize>>,
}

impl LayeredGraph {
    /// Total number of layers.
    #[inline]
    #[must_use]
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// Returns `true` if `vertex` is a virtual long-edge waypoint rather than a real node.
    #[inline]
    #[must_use]
    pub const fn is_dummy(&self, vertex: usize) -> bool {
        vertex >= self.real_node_count
    }

    /// Number of dummy waypoints allocated for long edges.
    #[inline]
    #[must_use]
    pub const fn dummy_count(&self) -> usize {
        self.total_node_count.saturating_sub(self.real_node_count)
    }
}

/// Output of Stage 3 ([`super::CrossingMinimizer`]): layers ordered to minimize crossings.
#[derive(Debug, Clone)]
pub struct OrderedGraph {
    /// Layered graph with each layer's vertex vector sorted into final order.
    pub layered: LayeredGraph,
    /// Pairwise adjacent-layer edge crossings after minimization.
    pub crossings: u32,
}

/// Output of Stage 4 ([`super::CoordinateAssigner`]): positioned nodes, ports, dummies, and groups.
#[derive(Debug, Clone)]
pub struct PlacedGraph {
    /// Ordered layered graph from Stage 3.
    pub ordered: OrderedGraph,
    /// Final node coordinates in `Graph::nodes` index order.
    pub nodes: Vec<NodePlacement>,
    /// Final port anchors in `Graph::ports` index order.
    pub ports: Vec<PortPlacement>,
    /// World `(x, y)` waypoint centers for each dummy vertex (`idx = vertex - real_node_count`).
    pub dummy_points: Vec<Point>,
    /// Canonical world primary-axis `[start, end]` span of each layer (`len == layer_count`).
    pub layer_primary_bounds: Vec<(f32, f32)>,
    /// Computed lightweight group bounding boxes.
    pub groups: Vec<GroupBounds>,
    /// Total canvas width including outer padding.
    pub total_width: f32,
    /// Total canvas height including outer padding.
    pub total_height: f32,
}
