//! Extensible, zero-cost 5-stage clean-room orthogonal layered layout pipeline.
//!
//! # Architecture
//! [`LayoutPipeline`] orchestrates five typed stage contracts with static dispatch:
//! 1. [`CycleBreaker`] -> [`AcyclicGraph`]
//! 2. [`LayerAssigner`] -> [`LayeredGraph`] (with Sugiyama dummy waypoints for long edges)
//! 3. [`CrossingMinimizer`] -> [`OrderedGraph`]
//! 4. [`CoordinateAssigner`] -> [`PlacedGraph`]
//! 5. [`EdgeRouter`] -> `Vec<EdgeRoute>`
//!
//! Multi-component graphs are decomposed cleanly via [`components`] so disconnected
//! subgraphs preserve tight proportions before packing.

pub(crate) mod alt_algos;
pub mod components;
pub mod crossing;
pub mod cycle_break;
pub mod ir;
pub mod layering;
pub mod placement;
pub mod routing;
pub mod traits;

use crate::error::OrthelError;
use crate::index::MentalMapIndex;
use crate::model::{validate, Graph, LayoutMetrics, LayoutOptions, LayoutResult};

pub use crossing::BarycenterCrossingMinimizer;
pub use cycle_break::GreedyFasCycleBreaker;
pub use ir::{
    AcyclicGraph, LayeredGraph, OrderedGraph, PipelineContext, PlacedGraph, SegmentEdge,
    WorkingEdge,
};
pub use layering::{LongestPathLayerer, NetworkSimplexLayerer};
pub use placement::{BrandesKopfPlacer, CompactAlignedPlacer};
pub use routing::ChannelOrthogonalRouter;
pub use traits::{CoordinateAssigner, CrossingMinimizer, CycleBreaker, EdgeRouter, LayerAssigner};

/// Type alias for the default clean-room 5-stage pipeline.
pub type DefaultPipeline = LayoutPipeline<
    GreedyFasCycleBreaker,
    NetworkSimplexLayerer,
    BarycenterCrossingMinimizer,
    BrandesKopfPlacer,
    ChannelOrthogonalRouter,
>;

/// Composable 5-stage orthogonal layered layout pipeline.
#[derive(Debug, Clone, Copy)]
pub struct LayoutPipeline<CB, LA, CM, CA, ER> {
    cycle_breaker: CB,
    layer_assigner: LA,
    crossing_minimizer: CM,
    coordinate_assigner: CA,
    edge_router: ER,
}

impl Default for DefaultPipeline {
    fn default() -> Self {
        Self::standard()
    }
}

impl DefaultPipeline {
    /// Construct the standard 5-stage clean-room pipeline.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            cycle_breaker: GreedyFasCycleBreaker,
            layer_assigner: NetworkSimplexLayerer,
            crossing_minimizer: BarycenterCrossingMinimizer,
            coordinate_assigner: BrandesKopfPlacer,
            edge_router: ChannelOrthogonalRouter,
        }
    }
}

impl<CB, LA, CM, CA, ER> LayoutPipeline<CB, LA, CM, CA, ER> {
    /// Replace Stage 1 (cycle breaking) with a custom [`CycleBreaker`].
    #[must_use]
    pub fn with_cycle_breaker<NewCB: CycleBreaker>(
        self,
        cycle_breaker: NewCB,
    ) -> LayoutPipeline<NewCB, LA, CM, CA, ER> {
        LayoutPipeline {
            cycle_breaker,
            layer_assigner: self.layer_assigner,
            crossing_minimizer: self.crossing_minimizer,
            coordinate_assigner: self.coordinate_assigner,
            edge_router: self.edge_router,
        }
    }

    /// Replace Stage 2 (layer assignment) with a custom [`LayerAssigner`].
    #[must_use]
    pub fn with_layer_assigner<NewLA: LayerAssigner>(
        self,
        layer_assigner: NewLA,
    ) -> LayoutPipeline<CB, NewLA, CM, CA, ER> {
        LayoutPipeline {
            cycle_breaker: self.cycle_breaker,
            layer_assigner,
            crossing_minimizer: self.crossing_minimizer,
            coordinate_assigner: self.coordinate_assigner,
            edge_router: self.edge_router,
        }
    }

