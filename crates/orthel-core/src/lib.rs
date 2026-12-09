//! `orthel-core` — Clean-room, zero-dependency, `no_std`-compatible orthogonal
//! layered graph layout engine built for modern web canvases and Rust-native apps.
//!
//! # Module Architecture
//! - [`geom`]: Pure 2D primitives, directional axis frames, and deterministic `no_std` math.
//! - [`model`]: Input graph topology, layout options, Mental-Map history, outputs, and validation.
//! - [`index`]: WASM-compact deterministic indexing (`SortedMap`, `MentalMapIndex`).
//! - [`pipeline`]: Extensible 5-stage typed pipeline ([`LayoutPipeline`]) with zero-cost static dispatch:
//!   1. **Cycle Breaking** (`GreedyFasCycleBreaker`, Eades–Lin–Smyth 1993)
//!   2. **Layer Assignment** (`LongestPathLayerer`, Kahn longest-path + hints + stability seed)
//!   3. **Crossing Minimization** (`BarycenterCrossingMinimizer`, Sugiyama 1981 + Misue 1995)
//!   4. **Coordinate Assignment** (`CompactAlignedPlacer`, layer-aligned nodes + fixed ports + groups)
//!   5. **Orthogonal Channel Routing** (`ChannelOrthogonalRouter`, strict 90-degree polylines)

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod error;
pub mod geom;
pub mod index;
pub mod model;
pub mod pipeline;

pub use error::OrthelError;
pub use model::{
    Direction, Edge, EdgeRoute, Graph, Group, GroupBounds, LabelPlacement, LayeringStrategy,
    LayoutAlgorithm, LayoutMetrics, LayoutOptions, LayoutResult, Node, NodePlacement,
    PlacementStrategy, Point, Port, PortConstraint, PortPlacement, PortSide, PreviousLayout,
    PreviousNodePos, MAX_CROSSING_SWEEPS,
};
pub use pipeline::{DefaultPipeline, LayoutPipeline};

/// Compute an orthogonal layered layout for `graph` using `options` with [`DefaultPipeline`].
///
/// For custom stage composition (e.g., swapping in an alternative coordinate placer
/// or edge router), construct a [`LayoutPipeline::standard()`] and call `.with_*()`.
///
/// # Errors
/// Returns [`OrthelError`] if node dimensions, port owners, port offsets, edge
/// endpoints, or layout options are invalid.
pub fn layout(graph: &Graph, options: &LayoutOptions) -> Result<LayoutResult, OrthelError> {
    match options.algorithm {
        LayoutAlgorithm::Layered => DefaultPipeline::standard()
            .with_layer_assigner(pipeline::layering::StrategyLayerer(
                options.layering_strategy,
            ))
            .with_coordinate_assigner(pipeline::placement::StrategyPlacer(
                options.placement_strategy,
            ))
            .run(graph, options),
        LayoutAlgorithm::Tree => pipeline::alt_algos::layout_tree(graph, options),
        LayoutAlgorithm::Force => pipeline::alt_algos::layout_force(graph, options),
    }
}
