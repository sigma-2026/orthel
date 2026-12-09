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
        let primary = compute_primary_layout(
            ctx,
            &ordered.layered.layers,
            &ordered.layered.layer_of_node,
            ordered.layered.real_node_count,
            frame,
        );
        let (centers, total_secondary) = compute_compact_centers(ctx, &ordered, frame);
        assemble_placed_graph(ctx, ordered, &primary, &centers, total_secondary, frame)
    }
}

pub(super) fn compute_compact_centers(
    ctx: &PipelineContext<'_>,
    ordered: &OrderedGraph,
    frame: AxisFrame,
) -> (Vec<f32>, f32) {
    let real_count = ordered.layered.real_node_count;
    let total_count = ordered.layered.total_node_count;
    let mut max_span = 0.0_f32;
    let mut centers = vec![0.0_f32; total_count];

    for layer in &ordered.layered.layers {
        let mut cursor_s = 0.0_f32;
        for (idx, &v) in layer.iter().enumerate() {
            let s_dim = vertex_secondary_dim(ctx, real_count, v, frame);
            centers[v] = cursor_s + s_dim * 0.5;
            cursor_s += s_dim
                + if idx + 1 < layer.len() {
                    vertex_gap(ctx, real_count, v, layer[idx + 1])
                } else {
                    0.0
                };
        }
        max_span = max_span.max(cursor_s);
    }

    let total_secondary = max_span + ctx.options.padding * 2.0;
    for layer in &ordered.layered.layers {
        let Some(&last) = layer.last() else {
            continue;
        };
        let span = centers[last] + 0.5 * vertex_secondary_dim(ctx, real_count, last, frame);
        let mut offset_s = ctx.options.padding + (max_span - span) * 0.5;
        if ctx.options.stability_weight > 0.0 && layer.len() == 1 && layer[0] < real_count {
            let u = layer[0];
            if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[u].id) {
                let s_dim = vertex_secondary_dim(ctx, real_count, u, frame);
                let min_s = ctx.options.padding;
                let clamped = clamp_f32(
                    frame.secondary_of(prev.x, prev.y),
                    min_s,
                    (total_secondary - ctx.options.padding - s_dim).max(min_s),
                );
                offset_s = offset_s * (1.0 - ctx.options.stability_weight)
                    + clamped * ctx.options.stability_weight;
            }
        }
        for &v in layer {
            centers[v] += offset_s;
        }
    }

    (centers, total_secondary)
}

/// Primary-axis offsets and extents per layer.
pub(super) struct PrimaryLayout {
    pub(super) extent: Vec<f32>,
    pub(super) offset: Vec<f32>,
    pub(super) total_primary: f32,
}

