//! Shared layer-axis measurement helpers and lightweight `CompactAlignedPlacer`.

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::math::clamp_f32;
use crate::geom::AxisFrame;
use crate::model::{NodePlacement, Point};
use crate::pipeline::ir::{OrderedGraph, PipelineContext, PlacedGraph};
use crate::pipeline::traits::CoordinateAssigner;

use super::{groups, ports};

/// Lightweight alternative Stage 4 strategy: centers every layer along the secondary axis.
#[derive(Debug, Clone, Copy, Default)]
pub struct CompactAlignedPlacer;

impl CoordinateAssigner for CompactAlignedPlacer {
    fn assign_coordinates(&self, ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph {
        let frame = AxisFrame::new(ctx.options.direction);
        let real_count = ordered.layered.real_node_count;
        let total_count = ordered.layered.total_node_count;
        let primary = compute_primary_layout(ctx, &ordered.layered.layers, real_count, frame);

        let layer_count = ordered.layered.layers.len();
        let mut layer_spans = vec![0.0_f32; layer_count];
        let mut max_span = 0.0_f32;

        for (l, layer) in ordered.layered.layers.iter().enumerate() {
            let mut span = 0.0_f32;
            for (idx, &v) in layer.iter().enumerate() {
                span += vertex_secondary_dim(ctx, real_count, v, frame);
                if idx + 1 < layer.len() {
                    span += vertex_gap(ctx, real_count, v, layer[idx + 1]);
                }
            }
            layer_spans[l] = span;
            if span > max_span {
                max_span = span;
            }
        }

        let total_secondary = max_span + ctx.options.padding * 2.0;
        let mut centers = vec![0.0_f32; total_count];

        for (l, layer) in ordered.layered.layers.iter().enumerate() {
            let mut cursor_s = ctx.options.padding + (max_span - layer_spans[l]) * 0.5;
            if ctx.options.stability_weight > 0.0 && layer.len() == 1 && layer[0] < real_count {
                let u = layer[0];
                if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[u].id) {
                    let prev_s = frame.secondary_of(prev.x, prev.y);
                    let s_dim = vertex_secondary_dim(ctx, real_count, u, frame);
                    let min_s = ctx.options.padding;
                    let max_s = (total_secondary - ctx.options.padding - s_dim).max(min_s);
                    let clamped = clamp_f32(prev_s, min_s, max_s);
                    cursor_s = cursor_s * (1.0 - ctx.options.stability_weight)
                        + clamped * ctx.options.stability_weight;
                }
            }

            for (idx, &v) in layer.iter().enumerate() {
                let s_dim = vertex_secondary_dim(ctx, real_count, v, frame);
                centers[v] = cursor_s + s_dim * 0.5;
                cursor_s += s_dim;
                if idx + 1 < layer.len() {
                    cursor_s += vertex_gap(ctx, real_count, v, layer[idx + 1]);
                }
            }
        }

        assemble_placed_graph(ctx, ordered, &primary, &centers, total_secondary, frame)
    }
}

/// Primary-axis offsets and extents per layer.
pub(super) struct PrimaryLayout {
    pub(super) extent: Vec<f32>,
    pub(super) offset: Vec<f32>,
    pub(super) total_primary: f32,
}

pub(super) fn compute_primary_layout(
    ctx: &PipelineContext<'_>,
    layers: &[Vec<usize>],
    real_count: usize,
    frame: AxisFrame,
) -> PrimaryLayout {
    let layer_count = layers.len();
    let mut extent = vec![0.0_f32; layer_count];

    for (l, layer) in layers.iter().enumerate() {
        let mut max_p = 0.0_f32;
        for &v in layer {
            let p_dim = vertex_primary_dim(ctx, real_count, v, frame);
            if p_dim > max_p {
                max_p = p_dim;
            }
        }
        extent[l] = max_p;
    }

    let mut offset = vec![0.0_f32; layer_count];
    let mut cursor_p = ctx.options.padding;
    for l in 0..layer_count {
        offset[l] = cursor_p;
        cursor_p += extent[l];
        if l + 1 < layer_count {
            let mut gap = ctx.options.layer_spacing;
            if !ctx.graph.groups.is_empty() {
                let mut max_walls = 0_usize;
                for &u in &layers[l] {
                    let ga = (u < real_count)
                        .then(|| ctx.graph.nodes[u].group_id)
                        .flatten();
                    for &v in &layers[l + 1] {
                        let gb = (v < real_count)
                            .then(|| ctx.graph.nodes[v].group_id)
                            .flatten();
                        let w = groups::group_boundary_count(&ctx.graph.groups, ga, gb);
                        if w > max_walls {
                            max_walls = w;
                        }
                    }
                }
                if max_walls > 2 {
                    gap = gap.max((max_walls as f32) * ctx.options.group_padding);
                }
            }
            cursor_p += gap;
        }
    }

    PrimaryLayout {
        extent,
        offset,
        total_primary: cursor_p + ctx.options.padding,
    }
}