    /// Replace Stage 3 (crossing minimization) with a custom [`CrossingMinimizer`].
    #[must_use]
    pub fn with_crossing_minimizer<NewCM: CrossingMinimizer>(
        self,
        crossing_minimizer: NewCM,
    ) -> LayoutPipeline<CB, LA, NewCM, CA, ER> {
        LayoutPipeline {
            cycle_breaker: self.cycle_breaker,
            layer_assigner: self.layer_assigner,
            crossing_minimizer,
            coordinate_assigner: self.coordinate_assigner,
            edge_router: self.edge_router,
        }
    }

    /// Replace Stage 4 (coordinate assignment) with a custom [`CoordinateAssigner`].
    #[must_use]
    pub fn with_coordinate_assigner<NewCA: CoordinateAssigner>(
        self,
        coordinate_assigner: NewCA,
    ) -> LayoutPipeline<CB, LA, CM, NewCA, ER> {
        LayoutPipeline {
            cycle_breaker: self.cycle_breaker,
            layer_assigner: self.layer_assigner,
            crossing_minimizer: self.crossing_minimizer,
            coordinate_assigner,
            edge_router: self.edge_router,
        }
    }

    /// Replace Stage 5 (orthogonal edge routing) with a custom [`EdgeRouter`].
    #[must_use]
    pub fn with_edge_router<NewER: EdgeRouter>(
        self,
        edge_router: NewER,
    ) -> LayoutPipeline<CB, LA, CM, CA, NewER> {
        LayoutPipeline {
            cycle_breaker: self.cycle_breaker,
            layer_assigner: self.layer_assigner,
            crossing_minimizer: self.crossing_minimizer,
            coordinate_assigner: self.coordinate_assigner,
            edge_router,
        }
    }
}

impl<CB, LA, CM, CA, ER> LayoutPipeline<CB, LA, CM, CA, ER>
where
    CB: CycleBreaker,
    LA: LayerAssigner,
    CM: CrossingMinimizer,
    CA: CoordinateAssigner,
    ER: EdgeRouter,
{
    /// Validate `graph` and `options`, then execute all five layout stages.
    ///
    /// # Errors
    /// Returns [`OrthelError`] if `graph` or `options` fails precondition validation.
    pub fn run(&self, graph: &Graph, options: &LayoutOptions) -> Result<LayoutResult, OrthelError> {
        validate::validate(graph, options)?;

        if graph.nodes.is_empty() {
            return Ok(LayoutResult::default());
        }

        let comps = components::partition_components(graph);
        if comps.len() > 1 {
            return Ok(components::run_decomposed(
                graph,
                options,
                &comps,
                |g, o| self.run_single_component(g, o),
            ));
        }

        Ok(self.run_single_component(graph, options))
    }

    fn run_single_component(&self, graph: &Graph, options: &LayoutOptions) -> LayoutResult {
        let mental_map = MentalMapIndex::from_graph(graph);
        let ctx = PipelineContext {
            graph,
            options,
            mental_map: &mental_map,
        };

        let acyclic = self.cycle_breaker.break_cycles(&ctx);
        let layered = self.layer_assigner.assign_layers(&ctx, acyclic);
        let ordered = self.crossing_minimizer.minimize_crossings(&ctx, layered);
        let placed = self.coordinate_assigner.assign_coordinates(&ctx, ordered);
        let edge_routes = self.edge_router.route_edges(&ctx, &placed);

        let mean_displacement = mental_map.mean_displacement(graph, &placed.nodes);
        let layer_count = placed.ordered.layered.layer_count() as u32;
        let reversed_edges = placed.ordered.layered.acyclic.reversed_count;
        let crossings = placed.ordered.crossings;

        let mut width = placed.total_width;
        let mut height = placed.total_height;
        for gb in &placed.groups {
            if gb.x + gb.width + options.padding > width {
                width = gb.x + gb.width + options.padding;
            }
            if gb.y + gb.height + options.padding > height {
                height = gb.y + gb.height + options.padding;
            }
        }
        for (idx, er) in edge_routes.iter().enumerate() {
            if let Some(lp) = er.label_pos {
                let e = &graph.edges[idx];
                if lp.x + e.label_width + options.padding > width {
                    width = lp.x + e.label_width + options.padding;
                }
                if lp.y + e.label_height + options.padding > height {
                    height = lp.y + e.label_height + options.padding;
                }
            }
        }

        LayoutResult {
            width,
            height,
            nodes: placed.nodes,
            ports: placed.ports,
            edges: edge_routes,
            groups: placed.groups,
            metrics: LayoutMetrics {
                layer_count,
                reversed_edges,
                crossings,
                mean_displacement,
            },
        }
    }
}
