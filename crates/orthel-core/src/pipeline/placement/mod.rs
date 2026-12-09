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
        let frame = crate::geom::AxisFrame::new(ctx.options.direction);
        let primary = nodes::compute_primary_layout(
            ctx,
            &ordered.layered.layers,
            &ordered.layered.layer_of_node,
            ordered.layered.real_node_count,
            frame,
        );
        let (centers, total_secondary) = match self.0 {
            PlacementStrategy::Balanced => brandes_kopf::compute_bk_centers(ctx, &ordered, frame),
            PlacementStrategy::Compact => nodes::compute_compact_centers(ctx, &ordered, frame),
        };
        nodes::assemble_placed_graph(ctx, ordered, &primary, &centers, total_secondary, frame)
    }
}

/// Project a balanced drawing into its narrowest feasible layer band. Subtracting
/// tight-prefix centers turns the separation constraints into monotone offsets;
/// clipping these offsets to a common interval keeps every original gap legal.
pub(super) fn band_placement(ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph {
    let frame = crate::geom::AxisFrame::new(ctx.options.direction);
    let primary = nodes::compute_primary_layout(
        ctx,
        &ordered.layered.layers,
        &ordered.layered.layer_of_node,
        ordered.layered.real_node_count,
        frame,
    );
    let (mut centers, width) = brandes_kopf::compute_bk_centers(ctx, &ordered, frame);
    let (packed, band) = nodes::compute_compact_centers(ctx, &ordered, frame);
    let pad = ctx.options.padding;
    for layer in &ordered.layered.layers {
        let Some(&first) = layer.first() else {
            continue;
        };
        let slack = (packed[first]
            - 0.5
                * nodes::vertex_secondary_dim(ctx, ordered.layered.real_node_count, first, frame)
            - pad)
            .max(0.0);
        for &v in layer {
            centers[v] = packed[v]
                + crate::geom::math::clamp_f32(
                    centers[v] - 0.5 * (width - band) - packed[v],
                    -slack,
                    slack,
                );
        }
    }
    nodes::assemble_placed_graph(ctx, ordered, &primary, &centers, band, frame)
}

/// Estimate straight-through trunks before routing: match at most one predecessor
/// and one successor per vertex (including dummies). Relax whole rows toward the
/// spine of each chain, retaining order and the prescribed gaps.
pub(super) fn trunk_placement(ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph {
    use crate::geom::math::{abs_f32, clamp_f32, cmp_f32};
    use crate::index::sort::{iota, sort_usize_by};
    use alloc::{vec, vec::Vec};
    let frame = crate::geom::AxisFrame::new(ctx.options.direction);
    let layered = &ordered.layered;
    let primary = nodes::compute_primary_layout(
        ctx,
        &layered.layers,
        &layered.layer_of_node,
        layered.real_node_count,
        frame,
    );
    let (mut centers, band) = nodes::compute_compact_centers(ctx, &ordered, frame);
    let tight = centers.clone();
    let vertex_count = centers.len();
    let mut next_vertex = vec![vertex_count; vertex_count];
    let mut previous_vertex = vec![vertex_count; vertex_count];
    let mut edges = iota(layered.segment_edges.len());
    let score = |i: usize| {
        let edge = layered.segment_edges[i];
        let extent = |v| nodes::vertex_secondary_dim(ctx, layered.real_node_count, v, frame);
        let distance = abs_f32(centers[edge.source] - centers[edge.target])
            / (1. + 0.5 * (extent(edge.source) + extent(edge.target)));
        distance
            / (1.
                + f32::from(u8::from(edge.source >= layered.real_node_count))
                + f32::from(u8::from(edge.target >= layered.real_node_count)))
    };
    sort_usize_by(&mut edges, &mut |a, b| {
        cmp_f32(score(a), score(b)).then(a.cmp(&b))
    });
    for i in edges {
        let edge = layered.segment_edges[i];
        if next_vertex[edge.source] == vertex_count && previous_vertex[edge.target] == vertex_count
        {
            next_vertex[edge.source] = edge.target;
            previous_vertex[edge.target] = edge.source;
        }
    }
    let mut goal = vec![0.; vertex_count];
    for _ in 0..3 {
        for (head, &previous) in previous_vertex.iter().enumerate() {
            if previous != vertex_count {
                continue;
            }
            let mut v = head;
            let (mut sum, mut count) = (0., 0.);
            while v != vertex_count {
                sum += centers[v];
                count += 1.;
                v = next_vertex[v];
            }
            v = head;
            while v != vertex_count {
                goal[v] = sum / count;
                v = next_vertex[v];
            }
        }
        // In tight-prefix coordinates feasible offsets are nondecreasing.
        // Pool adjacent violating blocks to solve least-squares projection.
        let mut blocks: Vec<(usize, f32)> = Vec::new();
        for row in &layered.layers {
            if row.is_empty() {
                continue;
            }
            blocks.clear();
            let v = row[0];
            let slack = (tight[v]
                - 0.5 * nodes::vertex_secondary_dim(ctx, layered.real_node_count, v, frame)
                - ctx.options.padding)
                .max(0.);
            for &u in row {
                blocks.push((1, goal[u] - tight[u]));
                while blocks.len() > 1 {
                    let last = blocks.len() - 1;
                    let (right_count, right_mean) = blocks[last];
                    let (left_count, left_mean) = blocks[last - 1];
                    if left_mean <= right_mean {
                        break;
                    }
                    blocks[last - 1] = (
                        left_count + right_count,
                        (left_mean * left_count as f32 + right_mean * right_count as f32)
                            / (left_count + right_count) as f32,
                    );
                    blocks.pop();
                }
            }
            let mut pos = 0;
            for &(count, off) in &blocks {
                for &v in &row[pos..pos + count] {
                    centers[v] = tight[v] + clamp_f32(off, -slack, slack);
                }
                pos += count;
            }
        }
    }
    nodes::assemble_placed_graph(ctx, ordered, &primary, &centers, band, frame)
}