#[inline]
pub(super) fn vertex_primary_dim(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    v: usize,
    frame: AxisFrame,
) -> f32 {
    if v < real_count {
        let node = &ctx.graph.nodes[v];
        frame.dims(node.width, node.height).0
    } else {
        0.0
    }
}

#[inline]
pub(super) fn vertex_secondary_dim(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    v: usize,
    frame: AxisFrame,
) -> f32 {
    if v < real_count {
        let node = &ctx.graph.nodes[v];
        frame.dims(node.width, node.height).1
    } else {
        0.0
    }
}

#[inline]
pub(super) fn vertex_gap(ctx: &PipelineContext<'_>, real_count: usize, a: usize, b: usize) -> f32 {
    if a >= real_count && b >= real_count {
        return ctx.options.edge_spacing.max(4.0);
    }
    let ga = (a < real_count)
        .then(|| ctx.graph.nodes[a].group_id)
        .flatten();
    let gb = (b < real_count)
        .then(|| ctx.graph.nodes[b].group_id)
        .flatten();
    let walls = groups::group_boundary_count(&ctx.graph.groups, ga, gb);
    ctx.options.node_spacing + (walls as f32) * ctx.options.group_padding
}

#[inline]
pub(super) fn center_distance(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    a: usize,
    b: usize,
    frame: AxisFrame,
) -> f32 {
    0.5 * vertex_secondary_dim(ctx, real_count, a, frame)
        + vertex_gap(ctx, real_count, a, b)
        + 0.5 * vertex_secondary_dim(ctx, real_count, b, frame)
}

