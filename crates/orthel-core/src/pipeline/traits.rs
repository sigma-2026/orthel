//! Open-Closed stage contracts for `orthel-core`'s 5-stage layered pipeline.
//!
//! Implementing any trait here allows replacing an individual layout algorithm
//! (e.g., swapping in Brandes–Köpf placement or an obstacle-avoiding router)
//! with zero runtime overhead via static dispatch on [`super::LayoutPipeline`].

use alloc::vec::Vec;

use crate::model::EdgeRoute;

use super::ir::{AcyclicGraph, LayeredGraph, OrderedGraph, PipelineContext, PlacedGraph};

/// Stage 1: Break directed cycles by reversing a minimal feedback arc set.
pub trait CycleBreaker {
    /// Compute an acyclic working edge orientation for `ctx.graph`.
    fn break_cycles(&self, ctx: &PipelineContext<'_>) -> AcyclicGraph;
}

/// Stage 2: Assign every node to a topological layer (`layer[u] < layer[v]`).
pub trait LayerAssigner {
    /// Partition nodes into ordered layers respecting edge directions and hints.
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph;
}

/// Stage 3: Order nodes within each layer to reduce edge crossings and preserve Mental-Map.
pub trait CrossingMinimizer {
    /// Permute nodes within each layer and return the resulting [`OrderedGraph`].
    fn minimize_crossings(&self, ctx: &PipelineContext<'_>, layered: LayeredGraph) -> OrderedGraph;
}

/// Stage 4: Assign 2D coordinates to nodes, resolve port anchors, and compute group bounds.
pub trait CoordinateAssigner {
    /// Compute non-overlapping node placements, port anchors, and group bounds.
    fn assign_coordinates(&self, ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph;
}

/// Stage 5: Route edges as strictly orthogonal 90-degree polylines.
pub trait EdgeRouter {
    /// Route all edges in `ctx.graph` using the placements in `placed`.
    fn route_edges(&self, ctx: &PipelineContext<'_>, placed: &PlacedGraph) -> Vec<EdgeRoute>;
}