#[inline(never)]
pub(super) fn compute_primary_layout(
    ctx: &PipelineContext<'_>,
    layers: &[Vec<usize>],
    layer_of_node: &[usize],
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

    // Expand inter-layer channels for edge labels and dense parallel vertical trunks.
    let ch_count = layer_count.saturating_sub(1);
    let mut channel_label_p = vec![0.0_f32; ch_count];
    let mut channel_edges = vec![0_u32; ch_count];
    for e in &ctx.graph.edges {
        if e.source_node == e.target_node {
            continue;
        }
        let la = layer_of_node[e.source_node as usize];
        let lb = layer_of_node[e.target_node as usize];
        let (lo, hi) = if la < lb { (la, lb) } else { (lb, la) };
        if hi > lo && lo < ch_count {
            if hi - lo == 1 {
                channel_edges[lo] = channel_edges[lo].saturating_add(1);
            }
            if e.label_width > 0.0 && e.label_height > 0.0 {
                let mid_ch = (lo + hi - 1) / 2;
                let lp = frame.dims(e.label_width, e.label_height).0;
                if lp > channel_label_p[mid_ch] {
                    channel_label_p[mid_ch] = lp;
                }
            }
        }
    }

    let mut offset = vec![0.0_f32; layer_count];
    let mut cursor_p = ctx.options.padding;
    for l in 0..layer_count {
        offset[l] = cursor_p;
        cursor_p += extent[l];
        if l + 1 < layer_count {
            let mut gap = ctx.options.layer_spacing;
            if channel_edges[l] > 10 {
                let extra_tracks = (channel_edges[l].min(24) - 10) as f32;
                gap = gap.max(
                    ctx.options.layer_spacing + extra_tracks * (ctx.options.edge_spacing * 0.5),
                );
            }
            if channel_label_p[l] > 0.0 {
                gap = gap.max(channel_label_p[l] + ctx.options.edge_spacing * 2.0 + 16.0);
            }
            if ctx.graph.nodes.iter().any(|n| n.group_id.is_some()) {
                let mut max_walls = 0_usize;
                for &ua in &layers[l] {
                    if ua >= real_count {
                        continue;
                    }
                    let ga = ctx.graph.nodes[ua].group_id;
                    for &ub in &layers[l + 1] {
                        if ub >= real_count {
                            continue;
                        }
                        max_walls = max_walls.max(groups::group_boundary_count(
                            &ctx.graph.groups,
                            ga,
                            ctx.graph.nodes[ub].group_id,
                        ));
                    }
                }
                if max_walls > 0 {
                    let wall_clear = ctx.options.node_spacing.max(24.0);
                    gap = gap.max((max_walls as f32) * ctx.options.group_padding + wall_clear);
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

#[inline(never)]
fn vertex_dims(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    v: usize,
    frame: AxisFrame,
) -> (f32, f32) {
    if v < real_count {
        let node = &ctx.graph.nodes[v];
        frame.dims(node.width, node.height)
    } else {
        (0.0, 0.0)
    }
}

#[inline]
pub(super) fn vertex_primary_dim(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    v: usize,
    frame: AxisFrame,
) -> f32 {
    vertex_dims(ctx, real_count, v, frame).0
}

#[inline]
pub(super) fn vertex_secondary_dim(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    v: usize,
    frame: AxisFrame,
) -> f32 {
    vertex_dims(ctx, real_count, v, frame).1
}

#[inline(never)]
pub(super) fn vertex_gap(ctx: &PipelineContext<'_>, real_count: usize, a: usize, b: usize) -> f32 {
    if a >= real_count && b >= real_count {
        return ctx.options.edge_spacing.max(4.0);
    }
    if a >= real_count || b >= real_count {
        return ctx.options.edge_spacing.max(ctx.options.node_spacing * 0.5);
    }
    let ga = ctx.graph.nodes[a].group_id;
    let gb = ctx.graph.nodes[b].group_id;
    let walls = groups::group_boundary_count(&ctx.graph.groups, ga, gb);
    let (sa, sb) = if ctx.options.direction.is_horizontal() {
        (crate::model::PortSide::South, crate::model::PortSide::North)
    } else {
        (crate::model::PortSide::East, crate::model::PortSide::West)
    };
    let mut perp = 0.0_f32;
    for p in &ctx.graph.ports {
        let ni = p.node_index as usize;
        if (ni == a && p.side == sa) || (ni == b && p.side == sb) {
            perp = ctx.options.edge_spacing * 1.5;
            break;
        }
    }
    ctx.options.node_spacing + perp + (walls as f32) * ctx.options.group_padding
}

#[inline(never)]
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
    mut ordered: OrderedGraph,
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
    let has_groups = ctx.graph.nodes.iter().any(|n| n.group_id.is_some());
    if has_groups {
        adj_total_secondary = separate_overlapping_groups(
            ctx,
            &mut ordered.layered,
            primary,
            &mut centers,
            adj_total_secondary,
            frame,
        );
        // Recompute crossings after group separation may have reordered intra-layer positions.
        let mut pos_in_layer = vec![0_usize; ordered.layered.total_node_count];
        for layer in &ordered.layered.layers {
            for (idx, &v) in layer.iter().enumerate() {
                pos_in_layer[v] = idx;
            }
        }
        ordered.crossings = crate::pipeline::crossing::count_all_crossings(
            &ordered.layered.segment_edges,
            &ordered.layered.layer_of_node,
            &ordered.layered.layers,
            &pos_in_layer,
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
            }
        }
    }

    let mut placed_ports = ports::place_ports(ctx.graph, &placed_nodes, ctx.options.direction);
    if !has_groups {
        adj_total_secondary = straighten_edges_by_face_overlap(
            ctx,
            &ordered.layered,
            &mut centers,
            &mut placed_nodes,
            &mut placed_ports,
            adj_total_secondary,
            frame,
        );
        if super::brandes_kopf::apply_mental_map_damping(ctx, real_count, &mut centers, frame) {
            adj_total_secondary = enforce_separation_and_normalize(
                ctx,
                &ordered.layered.layers,
                real_count,
                &mut centers,
                frame,
            );
            for (l, layer) in ordered.layered.layers.iter().enumerate() {
                let p_base = primary.offset[l];
                let p_extent = primary.extent[l];
                for &v in layer {
                    if v < real_count {
                        let node = &ctx.graph.nodes[v];
                        let (p_dim, s_dim) = frame.dims(node.width, node.height);
                        let p_coord = p_base + (p_extent - p_dim) * 0.5;
                        let s_coord = centers[v] - s_dim * 0.5;
                        let (x, y) =
                            frame.to_world_origin(p_coord, p_dim, s_coord, primary.total_primary);
                        placed_nodes[v].x = x;
                        placed_nodes[v].y = y;
                    }
                }
            }
            placed_ports = ports::place_ports(ctx.graph, &placed_nodes, ctx.options.direction);
        }
    }
    if dummy_count > 0 {
        straighten_dummy_chains(ctx, &ordered.layered, &mut centers, &placed_ports, frame);
    }
    let placed_groups = groups::compute_group_bounds(
        ctx.graph,
        &placed_nodes,
        ctx.options.group_padding,
        ctx.options.group_padding_top,
    );
    if dummy_count > 0 && !placed_groups.is_empty() {
        nudge_dummies_off_group_borders(
            ctx,
            &ordered.layered,
            primary,
            &mut centers,
            &placed_groups,
            frame,
        );
    }
    for d in 0..dummy_count {
        adj_total_secondary =
            adj_total_secondary.max(centers[real_count + d] + ctx.options.padding);
    }
    for (d, dp) in dummy_points.iter_mut().enumerate() {
        let v = real_count + d;
        let l = ordered.layered.layer_of_node[v];
        let p_mid = primary.offset[l] + primary.extent[l] * 0.5;
        let (x, y) = frame.to_world_origin(p_mid, 0.0, centers[v], primary.total_primary);
        *dp = Point::new(x, y);
    }
    let (total_width, total_height) =
        frame.to_world_bounds(primary.total_primary, adj_total_secondary);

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

/// One adjacent-layer connection of a real node: the interval of secondary offsets
/// (relative to each endpoint's center) at which the edge may attach.
#[derive(Clone, Copy)]
struct StraightEnd {
    owner: usize,
    other: usize,
    own_lo: f32,
    own_hi: f32,
    other_lo: f32,
    other_hi: f32,
}

struct Rec {
    node: usize,
    face: u8,
    other: usize,
    partner: usize,
    port_off: f32,
    portless: bool,
}

/// Bend-minimizing coordinate refinement: slides each real node inside its legal
/// intra-layer gap to the position that makes the largest number of its incident
/// adjacent-layer edges *straight* (source/target attachment intervals overlap, so
/// the router emits a single segment, i.e. zero bends). Ties keep the node as close
/// as possible to its Brandes–Köpf position, so every sweep is monotone and idempotent.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn straighten_edges_by_face_overlap(
    ctx: &PipelineContext<'_>,
    layered: &crate::pipeline::ir::LayeredGraph,
    centers: &mut [f32],
    placed_nodes: &mut [NodePlacement],
    placed_ports: &mut [crate::model::PortPlacement],
    total_secondary: f32,
    frame: AxisFrame,
) -> f32 {
    let horiz = ctx.options.direction.is_horizontal();
    let real_count = layered.real_node_count;
    let layer_count = layered.layers.len();
    let mut max_edge = total_secondary - ctx.options.padding;

    let mut recs: Vec<Rec> = Vec::new();
    for we in &layered.acyclic.edges {
        let orig = &ctx.graph.edges[we.original_index];
        if we.is_self_loop
            || (we.reversed && (orig.source_port.is_some() || orig.target_port.is_some()))
        {
            continue;
        }
        let (src, tgt) = (orig.source_node as usize, orig.target_node as usize);
        let chain = &layered.edge_chains[we.original_index];
        let (src_other, tgt_other) = match (chain.first(), chain.last(), we.reversed) {
            (Some(&f), Some(&l), false) => (f, l),
            (Some(&f), Some(&l), true) => (l, f),
            _ if layered.layer_of_node[src].abs_diff(layered.layer_of_node[tgt]) == 1 => (tgt, src),
            _ => continue,
        };
        let mut off = [0.0_f32; 2];
        let mut portless = [true; 2];
        let mut skip = false;
        for (i, (node, port)) in [(src, orig.source_port), (tgt, orig.target_port)]
            .into_iter()
            .enumerate()
        {
            if let Some(pid) = port {
                let p = &placed_ports[pid as usize];
                if crate::pipeline::routing::geometry::is_perpendicular_side(p.side, horiz) {
                    skip = true;
                }
                off[i] = frame.secondary_of(p.x, p.y) - centers[node];
                portless[i] = false;
            }
        }
        if skip {
            continue;
        }
        let base = recs.len();
        let linked = chain.is_empty();
        let rev = u8::from(we.reversed);
        recs.push(Rec {
            node: src,
            face: rev,
            other: src_other,
            partner: if linked { base + 1 } else { usize::MAX },
            port_off: off[0],
            portless: portless[0],
        });
        recs.push(Rec {
            node: tgt,
            face: 1 - rev,
            other: tgt_other,
            partner: if linked { base } else { usize::MAX },
            port_off: off[1],
            portless: portless[1],
        });
    }

    let mut order: Vec<usize> = (0..recs.len()).filter(|&i| recs[i].portless).collect();
    crate::index::sort::sort_usize_by(&mut order, &mut |a, b| {
        (recs[a].node, recs[a].face)
            .cmp(&(recs[b].node, recs[b].face))
            .then_with(|| {
                crate::geom::math::cmp_f32(centers[recs[a].other], centers[recs[b].other])
            })
            .then_with(|| a.cmp(&b))
    });
    let mut rank = vec![0_usize; recs.len()];
    let mut cnt = vec![1_usize; recs.len()];
    let mut gi = 0;
    while gi < order.len() {
        let key = (recs[order[gi]].node, recs[order[gi]].face);
        let mut gj = gi + 1;
        while gj < order.len() && (recs[order[gj]].node, recs[order[gj]].face) == key {
            gj += 1;
        }
        for (k, &r) in order[gi..gj].iter().enumerate() {
            rank[r] = k;
            cnt[r] = gj - gi;
        }
        gi = gj;
    }
    let desired_px = (ctx.options.edge_spacing * 0.5).max(6.0);
    let interval = |r: usize| -> (f32, f32) {
        let rec = &recs[r];
        if !rec.portless {
            return (rec.port_off, rec.port_off);
        }
        let h = vertex_secondary_dim(ctx, real_count, rec.node, frame);
        let n = cnt[r] as f32;
        let g = (0.84 * h / n).min(desired_px);
        let lo = -0.42 * h + (rank[r] as f32) * g;
        let hi = 0.42 * h - (n - 1.0 - rank[r] as f32) * g;
        if lo <= hi {
            (lo, hi)
        } else {
            let m = 0.5 * (lo + hi);
            (m, m)
        }
    };
    let mut list: Vec<StraightEnd> = Vec::with_capacity(recs.len());
    for (r, rec) in recs.iter().enumerate() {
        let (own_lo, own_hi) = interval(r);
        let (other_lo, other_hi) = if rec.partner == usize::MAX {
            (0.0, 0.0)
        } else {
            interval(rec.partner)
        };
        list.push(StraightEnd {
            owner: rec.node,
            other: rec.other,
            own_lo,
            own_hi,
            other_lo,
            other_hi,
        });
    }
    crate::index::sort::sort_by(&mut list, |a, b| a.owner.cmp(&b.owner));
    let mut start = vec![0_usize; real_count + 1];
    for e in &list {
        start[e.owner + 1] += 1;
    }
    for u in 0..real_count {
        start[u + 1] += start[u];
    }

    let has_ports = !ctx.graph.ports.is_empty();
    let mut cands: Vec<f32> = Vec::new();
    let mut push_cands: Vec<f32> = Vec::new();
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for pass in 0..4 {
        let backward = (pass & 1) != 0;
        for step in 0..layer_count {
            let l = if backward {
                layer_count - 1 - step
            } else {
                step
            };
            let layer = &layered.layers[l];
            let llen = layer.len();
            for p_step in 0..llen {
                let pos = if backward { llen - 1 - p_step } else { p_step };
                let u = layer[pos];
                if u >= real_count || start[u] == start[u + 1] {
                    continue;
                }
                let half_u = 0.5 * vertex_secondary_dim(ctx, real_count, u, frame);
                let cur = centers[u];
                let mut lo = if pos > 0 {
                    centers[layer[pos - 1]]
                        + center_distance(ctx, real_count, layer[pos - 1], u, frame)
                } else {
                    ctx.options.padding + half_u
                };
                let next_hi = if pos + 1 < llen {
                    centers[layer[pos + 1]]
                        - center_distance(ctx, real_count, u, layer[pos + 1], frame)
                } else {
                    f32::INFINITY
                };
                let cap = ctx.options.node_spacing * 3.0 + half_u;
                lo = lo.max(cur - cap);
                let hi = next_hi.min(cur + cap);
                if lo > hi + 0.5 {
                    continue;
                }

                spans.clear();
                cands.clear();
                push_cands.clear();
                cands.push(clamp_f32(cur, lo, hi));
                cands.push(lo);
                cands.push(hi);
                for e in &list[start[u]..start[u + 1]] {
                    let co = centers[e.other];
                    let a = co + e.other_lo - e.own_hi;
                    let b = co + e.other_hi - e.own_lo;
                    spans.push((a, b));
                    cands.push(clamp_f32(a, lo, hi));
                    cands.push(clamp_f32(b, lo, hi));
                    if has_ports && pos + 1 < llen {
                        for x in [a, b] {
                            if x > next_hi + 0.01 && x <= next_hi + 16.0 && x >= lo {
                                push_cands.push(x);
                            }
                        }
                    }
                }
                let score = |x: f32| -> usize {
                    spans
                        .iter()
                        .filter(|&&(a, b)| x >= a - 0.01 && x <= b + 0.01)
                        .count()
                };
                let base = clamp_f32(cur, lo, hi);
                let mut best = base;
                let mut best_score = score(base);
                for &x in &cands {
                    let s = score(x);
                    if s > best_score
                        || (s == best_score
                            && crate::geom::math::abs_f32(x - cur)
                                < crate::geom::math::abs_f32(best - cur) - 0.01)
                    {
                        best = x;
                        best_score = s;
                    }
                }

                if !push_cands.is_empty() {
                    let mut best_net = 0_isize;
                    let mut best_push = 0.0_f32;
                    let mut best_push_x = best;
                    for &x in &push_cands {
                        let s_u = score(x);
                        if s_u <= best_score {
                            continue;
                        }
                        let push = x - next_hi;
                        let mut suffix_delta = 0_isize;
                        for &w in &layer[(pos + 1)..] {
                            if w >= real_count {
                                continue;
                            }
                            let cw = centers[w];
                            let nw = cw + push;
                            for e in &list[start[w]..start[w + 1]] {
                                let co = centers[e.other];
                                let a = co + e.other_lo - e.own_hi;
                                let b = co + e.other_hi - e.own_lo;
                                let before_w = cw >= a - 0.01 && cw <= b + 0.01;
                                let after_w = nw >= a - 0.01 && nw <= b + 0.01;
                                suffix_delta += isize::from(after_w) - isize::from(before_w);
                            }
                        }
                        let gain = isize::try_from(s_u - best_score).unwrap_or(isize::MAX);
                        let net = gain + suffix_delta;
                        if net > best_net || (net > 0 && net == best_net && push < best_push) {
                            best_net = net;
                            best_push = push;
                            best_push_x = x;
                        }
                    }
                    if best_net > 0 {
                        for &w in &layer[(pos + 1)..] {
                            centers[w] += best_push;
                            if w < real_count {
                                let (dx, dy) = if horiz {
                                    (0.0, best_push)
                                } else {
                                    (best_push, 0.0)
                                };
                                placed_nodes[w].x += dx;
                                placed_nodes[w].y += dy;
                                for p in placed_ports.iter_mut() {
                                    if p.node_index as usize == w {
                                        p.x += dx;
                                        p.y += dy;
                                    }
                                }
                                max_edge = max_edge.max(
                                    centers[w]
                                        + 0.5 * vertex_secondary_dim(ctx, real_count, w, frame),
                                );
                            }
                        }
                        best = best_push_x;
                    }
                }

                let delta = best - cur;
                if crate::geom::math::abs_f32(delta) > 0.25 {
                    centers[u] = best;
                    let (dx, dy) = if horiz { (0.0, delta) } else { (delta, 0.0) };
                    placed_nodes[u].x += dx;
                    placed_nodes[u].y += dy;
                    for p in placed_ports.iter_mut() {
                        if p.node_index as usize == u {
                            p.x += dx;
                            p.y += dy;
                        }
                    }
                }
                max_edge = max_edge.max(centers[u] + half_u);
            }
        }
    }

    (max_edge + ctx.options.padding).max(total_secondary)
}

/// Multi-hop Shape-First dummy-chain straightening: aligns entire multi-layer
/// long-edge dummy chains onto a single straight secondary coordinate whenever
/// their legal intra-layer corridors intersect, or piecewise-straight otherwise,
/// with zero added crossings and zero overlaps.
#[inline(never)]
fn straighten_dummy_chains(
    ctx: &PipelineContext<'_>,
    layered: &crate::pipeline::ir::LayeredGraph,
    centers: &mut [f32],
    placed_ports: &[crate::model::PortPlacement],
    frame: AxisFrame,
) {
    let real_count = layered.real_node_count;
    let total_count = layered.total_node_count;
    let horiz = ctx.options.direction.is_horizontal();

    let mut pos_in_layer = vec![0_usize; total_count];
    for layer in &layered.layers {
        for (idx, &v) in layer.iter().enumerate() {
            pos_in_layer[v] = idx;
        }
    }

    let endpoint_face = |node: usize, port: Option<u32>, centers: &[f32]| -> (f32, f32, f32) {
        if let Some(pid) = port {
            let p = &placed_ports[pid as usize];
            if !crate::pipeline::routing::geometry::is_perpendicular_side(p.side, horiz) {
                let s = frame.secondary_of(p.x, p.y);
                return (s, s, s);
            }
        }
        let c = centers[node];
        let half = 0.38 * vertex_secondary_dim(ctx, real_count, node, frame);
        (c - half, c + half, c)
    };

    let base_dummy_gap = ctx.options.edge_spacing.max(10.0);
    let mut bounds: Vec<(f32, f32)> = Vec::new();

    // Reserve secondary-axis room for labeled long-edge dummy corridors adjacent to
    // real nodes so edge labels fit cleanly alongside their own corridor without
    // jumping across unrelated edges.
    let mut dummy_label_s = vec![0.0_f32; total_count - real_count];
    for we in &layered.acyclic.edges {
        let orig = &ctx.graph.edges[we.original_index];
        let lbl_s = if horiz {
            orig.label_height
        } else {
            orig.label_width
        };
        if lbl_s > 0.0 {
            for &d in &layered.edge_chains[we.original_index] {
                dummy_label_s[d - real_count] = lbl_s;
            }
        }
    }
    for layer in &layered.layers {
        for pos in 1..layer.len() {
            let prev = layer[pos - 1];
            let curr = layer[pos];
            if prev < real_count && curr >= real_count {
                let lbl_s = dummy_label_s[curr - real_count];
                if lbl_s > 0.0 {
                    let min_c = centers[prev]
                        + 0.5 * vertex_secondary_dim(ctx, real_count, prev, frame)
                        + lbl_s
                        + 10.0;
                    if centers[curr] < min_c {
                        let push = min_c - centers[curr];
                        for &w in &layer[pos..] {
                            if w >= real_count {
                                centers[w] += push;
                            } else {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    for _pass in 0..2 {
        for we in &layered.acyclic.edges {
            let chain = &layered.edge_chains[we.original_index];
            if chain.is_empty() {
                continue;
            }
            let orig = &ctx.graph.edges[we.original_index];
            let lbl_s = if horiz {
                orig.label_height
            } else {
                orig.label_width
            };
            let dummy_gap = if lbl_s > 0.0 {
                base_dummy_gap.max(lbl_s + 10.0)
            } else {
                base_dummy_gap
            };
            let ((fs0, fs1, s_start), (fe0, fe1, s_end)) = if we.reversed {
                (
                    endpoint_face(orig.target_node as usize, orig.target_port, centers),
                    endpoint_face(orig.source_node as usize, orig.source_port, centers),
                )
            } else {
                (
                    endpoint_face(orig.source_node as usize, orig.source_port, centers),
                    endpoint_face(orig.target_node as usize, orig.target_port, centers),
                )
            };

            bounds.clear();
            let mut common_lo = f32::NEG_INFINITY;
            let mut common_hi = f32::INFINITY;
            let mut valid = true;
            for &d in chain {
                let l = layered.layer_of_node[d];
                let layer = &layered.layers[l];
                let pos = pos_in_layer[d];
                let lo = if pos > 0 {
                    let prev = layer[pos - 1];
                    let gap = if prev < real_count {
                        0.5 * vertex_secondary_dim(ctx, real_count, prev, frame) + dummy_gap
                    } else {
                        center_distance(ctx, real_count, prev, d, frame)
                    };
                    centers[prev] + gap
                } else {
                    ctx.options.padding
                };
                let hi = if pos + 1 < layer.len() {
                    let next = layer[pos + 1];
                    let gap = if next < real_count {
                        0.5 * vertex_secondary_dim(ctx, real_count, next, frame) + dummy_gap
                    } else {
                        center_distance(ctx, real_count, d, next, frame)
                    };
                    centers[next] - gap
                } else {
                    f32::INFINITY
                };
                if lo > hi {
                    valid = false;
                    break;
                }
                bounds.push((lo, hi));
                common_lo = common_lo.max(lo);
                common_hi = common_hi.min(hi);
            }
            if !valid {
                continue;
            }

            if common_lo <= common_hi {
                // Prefer a single straight-through corridor intersecting both endpoint faces,
                // then either endpoint center/face, avoiding accidental bends or micro-jogs.
                let both_lo = common_lo.max(fs0.max(fe0));
                let both_hi = common_hi.min(fs1.min(fe1));
                let target = if both_lo <= both_hi {
                    if s_start >= both_lo && s_start <= both_hi {
                        s_start
                    } else if s_end >= both_lo && s_end <= both_hi {
                        s_end
                    } else {
                        clamp_f32((s_start + s_end) * 0.5, both_lo, both_hi)
                    }
                } else if s_start >= common_lo && s_start <= common_hi {
                    s_start
                } else if s_end >= common_lo && s_end <= common_hi {
                    s_end
                } else if common_lo.max(fs0) <= common_hi.min(fs1) {
                    clamp_f32(s_start, common_lo.max(fs0), common_hi.min(fs1))
                } else if common_lo.max(fe0) <= common_hi.min(fe1) {
                    clamp_f32(s_end, common_lo.max(fe0), common_hi.min(fe1))
                } else {
                    clamp_f32((s_start + s_end) * 0.5, common_lo, common_hi)
                };
                for &d in chain {
                    centers[d] = target;
                }
            } else {
                // Bidirectional prefix/suffix straightening before sweeping middle dummies.
                let mut p_coord = s_start;
                let mut p = 0;
                while p < chain.len() && s_start >= bounds[p].0 && s_start <= bounds[p].1 {
                    p += 1;
                }
                if p == 0 && bounds[0].0.max(fs0) <= bounds[0].1.min(fs1) {
                    p_coord = clamp_f32(s_start, bounds[0].0.max(fs0), bounds[0].1.min(fs1));
                    while p < chain.len() && p_coord >= bounds[p].0 && p_coord <= bounds[p].1 {
                        p += 1;
                    }
                }
                for &d in &chain[..p] {
                    centers[d] = p_coord;
                }

                let mut q_coord = s_end;
                let mut q = chain.len();
                while q > p && s_end >= bounds[q - 1].0 && s_end <= bounds[q - 1].1 {
                    q -= 1;
                }
                if q == chain.len() && q > p {
                    let last = chain.len() - 1;
                    if bounds[last].0.max(fe0) <= bounds[last].1.min(fe1) {
                        q_coord =
                            clamp_f32(s_end, bounds[last].0.max(fe0), bounds[last].1.min(fe1));
                        while q > p && q_coord >= bounds[q - 1].0 && q_coord <= bounds[q - 1].1 {
                            q -= 1;
                        }
                    }
                }
                for &d in &chain[q..] {
                    centers[d] = q_coord;
                }

                let mut cur = if p > 0 { p_coord } else { s_start };
                for (&d, &(lo, hi)) in chain[p..q].iter().zip(bounds[p..q].iter()) {
                    let y = clamp_f32(cur, lo, hi);
                    centers[d] = y;
                    cur = y;
                }
            }
        }
    }
}

/// Keep long-edge dummy chains from running collinearly along (or grazing within
/// `8px` of) any group container's dashed top/bottom border.
#[inline(never)]
fn nudge_dummies_off_group_borders(
    ctx: &PipelineContext<'_>,
    layered: &crate::pipeline::ir::LayeredGraph,
    primary: &PrimaryLayout,
    centers: &mut [f32],
    placed_groups: &[crate::model::GroupBounds],
    frame: AxisFrame,
) {
    const CLEAR: f32 = 8.0;
    let horiz = ctx.options.direction.is_horizontal();
    let real_count = layered.real_node_count;
    let total_count = layered.total_node_count;

    let mut pos_in_layer = vec![0_usize; total_count];
    for layer in &layered.layers {
        for (idx, &v) in layer.iter().enumerate() {
            pos_in_layer[v] = idx;
        }
    }

    for we in &layered.acyclic.edges {
        let chain = &layered.edge_chains[we.original_index];
        if chain.is_empty() {
            continue;
        }
        for &d in chain {
            let l = layered.layer_of_node[d];
            let p_mid = primary.offset[l] + primary.extent[l] * 0.5;
            let (wx, wy) = frame.to_world_origin(p_mid, 0.0, centers[d], primary.total_primary);
            let (wp, ws) = if horiz { (wx, wy) } else { (wy, wx) };

            let layer = &layered.layers[l];
            let pos = pos_in_layer[d];
            let lo = if pos > 0 {
                centers[layer[pos - 1]] + center_distance(ctx, real_count, layer[pos - 1], d, frame)
            } else {
                ctx.options.padding.min(ws)
            };
            let hi = if pos + 1 < layer.len() {
                centers[layer[pos + 1]] - center_distance(ctx, real_count, d, layer[pos + 1], frame)
            } else {
                f32::INFINITY
            };

            for gb in placed_groups {
                let (gp0, gp1, gs0, gs1) = if horiz {
                    (gb.x, gb.x + gb.width, gb.y, gb.y + gb.height)
                } else {
                    (gb.y, gb.y + gb.height, gb.x, gb.x + gb.width)
                };
                if wp < gp0 - CLEAR || wp > gp1 + CLEAR {
                    continue;
                }
                if crate::geom::math::abs_f32(ws - gs0) < CLEAR {
                    let above = gs0 - CLEAR;
                    let below = gs0 + CLEAR;
                    let target = if above >= lo - 12.0 && above <= hi {
                        above
                    } else if below >= lo && below <= hi {
                        below
                    } else {
                        continue;
                    };
                    centers[d] = target;
                    break;
                } else if crate::geom::math::abs_f32(ws - gs1) < CLEAR {
                    let below = gs1 + CLEAR;
                    let above = gs1 - CLEAR;
                    let target = if below >= lo && below <= hi {
                        below
                    } else if above >= lo && above <= hi {
                        above
                    } else {
                        continue;
                    };
                    centers[d] = target;
                    break;
                }
            }
        }
    }
}

#[inline(never)]
pub(crate) fn shift_placed_origin(
    nodes: &mut [NodePlacement],
    ports: &mut [crate::model::PortPlacement],
    groups: &mut [crate::model::GroupBounds],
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
    for gb in groups {
        gb.x += sx;
        gb.y += sy;
    }
}

/// Separate any sibling groups whose multi-layer bounding boxes overlap in both axes,
/// and keep ungrouped nodes outside top-level group boxes while preserving intra-layer
/// non-overlap invariants.
#[inline(never)]
fn separate_overlapping_groups(
    ctx: &PipelineContext<'_>,
    layered: &mut crate::pipeline::ir::LayeredGraph,
    primary: &PrimaryLayout,
    centers: &mut [f32],
    total_secondary: f32,
    frame: AxisFrame,
) -> f32 {
    let layers = &mut layered.layers;
    let layer_of_node = &layered.layer_of_node;
    let real_count = ctx.graph.nodes.len();
    let gdefs = &ctx.graph.groups;
    let (act, max_depth) = groups::collect_active_groups(ctx.graph);
    if max_depth == 0 {
        return total_secondary;
    }

    let pad = ctx.options.group_padding;
    let top_pad = if ctx.options.group_padding_top > 0.0 {
        ctx.options.group_padding_top
    } else {
        pad
    };
    let horiz = ctx.options.direction.is_horizontal();
    let sep_gap = ctx.options.node_spacing.max(8.0);
    let mut boxes: Vec<(u32, crate::geom::Rect)> = Vec::new();
    let mut out_secondary = total_secondary;

    let node_rect = |u: usize, c: &[f32]| -> crate::geom::Rect {
        let node = &ctx.graph.nodes[u];
        let l = layer_of_node[u];
        let (p_dim, s_dim) = frame.dims(node.width, node.height);
        let p0 = primary.offset[l] + (primary.extent[l] - p_dim) * 0.5;
        crate::geom::Rect::from_xywh(p0, c[u] - s_dim * 0.5, p_dim, s_dim)
    };

    for _outer in 0..4 {
        let mut moved = false;
        for depth in (1..=max_depth).rev() {
            for p_idx in 0..act.len() {
                if act[p_idx][2] != depth {
                    continue;
                }
                let parent = act[p_idx][1];
                if (0..p_idx).any(|k| act[k][2] == depth && act[k][1] == parent) {
                    continue;
                }

                boxes.clear();
                for &[sg, par, sg_d] in &act {
                    if par != parent {
                        continue;
                    }
                    let sg_depth = sg_d as usize;
                    let mut r = crate::geom::Rect {
                        min_x: f32::INFINITY,
                        max_x: f32::NEG_INFINITY,
                        min_y: f32::INFINITY,
                        max_y: f32::NEG_INFINITY,
                    };
                    for (u, node) in ctx.graph.nodes.iter().enumerate() {
                        if let Some(gid) = node.group_id {
                            if groups::is_in_group(gdefs, gid, sg) {
                                let sub = (groups::group_depth(gdefs, gid).saturating_sub(sg_depth)
                                    + 1) as f32;
                                let ex = sub * pad;
                                let ex_t = sub * top_pad;
                                let nr = node_rect(u, centers);
                                r.expand(crate::geom::Rect {
                                    min_x: nr.min_x - if horiz { ex } else { ex_t },
                                    max_x: nr.max_x + ex,
                                    min_y: nr.min_y - if horiz { ex_t } else { ex },
                                    max_y: nr.max_y + ex,
                                });
                            }
                        }
                    }
                    if r.min_x.is_finite() {
                        boxes.push((sg, r));
                    }
                }

                let bcount = boxes.len();
                for i in 1..bcount {
                    let mut j = i;
                    while j > 0
                        && boxes[j].1.min_y + boxes[j].1.max_y
                            < boxes[j - 1].1.min_y + boxes[j - 1].1.max_y
                    {
                        boxes.swap(j, j - 1);
                        j -= 1;
                    }
                }
                for i in 0..bcount {
                    let ri = boxes[i].1;
                    for (gid_j, rj) in &mut boxes[(i + 1)..bcount] {
                        if ri.max_x > rj.min_x
                            && rj.max_x > ri.min_x
                            && ri.max_y + sep_gap > rj.min_y
                        {
                            let delta = (ri.max_y + sep_gap) - rj.min_y;
                            let target_gid = *gid_j;
                            rj.min_y += delta;
                            rj.max_y += delta;
                            for (u, node) in ctx.graph.nodes.iter().enumerate() {
                                if node
                                    .group_id
                                    .is_some_and(|gid| groups::is_in_group(gdefs, gid, target_gid))
                                {
                                    centers[u] += delta;
                                }
                            }
                            moved = true;
                        }
                    }
                }

                if !boxes.is_empty() {
                    let expected_owner = (parent != u32::MAX).then_some(parent);
                    for (u, node) in ctx.graph.nodes.iter().enumerate() {
                        if node.group_id != expected_owner {
                            continue;
                        }
                        for bi in 0..boxes.len() {
                            let br = boxes[bi].1;
                            let nr = node_rect(u, centers);
                            if br.max_x + 4.0 > nr.min_x
                                && nr.max_x + 4.0 > br.min_x
                                && br.max_y + sep_gap > nr.min_y
                                && nr.max_y + sep_gap > br.min_y
                            {
                                let half = (nr.max_y - nr.min_y) * 0.5;
                                let up = br.min_y - sep_gap - half;
                                let dn = br.max_y + sep_gap + half;
                                let can_go_up = (centers[u] - up) <= (dn - centers[u])
                                    && boxes[..bi].iter().all(|&(_, pb)| {
                                        pb.max_x + 4.0 <= nr.min_x
                                            || nr.max_x + 4.0 <= pb.min_x
                                            || pb.max_y + sep_gap <= up - half
                                    });
                                if can_go_up {
                                    centers[u] = up;
                                } else {
                                    centers[u] = dn;
                                    let new_bot = dn + half;
                                    for (gid_k, rk) in &mut boxes[(bi + 1)..] {
                                        if rk.max_x + 4.0 > nr.min_x
                                            && nr.max_x + 4.0 > rk.min_x
                                            && new_bot + sep_gap > rk.min_y
                                        {
                                            let delta = (new_bot + sep_gap) - rk.min_y;
                                            let target_gid = *gid_k;
                                            rk.min_y += delta;
                                            rk.max_y += delta;
                                            for (w, wn) in ctx.graph.nodes.iter().enumerate() {
                                                if wn.group_id.is_some_and(|gid| {
                                                    groups::is_in_group(gdefs, gid, target_gid)
                                                }) {
                                                    centers[w] += delta;
                                                }
                                            }
                                        }
                                    }
                                }
                                moved = true;
                            }
                        }
                    }
                }
            }
        }

        if !moved {
            break;
        }

        for we in &layered.acyclic.edges {
            let chain = &layered.edge_chains[we.original_index];
            let steps = chain.len() + 1;
            if steps > 1 {
                let s0 = centers[we.source];
                let ds = (centers[we.target] - s0) / (steps as f32);
                for (k, &d) in chain.iter().enumerate() {
                    centers[d] = s0 + ds * ((k + 1) as f32);
                }
            }
        }

        for layer in layers.iter_mut() {
            crate::index::sort::sort_usize_by(layer, &mut |a, b| {
                crate::geom::math::cmp_f32(centers[a], centers[b]).then_with(|| a.cmp(&b))
            });
        }

        out_secondary = enforce_separation_and_normalize(ctx, layers, real_count, centers, frame)
            .max(out_secondary);
    }

    out_secondary
}

/// Enforce exact non-overlapping separation within every layer and normalize minimum edge to `padding`.
#[inline(never)]
pub(super) fn enforce_separation_and_normalize(
    ctx: &PipelineContext<'_>,
    layers: &[Vec<usize>],
    real_count: usize,
    centers: &mut [f32],
    frame: AxisFrame,
) -> f32 {
    let mut min_edge = f32::INFINITY;
    let mut max_edge = f32::NEG_INFINITY;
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
            let half = 0.5 * vertex_secondary_dim(ctx, real_count, v, frame);
            min_edge = min_edge.min(centers[v] - half);
            max_edge = max_edge.max(centers[v] + half);
        }
    }

    if !min_edge.is_finite() {
        return ctx.options.padding * 2.0;
    }

    let shift = ctx.options.padding - min_edge;
    if crate::geom::math::abs_f32(shift) > 1e-4 {
        for c in centers.iter_mut() {
            *c += shift;
        }
    }

    (max_edge - min_edge) + ctx.options.padding * 2.0
}