/// Project canonical primary layout and secondary vertex centers into world coordinates.
pub(super) fn assemble_placed_graph(
    ctx: &PipelineContext<'_>,
    ordered: OrderedGraph,
    primary: &PrimaryLayout,
    secondary_centers: &[f32],
    total_secondary: f32,
    frame: AxisFrame,
) -> PlacedGraph {
    let real_count = ordered.layered.real_node_count;
    let dummy_count = ordered.layered.dummy_count();
    let layer_count = ordered.layered.layers.len();

    let mut centers = secondary_centers.to_vec();
    let mut adj_total_secondary = total_secondary;
    if ctx.graph.nodes.iter().any(|n| n.group_id.is_some()) {
        adj_total_secondary = separate_overlapping_groups(
            ctx,
            &ordered.layered.layers,
            &ordered.layered.layer_of_node,
            primary,
            &mut centers,
            adj_total_secondary,
            frame,
        );
    }

    let mut placed_nodes = vec![
        NodePlacement {
            id: 0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            layer: 0,
            order: 0,
        };
        real_count
    ];
    let mut dummy_points = vec![Point::default(); dummy_count];
    let mut layer_primary_bounds = vec![(0.0_f32, 0.0_f32); layer_count];

    for (l, layer) in ordered.layered.layers.iter().enumerate() {
        let p_base = primary.offset[l];
        let p_extent = primary.extent[l];

        // Compute world primary bounds for this layer (used by Stage 5 channel placement).
        let (start_x, start_y) =
            frame.to_world_origin(p_base, p_extent, 0.0, primary.total_primary);
        let p_world_start = if ctx.options.direction.is_horizontal() {
            start_x
        } else {
            start_y
        };
        layer_primary_bounds[l] = (p_world_start, p_world_start + p_extent);

        let mut real_order = 0_u32;
        for &v in layer {
            if v < real_count {
                let node = &ctx.graph.nodes[v];
                let (p_dim, s_dim) = frame.dims(node.width, node.height);
                let p_coord = p_base + (p_extent - p_dim) * 0.5;
                let s_coord = centers[v] - s_dim * 0.5;
                let (x, y) = frame.to_world_origin(p_coord, p_dim, s_coord, primary.total_primary);

                placed_nodes[v] = NodePlacement {
                    id: node.id,
                    x,
                    y,
                    width: node.width,
                    height: node.height,
                    layer: ordered.layered.layer_of_node[v] as u32,
                    order: real_order,
                };
                real_order += 1;
            } else {
                let p_mid = p_base + p_extent * 0.5;
                let (x, y) = frame.to_world_origin(p_mid, 0.0, centers[v], primary.total_primary);
                dummy_points[v - real_count] = Point::new(x, y);
            }
        }
    }

    let mut placed_ports = ports::place_ports(ctx.graph, &placed_nodes, ctx.options.direction);
    let mut placed_groups =
        groups::compute_group_bounds(ctx.graph, &placed_nodes, ctx.options.group_padding);
    let (mut total_width, mut total_height) =
        frame.to_world_bounds(primary.total_primary, adj_total_secondary);

    // If deep nested group padding extends above/left of origin, shift cleanly into >= 0 space.
    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    for gb in &placed_groups {
        min_x = min_x.min(gb.x);
        min_y = min_y.min(gb.y);
    }
    if min_x < 0.0 || min_y < 0.0 {
        let sx = if min_x < 0.0 {
            -min_x + ctx.options.padding
        } else {
            0.0
        };
        let sy = if min_y < 0.0 {
            -min_y + ctx.options.padding
        } else {
            0.0
        };
        shift_placed_origin(
            &mut placed_nodes,
            &mut placed_ports,
            &mut dummy_points,
            &mut placed_groups,
            &mut layer_primary_bounds,
            ctx.options.direction.is_horizontal(),
            sx,
            sy,
        );
        total_width += sx;
        total_height += sy;
    }

    PlacedGraph {
        ordered,
        nodes: placed_nodes,
        ports: placed_ports,
        dummy_points,
        layer_primary_bounds,
        groups: placed_groups,
        total_width,
        total_height,
    }
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn shift_placed_origin(
    nodes: &mut [NodePlacement],
    ports: &mut [crate::model::PortPlacement],
    dummies: &mut [Point],
    groups: &mut [crate::model::GroupBounds],
    layer_bounds: &mut [(f32, f32)],
    horizontal: bool,
    sx: f32,
    sy: f32,
) {
    for n in nodes {
        n.x += sx;
        n.y += sy;
    }
    for p in ports {
        p.x += sx;
        p.y += sy;
    }
    for dp in dummies {
        dp.x += sx;
        dp.y += sy;
    }
    for gb in groups {
        gb.x += sx;
        gb.y += sy;
    }
    let ps = if horizontal { sx } else { sy };
    for b in layer_bounds {
        b.0 += ps;
        b.1 += ps;
    }
}

/// Separate any sibling groups whose multi-layer bounding boxes overlap in both axes,
/// while preserving intra-layer non-overlap invariants.
fn separate_overlapping_groups(
    ctx: &PipelineContext<'_>,
    layers: &[Vec<usize>],
    layer_of_node: &[usize],
    primary: &PrimaryLayout,
    centers: &mut [f32],
    total_secondary: f32,
    frame: AxisFrame,
) -> f32 {
    let real_count = ctx.graph.nodes.len();
    let gdefs = &ctx.graph.groups;

    // Collect distinct active groups `(gid, parent, depth)` without allocating SortedMaps.
    let mut active: Vec<(u32, Option<u32>, usize)> = Vec::new();
    for node in &ctx.graph.nodes {
        let Some(mut cur) = node.group_id else {
            continue;
        };
        let mut steps = 0;
        loop {
            if !active.iter().any(|&(id, _, _)| id == cur) {
                active.push((
                    cur,
                    groups::parent_of(gdefs, cur),
                    groups::group_depth(gdefs, cur),
                ));
            }
            let Some(p) = groups::parent_of(gdefs, cur) else {
                break;
            };
            cur = p;
            steps += 1;
            if steps > gdefs.len() {
                break;
            }
        }
    }
    if active.len() <= 1 {
        return total_secondary;
    }

    // Deduplicate `(parent, depth)` levels, deepest first, avoiding nested `Vec<Vec<u32>>`.
    let mut levels: Vec<(Option<u32>, usize)> = Vec::new();
    for &(_, parent, depth) in &active {
        if !levels.iter().any(|&(p, _)| p == parent) {
            levels.push((parent, depth));
        }
    }
    for i in 1..levels.len() {
        let mut j = i;
        while j > 0 && levels[j].1 > levels[j - 1].1 {
            levels.swap(j, j - 1);
            j -= 1;
        }
    }

    let pad = ctx.options.group_padding;
    let sep_gap = ctx.options.node_spacing.max(8.0);
    let mut boxes: Vec<(u32, f32, f32, f32, f32)> = Vec::new();

    for (parent, _) in levels {
        boxes.clear();
        for &(sg, p, sg_depth) in &active {
            if p != parent {
                continue;
            }
            let mut min_p = f32::INFINITY;
            let mut max_p = f32::NEG_INFINITY;
            let mut min_s = f32::INFINITY;
            let mut max_s = f32::NEG_INFINITY;
            let mut max_sub_depth = 1_usize;

            for (u, node) in ctx.graph.nodes.iter().enumerate() {
                if let Some(gid) = node.group_id {
                    if groups::is_in_group(gdefs, gid, sg) {
                        let sub = groups::group_depth(gdefs, gid).saturating_sub(sg_depth) + 1;
                        if sub > max_sub_depth {
                            max_sub_depth = sub;
                        }
                        let l = layer_of_node[u];
                        let (p_dim, s_dim) = frame.dims(node.width, node.height);
                        let p0 = primary.offset[l] + (primary.extent[l] - p_dim) * 0.5;
                        let s0 = centers[u] - s_dim * 0.5;
                        min_p = min_p.min(p0);
                        max_p = max_p.max(p0 + p_dim);
                        min_s = min_s.min(s0);
                        max_s = max_s.max(s0 + s_dim);
                    }
                }
            }
            let extra = (max_sub_depth as f32) * pad;
            if min_p.is_finite() {
                boxes.push((
                    sg,
                    min_p - extra,
                    max_p + extra,
                    min_s - extra,
                    max_s + extra,
                ));
            }
        }
        if boxes.len() <= 1 {
            continue;
        }

        // Order siblings by secondary center via insertion sort (zero extra sort_by monomorphization).
        for i in 1..boxes.len() {
            let mut j = i;
            while j > 0 {
                let cj = (boxes[j].3 + boxes[j].4) * 0.5;
                let cp = (boxes[j - 1].3 + boxes[j - 1].4) * 0.5;
                if cj < cp
                    || (crate::geom::math::abs_f32(cj - cp) < 1e-4 && boxes[j].0 < boxes[j - 1].0)
                {
                    boxes.swap(j, j - 1);
                    j -= 1;
                } else {
                    break;
                }
            }
        }

        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let p_overlap = boxes[i].2 > boxes[j].1 && boxes[j].2 > boxes[i].1;
                if p_overlap && boxes[i].4 + sep_gap > boxes[j].3 {
                    let delta = (boxes[i].4 + sep_gap) - boxes[j].3;
                    let target_gid = boxes[j].0;
                    boxes[j].3 += delta;
                    boxes[j].4 += delta;
                    for (u, node) in ctx.graph.nodes.iter().enumerate() {
                        if node
                            .group_id
                            .is_some_and(|gid| groups::is_in_group(gdefs, gid, target_gid))
                        {
                            centers[u] += delta;
                        }
                    }
                }
            }
        }
    }

    // Re-enforce monotonic intra-layer separation so pushing a group never creates node overlaps.
    let mut max_edge = total_secondary - ctx.options.padding;
    for layer in layers {
        for idx in 1..layer.len() {
            let prev = layer[idx - 1];
            let curr = layer[idx];
            let min_c = centers[prev] + center_distance(ctx, real_count, prev, curr, frame);
            if centers[curr] < min_c {
                centers[curr] = min_c;
            }
        }
        for &v in layer {
            let edge = centers[v] + vertex_secondary_dim(ctx, real_count, v, frame) * 0.5;
            if edge > max_edge {
                max_edge = edge;
            }
        }
    }

    (max_edge + ctx.options.padding).max(total_secondary)
}
