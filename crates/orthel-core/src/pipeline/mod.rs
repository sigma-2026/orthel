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
pub(crate) mod quality;
pub mod routing;
mod straighten;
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
        finalize_single_component(graph, options, &mental_map, placed, edge_routes)
    }
}

/// Shift any negative edge/label/group coordinates into `>= 0` space and expand
/// `(width, height)` to enclose all groups, edge polylines, and edge labels.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn normalize_result_bounds(
    graph: &Graph,
    options: &LayoutOptions,
    nodes: &mut [crate::model::NodePlacement],
    ports: &mut [crate::model::PortPlacement],
    groups: &mut [crate::model::GroupBounds],
    edges: &mut [crate::model::EdgeRoute],
    width: &mut f32,
    height: &mut f32,
) {
    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    for gb in groups.iter() {
        min_x = min_x.min(gb.x);
        min_y = min_y.min(gb.y);
        max_x = max_x.max(gb.x + gb.width);
        max_y = max_y.max(gb.y + gb.height);
    }
    for (idx, er) in edges.iter().enumerate() {
        for pt in &er.points {
            min_x = min_x.min(pt.x);
            min_y = min_y.min(pt.y);
            max_x = max_x.max(pt.x);
            max_y = max_y.max(pt.y);
        }
        if let Some(lp) = er.label_pos {
            let e = &graph.edges[idx];
            min_x = min_x.min(lp.x);
            min_y = min_y.min(lp.y);
            max_x = max_x.max(lp.x + e.label_width);
            max_y = max_y.max(lp.y + e.label_height);
        }
    }
    let sx = if min_x < 0.0 {
        -min_x + options.padding
    } else {
        0.0
    };
    let sy = if min_y < 0.0 {
        -min_y + options.padding
    } else {
        0.0
    };
    if sx > 0.0 || sy > 0.0 {
        placement::nodes::shift_placed_origin(nodes, ports, groups, sx, sy);
        for er in edges.iter_mut() {
            for pt in &mut er.points {
                pt.x += sx;
                pt.y += sy;
            }
            if let Some(lp) = &mut er.label_pos {
                lp.x += sx;
                lp.y += sy;
            }
        }
        *width += sx;
        *height += sy;
    }
    *width = (*width).max(max_x + sx + options.padding);
    *height = (*height).max(max_y + sy + options.padding);
}

/// Non-generic post-processor shared across all `LayoutPipeline` monomorphizations
/// to avoid duplicating shift and bounding-box logic in WASM.
#[inline(never)]
fn finalize_single_component(
    graph: &Graph,
    options: &LayoutOptions,
    mental_map: &MentalMapIndex,
    mut placed: PlacedGraph,
    mut edge_routes: alloc::vec::Vec<crate::model::EdgeRoute>,
) -> LayoutResult {
    let layer_count = placed.ordered.layered.layer_count() as u32;
    let reversed_edges = placed.ordered.layered.acyclic.reversed_count;
    let crossings = placed.ordered.crossings;
    let mut width = placed.total_width;
    let mut height = placed.total_height;

    normalize_result_bounds(
        graph,
        options,
        &mut placed.nodes,
        &mut placed.ports,
        &mut placed.groups,
        &mut edge_routes,
        &mut width,
        &mut height,
    );

    let mean_displacement = mental_map.mean_displacement(graph, &placed.nodes);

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

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use crate::model::{Edge, Graph, LayoutOptions, Node};

    use super::ir::AcyclicGraph;
    use super::traits::CycleBreaker;
    use super::*;

    fn chain() -> Graph {
        Graph {
            nodes: vec![
                Node::new(0, 100.0, 40.0),
                Node::new(1, 100.0, 40.0),
                Node::new(2, 100.0, 40.0),
            ],
            edges: vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2)],
            ..Graph::default()
        }
    }

    /// Stage 1 stub that reverses nothing: proves a custom breaker is actually consulted.
    struct NoOpCycleBreaker;

    impl CycleBreaker for NoOpCycleBreaker {
        fn break_cycles(&self, ctx: &PipelineContext<'_>) -> AcyclicGraph {
            let edges = ctx
                .graph
                .edges
                .iter()
                .enumerate()
                .map(|(i, e)| WorkingEdge {
                    original_index: i,
                    source: e.source_node as usize,
                    target: e.target_node as usize,
                    reversed: false,
                    is_self_loop: e.source_node == e.target_node,
                })
                .collect::<Vec<_>>();
            AcyclicGraph {
                edges,
                reversed_count: 0,
            }
        }
    }

    /// Stage 3 stub that keeps the seeder order but reports a sentinel crossing count.
    struct SentinelCrossingMinimizer;

    impl CrossingMinimizer for SentinelCrossingMinimizer {
        fn minimize_crossings(
            &self,
            _ctx: &PipelineContext<'_>,
            layered: LayeredGraph,
        ) -> OrderedGraph {
            OrderedGraph {
                layered,
                crossings: 4242,
            }
        }
    }

    #[test]
    fn default_pipeline_matches_standard() {
        // `Default` must be the documented standard composition, not an empty/zero value.
        let via_default = DefaultPipeline::default();
        let via_standard = DefaultPipeline::standard();
        let opts = LayoutOptions::default();
        let a = via_default.run(&chain(), &opts).expect("default layout");
        let b = via_standard.run(&chain(), &opts).expect("standard layout");
        assert_eq!(a, b, "Default must equal standard()");
    }

    #[test]
    fn swapping_the_cycle_breaker_changes_nothing_on_an_already_acyclic_graph() {
        // Sanity check that the builder threads the custom stage through without breaking layout.
        let custom = LayoutPipeline::standard().with_cycle_breaker(NoOpCycleBreaker);
        let res = custom
            .run(&chain(), &LayoutOptions::default())
            .expect("custom breaker layout");
        assert_eq!(res.nodes.len(), 3);
        assert_eq!(res.edges.len(), 2);
        assert_eq!(res.metrics.reversed_edges, 0);
        assert_eq!(res.metrics.layer_count, 3);
    }

    #[test]
    fn custom_crossing_minimizer_sentinel_reaches_the_public_metrics() {
        // A swapped Stage 3 must be the one whose output lands in `LayoutResult::metrics`,
        // proving `with_crossing_minimizer` is not silently ignored.
        let custom = LayoutPipeline::standard().with_crossing_minimizer(SentinelCrossingMinimizer);
        let res = custom
            .run(&chain(), &LayoutOptions::default())
            .expect("custom crossing layout");
        assert_eq!(
            res.metrics.crossings, 4242,
            "metrics.crossings must come from the swapped minimiser"
        );
    }

    #[test]
    fn empty_graph_short_circuits_to_a_default_result() {
        let res = DefaultPipeline::standard()
            .run(&Graph::default(), &LayoutOptions::default())
            .expect("empty layout");
        assert_eq!(res, LayoutResult::default());
    }

    #[test]
    fn invalid_input_is_rejected_before_any_stage_runs() {
        let bad = Graph {
            nodes: vec![Node::new(0, f32::NAN, 40.0)],
            ..Graph::default()
        };
        assert!(DefaultPipeline::standard()
            .run(&bad, &LayoutOptions::default())
            .is_err());
    }
}
