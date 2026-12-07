//! Stage 4: Clean-room coordinate assignment for nodes, dummy waypoints, fixed ports, and groups.
//!
//! # Submodules
//! - [`brandes_kopf`]: Balanced 4-alignment coordinate assignment (Brandes & Köpf 2001) — default
//! - [`nodes`]: Fast centered layer-aligned placer (`CompactAlignedPlacer`) + shared layer-metrics helpers
//! - [`ports`]: 4-mode port side resolution & anchor positioning
//! - [`groups`]: Lightweight group bounding-box aggregation

mod brandes_kopf;
pub(crate) mod groups;
pub(crate) mod nodes;
pub(crate) mod ports;

pub use brandes_kopf::BrandesKopfPlacer;
pub use nodes::CompactAlignedPlacer;

use crate::model::PlacementStrategy;
use crate::pipeline::ir::{OrderedGraph, PipelineContext, PlacedGraph};
use crate::pipeline::traits::CoordinateAssigner;

/// Internal single-monomorphization dispatcher for [`crate::layout`].
pub(crate) struct StrategyPlacer(pub(crate) PlacementStrategy);

impl CoordinateAssigner for StrategyPlacer {
    fn assign_coordinates(&self, ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph {
        match self.0 {
            PlacementStrategy::Balanced => BrandesKopfPlacer.assign_coordinates(ctx, ordered),
            PlacementStrategy::Compact => CompactAlignedPlacer.assign_coordinates(ctx, ordered),
        }
    }
}
