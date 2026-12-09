//! Stage 4 (Default): Clean-room Brandes–Köpf (2001) balanced coordinate assignment.
//!
//! Based on Brandes, U., & Köpf, B. (2001), "Fast and Simple Horizontal Coordinate
//! Assignment" (Graph Drawing 2001, LNCS 2265, pp. 31–44), extended for variable
//! vertex dimensions, dummy-node corridors, stack-safe iterative compaction, and
//! Mental-Map anchor damping (Misue et al. 1995).

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::AxisFrame;
use crate::index::sort::{sort_ord, sort_usize_by};
use crate::index::Csr;
use crate::model::{Direction, PortConstraint, PortSide};
use crate::pipeline::ir::{OrderedGraph, PipelineContext, PlacedGraph};
use crate::pipeline::traits::CoordinateAssigner;

use super::nodes::{
    assemble_placed_graph, center_distance, compute_primary_layout,
    enforce_separation_and_normalize, vertex_secondary_dim,
};

/// Default Stage 4 strategy: Brandes–Köpf 4-alignment median balanced placement
/// with variable-size compaction, dummy-edge straightening, and Mental-Map damping.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrandesKopfPlacer;

impl CoordinateAssigner for BrandesKopfPlacer {
    fn assign_coordinates(&self, ctx: &PipelineContext<'_>, ordered: OrderedGraph) -> PlacedGraph {
        let frame = AxisFrame::new(ctx.options.direction);
        let primary = compute_primary_layout(
            ctx,
            &ordered.layered.layers,
            &ordered.layered.layer_of_node,
            ordered.layered.real_node_count,
            frame,
        );
        let (centers, total_secondary) = compute_bk_centers(ctx, &ordered, frame);
        assemble_placed_graph(ctx, ordered, &primary, &centers, total_secondary, frame)
    }
}

pub(super) fn compute_bk_centers(
    ctx: &PipelineContext<'_>,
    ordered: &OrderedGraph,
    frame: AxisFrame,
) -> (Vec<f32>, f32) {
    let real_count = ordered.layered.real_node_count;
    let total_count = ordered.layered.total_node_count;
    let layers = &ordered.layered.layers;
    if total_count == 0 {
        return (Vec::new(), ctx.options.padding * 2.0);
    }

    let bk = BkGraph::from_ordered(ctx, ordered, frame);
    let conflicts = mark_type1_conflicts(&bk);

    let layouts = [
        compute_biased_layout(ctx, &bk, &conflicts, true, true, frame),
        compute_biased_layout(ctx, &bk, &conflicts, true, false, frame),
        compute_biased_layout(ctx, &bk, &conflicts, false, true, frame),
        compute_biased_layout(ctx, &bk, &conflicts, false, false, frame),
    ];

    let mut centers = combine_median_balanced(ctx, &bk, &layouts, frame);
    let total_secondary =
        enforce_separation_and_normalize(ctx, layers, real_count, &mut centers, frame);
    (centers, total_secondary)
}

struct BkGraph<'a> {
    real_count: usize,
    total_count: usize,
    layers: &'a [Vec<usize>],
    layer_of: &'a [usize],
    pos_in_layer: Vec<usize>,
    /// Upper neighbors (from layer `l - 1`) sorted by ascending `pos_in_layer`.
    upper_nbrs: Csr<(u32, u32)>,
    /// Lower neighbors (from layer `l + 1`) sorted by ascending `pos_in_layer`.
    lower_nbrs: Csr<(u32, u32)>,
    /// Segment `is_inner_segment` flag by segment index.
    is_inner: Vec<bool>,
    segs: &'a [crate::pipeline::ir::SegmentEdge],
    seg_src_off: Vec<f32>,
    seg_tgt_off: Vec<f32>,
    seg_src_iv: Vec<(f32, f32)>,
    seg_tgt_iv: Vec<(f32, f32)>,
    seg_skip: Vec<bool>,
}

fn compute_port_secondary_offsets(
    ctx: &PipelineContext<'_>,
    ordered: &OrderedGraph,
    pos_in_layer: &[usize],
    frame: AxisFrame,
) -> Vec<f32> {
    let port_count = ctx.graph.ports.len();
    if port_count == 0 {
        return Vec::new();
    }
    let layered = &ordered.layered;
    let dir = ctx.options.direction;
    let horiz = dir.is_horizontal();
    let real_count = layered.real_node_count;

    let mut nbr_layer_acc = vec![(0.0_f32, 0.0_f32, 0_u32); port_count];
    for e in &ctx.graph.edges {
        let la = layered.layer_of_node[e.source_node as usize] as f32;
        let lb = layered.layer_of_node[e.target_node as usize] as f32;
        let pa = pos_in_layer[e.source_node as usize] as f32;
        let pb = pos_in_layer[e.target_node as usize] as f32;
        if let Some(pid) = e.source_port {
            let a = &mut nbr_layer_acc[pid as usize];
            a.0 += lb;
            a.1 += pb;
            a.2 += 1;
        }
        if let Some(pid) = e.target_port {
            let a = &mut nbr_layer_acc[pid as usize];
            a.0 += la;
            a.1 += pa;
            a.2 += 1;
        }
    }

    let mut side_buckets: Vec<Vec<usize>> = vec![Vec::new(); ctx.graph.nodes.len() * 5];
    let mut avg_pos = vec![0.0_f32; port_count];
    for (idx, port) in ctx.graph.ports.iter().enumerate() {
        let ni = port.node_index as usize;
        let constraint = ctx.graph.nodes[ni].port_constraint;
        let (lsum, psum, cnt) = nbr_layer_acc[idx];
        if cnt > 0 {
            avg_pos[idx] = psum / (cnt as f32);
        } else {
            avg_pos[idx] = port.order as f32;
        }
        let side = if port.side != PortSide::Auto && constraint != PortConstraint::Free {
            port.side
        } else if cnt > 0 {
            let owner_l = layered.layer_of_node[ni] as f32;
            let forward = (lsum / (cnt as f32)) >= owner_l;
            match (dir, forward) {
                (Direction::Right, true) | (Direction::Left, false) => PortSide::East,
                (Direction::Right, false) | (Direction::Left, true) => PortSide::West,
                (Direction::Down, true) | (Direction::Up, false) => PortSide::South,
                (Direction::Down, false) | (Direction::Up, true) => PortSide::North,
            }
        } else {
            crate::pipeline::routing::geometry::default_source_side(dir, false)
        };
        side_buckets[ni * 5 + (side as usize)].push(idx);
    }

    let mut offsets = vec![0.0_f32; port_count];
    for (key, bucket) in side_buckets.iter_mut().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let ni = key / 5;
        let side = PortSide::from_u8((key % 5) as u8).unwrap_or(PortSide::Auto);
        if crate::pipeline::routing::geometry::is_perpendicular_side(side, horiz) {
            for &pid in bucket.iter() {
                offsets[pid] = f32::NAN;
            }
            continue;
        }
        let constraint = ctx.graph.nodes[ni].port_constraint;
        let by_score = matches!(constraint, PortConstraint::Free | PortConstraint::FixedSide);
        sort_usize_by(bucket, &mut |a, b| {
            let ord = if by_score {
                crate::geom::math::cmp_f32(avg_pos[a], avg_pos[b])
            } else {
                core::cmp::Ordering::Equal
            };
            ord.then_with(|| ctx.graph.ports[a].order.cmp(&ctx.graph.ports[b].order))
                .then_with(|| ctx.graph.ports[a].id.cmp(&ctx.graph.ports[b].id))
        });

        let s_dim = vertex_secondary_dim(ctx, real_count, ni, frame);
        let count = bucket.len() as f32;
        for (slot, &pid) in bucket.iter().enumerate() {
            let port = &ctx.graph.ports[pid];
            offsets[pid] = if constraint == PortConstraint::FixedPosition {
                let coord = if horiz { port.offset_y } else { port.offset_x };
                coord - s_dim * 0.5
            } else if constraint == PortConstraint::FixedRatio {
                let raw_ratio = if matches!(side, PortSide::East | PortSide::West) {
                    if port.offset_y != 0.0 || port.offset_x == 0.0 || port.offset_x >= 1.0 {
                        port.offset_y
                    } else {
                        port.offset_x
                    }
                } else {
                    port.offset_x
                };
                (crate::geom::math::clamp_f32(raw_ratio, 0.0, 1.0) - 0.5) * s_dim
            } else {
                let t = ((slot as f32) + 1.0) / (count + 1.0);
                (t - 0.5) * s_dim
            };
        }
    }

    offsets
}

impl<'a> BkGraph<'a> {
    fn from_ordered(
        ctx: &PipelineContext<'_>,
        ordered: &'a OrderedGraph,
        frame: AxisFrame,
    ) -> Self {
        let layered = &ordered.layered;
        let real_count = layered.real_node_count;
        let total_count = layered.total_node_count;
        let mut pos_in_layer = vec![0_usize; total_count];
        for layer in &layered.layers {
            for (pos, &v) in layer.iter().enumerate() {
                pos_in_layer[v] = pos;
            }
        }

        let port_offsets = compute_port_secondary_offsets(ctx, ordered, &pos_in_layer, frame);

        let mut up_deg = vec![0_usize; total_count];
        let mut lo_deg = vec![0_usize; total_count];
        let seg_count = layered.segment_edges.len();
        let mut is_inner = Vec::with_capacity(seg_count);
        let mut seg_src_off = vec![0.0_f32; seg_count];
        let mut seg_tgt_off = vec![0.0_f32; seg_count];
        let mut seg_src_iv = vec![(0.0_f32, 0.0_f32); seg_count];
        let mut seg_tgt_iv = vec![(0.0_f32, 0.0_f32); seg_count];
        let mut seg_skip = vec![false; seg_count];
        let mut seg_src_portless = vec![false; seg_count];
        let mut seg_tgt_portless = vec![false; seg_count];

        for (seg_idx, seg) in layered.segment_edges.iter().enumerate() {
            is_inner.push(seg.is_inner_segment);
            lo_deg[seg.source] += 1;
            up_deg[seg.target] += 1;

            let orig = &ctx.graph.edges[seg.original_edge_index];
            let we = &layered.acyclic.edges[seg.original_edge_index];
            let outer_fb =
                we.reversed && (orig.source_port.is_some() || orig.target_port.is_some());
            if outer_fb {
                seg_skip[seg_idx] = true;
            }
            let (eff_src_port, eff_tgt_port) = if we.reversed {
                (orig.target_port, orig.source_port)
            } else {
                (orig.source_port, orig.target_port)
            };

            if seg.source < real_count {
                if let Some(pid) = eff_src_port {
                    let off = port_offsets[pid as usize];
                    if off.is_nan() {
                        seg_skip[seg_idx] = true;
                    } else {
                        seg_src_off[seg_idx] = off;
                        seg_src_iv[seg_idx] = (off, off);
                    }
                } else {
                    seg_src_portless[seg_idx] = true;
                }
            }
            if seg.target < real_count {
                if let Some(pid) = eff_tgt_port {
                    let off = port_offsets[pid as usize];
                    if off.is_nan() {
                        seg_skip[seg_idx] = true;
                    } else {
                        seg_tgt_off[seg_idx] = off;
                        seg_tgt_iv[seg_idx] = (off, off);
                    }
                } else {
                    seg_tgt_portless[seg_idx] = true;
                }
            }
        }

        let (mut upper_nbrs, mut up_cur) = Csr::allocate(&up_deg, (0_u32, 0_u32));
        let (mut lower_nbrs, mut lo_cur) = Csr::allocate(&lo_deg, (0_u32, 0_u32));

        for (seg_idx, seg) in layered.segment_edges.iter().enumerate() {
            lower_nbrs.push_at(&mut lo_cur, seg.source, (seg.target as u32, seg_idx as u32));
            upper_nbrs.push_at(&mut up_cur, seg.target, (seg.source as u32, seg_idx as u32));
        }

        for v in 0..total_count {
            let l_v = layered.layer_of_node[v];
            for (slice, nbr_layer) in [
                (upper_nbrs.row_mut(v), l_v.saturating_sub(1)),
                (
                    lower_nbrs.row_mut(v),
                    (l_v + 1).min(layered.layers.len().saturating_sub(1)),
                ),
            ] {
                if slice.len() > 1 {
                    for item in slice.iter_mut() {
                        item.0 = pos_in_layer[item.0 as usize] as u32;
                    }
                    sort_ord(slice);
                    let layer_vec = &layered.layers[nbr_layer];
                    for item in slice.iter_mut() {
                        item.0 = layer_vec[item.0 as usize] as u32;
                    }
                }
            }
        }

        let desired_px = (ctx.options.edge_spacing * 0.5).max(6.0);
        for v in 0..real_count {
            let span_s = vertex_secondary_dim(ctx, real_count, v, frame);
            for (row, is_portless_arr, iv_arr) in [
                (lower_nbrs.row(v), &seg_src_portless, &mut seg_src_iv),
                (upper_nbrs.row(v), &seg_tgt_portless, &mut seg_tgt_iv),
            ] {
                let mut cnt = 0_usize;
                for &(_, seg_u32) in row {
                    let seg_idx = seg_u32 as usize;
                    if !seg_skip[seg_idx] && is_portless_arr[seg_idx] {
                        cnt += 1;
                    }
                }
                if cnt == 0 {
                    continue;
                }
                let gap_s = (0.84 * span_s / (cnt as f32)).min(desired_px);
                let mut slot_idx = 0_usize;
                for &(_, seg_u32) in row {
                    let seg_idx = seg_u32 as usize;
                    if !seg_skip[seg_idx] && is_portless_arr[seg_idx] {
                        let lo = -0.42 * span_s + (slot_idx as f32) * gap_s;
                        let hi = 0.42 * span_s - ((cnt - 1 - slot_idx) as f32) * gap_s;
                        iv_arr[seg_idx] = if lo <= hi {
                            (lo, hi)
                        } else {
                            let mid = 0.5 * (lo + hi);
                            (mid, mid)
                        };
                        slot_idx += 1;
                    }
                }
            }
        }

        Self {
            real_count,
            total_count,
            layers: &layered.layers,
            layer_of: &layered.layer_of_node,
            pos_in_layer,
            upper_nbrs,
            lower_nbrs,
            is_inner,
            segs: &layered.segment_edges,
            seg_src_off,
            seg_tgt_off,
            seg_src_iv,
            seg_tgt_iv,
            seg_skip,
        }
    }
}

/// Brandes–Köpf Algorithm 1: mark non-inner segments crossing inner segments (`Type-1 conflicts`).
fn mark_type1_conflicts(bk: &BkGraph<'_>) -> Vec<bool> {
    let mut marked = vec![false; bk.is_inner.len()];
    if bk.layers.len() < 4 {
        return marked;
    }

    for i in 1..(bk.layers.len() - 2) {
        let upper = &bk.layers[i];
        let lower = &bk.layers[i + 1];
        if upper.is_empty() || lower.is_empty() {
            continue;
        }

        let mut k0 = 0_usize;
        let mut l = 0_usize;

        for (l1, &v) in lower.iter().enumerate() {
            let mut inner_upper = None;
            for &(u, seg_idx) in bk.upper_nbrs.row(v) {
                if bk.is_inner[seg_idx as usize] {
                    inner_upper = Some(bk.pos_in_layer[u as usize]);
                    break;
                }
            }

            if l1 + 1 == lower.len() || inner_upper.is_some() {
                let k1 = inner_upper.unwrap_or(upper.len().saturating_sub(1));
                while l <= l1 {
                    let vl = lower[l];
                    for &(u, seg_idx) in bk.upper_nbrs.row(vl) {
                        if !bk.is_inner[seg_idx as usize] {
                            let ku = bk.pos_in_layer[u as usize];
                            if ku < k0 || ku > k1 {
                                marked[seg_idx as usize] = true;
                            }
                        }
                    }
                    l += 1;
                }
                k0 = k1;
            }
        }
    }

    marked
}

/// Execute one of the 4 Brandes–Köpf directional alignment + compaction passes.
fn compute_biased_layout(
    ctx: &PipelineContext<'_>,
    bk: &BkGraph<'_>,
    conflicts: &[bool],
    top_to_bottom: bool,
    left_to_right: bool,
    frame: AxisFrame,
) -> Vec<f32> {
    let (root, align, inner_shift) =
        vertical_alignment(bk, conflicts, top_to_bottom, left_to_right);
    horizontal_compaction(ctx, bk, &root, &align, &inner_shift, left_to_right, frame)
}

/// Brandes–Köpf Algorithm 2: align vertices to median upper/lower neighbors without crossings.
fn vertical_alignment(
    bk: &BkGraph<'_>,
    conflicts: &[bool],
    top_to_bottom: bool,
    left_to_right: bool,
) -> (Vec<usize>, Vec<usize>, Vec<f32>) {
    let total = bk.total_count;
    let mut root: Vec<usize> = crate::index::sort::iota(total);
    let mut align: Vec<usize> = crate::index::sort::iota(total);
    let mut inner_shift = vec![0.0_f32; total];

    let layer_count = bk.layers.len();
    if layer_count <= 1 {
        return (root, align, inner_shift);
    }

    for step in 0..(layer_count - 1) {
        let layer_idx = if top_to_bottom {
            step + 1
        } else {
            layer_count - 2 - step
        };
        let layer = &bk.layers[layer_idx];
        let mut last_aligned_pos: Option<usize> = None;
        let len = layer.len();

        for i in 0..len {
            let slot = if left_to_right { i } else { len - 1 - i };
            let vertex = layer[slot];
            let nbrs = if top_to_bottom {
                bk.upper_nbrs.row(vertex)
            } else {
                bk.lower_nbrs.row(vertex)
            };
            let deg = nbrs.len();
            if deg == 0 {
                continue;
            }

            let m1 = (deg - 1) / 2;
            let m2 = deg / 2;
            let medians = if left_to_right { [m1, m2] } else { [m2, m1] };

            for med in medians {
                if align[vertex] != vertex {
                    break;
                }
                let (nbr_u32, seg_u32) = nbrs[med];
                let nbr = nbr_u32 as usize;
                let seg_idx = seg_u32 as usize;
                if conflicts[seg_idx] || bk.seg_skip[seg_idx] {
                    continue;
                }
                let pos_nbr = bk.pos_in_layer[nbr];
                let monotonic = match last_aligned_pos {
                    None => true,
                    Some(prev_pos) => {
                        if left_to_right {
                            prev_pos < pos_nbr
                        } else {
                            prev_pos > pos_nbr
                        }
                    }
                };
                if monotonic {
                    align[nbr] = vertex;
                    root[vertex] = root[nbr];
                    align[vertex] = root[vertex];
                    let delta_shift = if top_to_bottom {
                        bk.seg_src_off[seg_idx] - bk.seg_tgt_off[seg_idx]
                    } else {
                        bk.seg_tgt_off[seg_idx] - bk.seg_src_off[seg_idx]
                    };
                    inner_shift[vertex] = inner_shift[nbr] + delta_shift;
                    last_aligned_pos = Some(pos_nbr);
                }
            }
        }
    }

    (root, align, inner_shift)
}

/// Brandes–Köpf Algorithm 3 (stack-safe iterative variant): pack aligned blocks tightly
/// with exact variable-size separation.
fn horizontal_compaction(
    ctx: &PipelineContext<'_>,
    bk: &BkGraph<'_>,
    root: &[usize],
    align: &[usize],
    inner_shift: &[f32],
    left_to_right: bool,
    frame: AxisFrame,
) -> Vec<f32> {
    let n = bk.total_count;
    let mut sink: Vec<usize> = crate::index::sort::iota(n);
    let mut shift = vec![f32::INFINITY; n];
    let mut x = vec![f32::NAN; n];

    // Collect block root processing order via iterative post-order DFS over block predecessors.
    // Pack `(root << 1) | expanded_bit` into `Vec<usize>` to avoid `Vec<(usize, bool)>` WASM bloat.
    let mut state = vec![0_u8; n]; // 0 = unvisited, 1 = on stack, 2 = placed
    let mut stack: Vec<usize> = Vec::new();

    for v in 0..n {
        if root[v] != v || state[v] == 2 {
            continue;
        }
        stack.push(v << 1);

        while let Some(packed) = stack.pop() {
            let cur_root = packed >> 1;
            let expanded = (packed & 1) != 0;
            if expanded {
                if state[cur_root] == 2 {
                    continue;
                }
                place_single_block(
                    ctx,
                    bk,
                    cur_root,
                    root,
                    align,
                    inner_shift,
                    left_to_right,
                    frame,
                    &mut sink,
                    &mut shift,
                    &mut x,
                );
                state[cur_root] = 2;
                continue;
            }

            if state[cur_root] != 0 {
                continue;
            }
            state[cur_root] = 1;
            stack.push((cur_root << 1) | 1);

            // Push unplaced predecessor blocks along this aligned chain.
            let mut w = cur_root;
            loop {
                if let Some(pred) = layer_neighbor(bk, w, left_to_right) {
                    let u = root[pred];
                    if state[u] == 0 {
                        stack.push(u << 1);
                    }
                }
                w = align[w];
                if w == cur_root {
                    break;
                }
            }
        }
    }

    // Apply class shifts (computed in positive compaction space) before mirroring for right-to-left.
    let sign = if left_to_right { 1.0_f32 } else { -1.0_f32 };
    let mut coords = vec![0.0_f32; n];
    for v in 0..n {
        let r = root[v];
        let mut coord = if x[r].is_nan() { 0.0 } else { x[r] };
        let s = sink[r];
        if shift[s].is_finite() {
            coord += shift[s];
        }
        coords[v] = sign * coord + inner_shift[v];
    }

    coords
}

#[allow(clippy::too_many_arguments)]
fn place_single_block(
    ctx: &PipelineContext<'_>,
    bk: &BkGraph<'_>,
    v: usize,
    root: &[usize],
    align: &[usize],
    inner_shift: &[f32],
    left_to_right: bool,
    frame: AxisFrame,
    sink: &mut [usize],
    shift: &mut [f32],
    x: &mut [f32],
) {
    let sign = if left_to_right { 1.0_f32 } else { -1.0_f32 };
    x[v] = 0.0;
    let mut w = v;
    loop {
        if let Some(pred) = layer_neighbor(bk, w, left_to_right) {
            let u = root[pred];
            if !x[u].is_nan() {
                let (first, second) = if left_to_right { (pred, w) } else { (w, pred) };
                let delta = center_distance(ctx, bk.real_count, first, second, frame);
                let eff_delta = delta + sign * (inner_shift[pred] - inner_shift[w]);
                if sink[v] == v {
                    sink[v] = sink[u];
                }
                if sink[v] == sink[u] {
                    let candidate = x[u] + eff_delta;
                    if candidate > x[v] {
                        x[v] = candidate;
                    }
                } else {
                    let candidate = x[v] - x[u] - eff_delta;
                    if candidate < shift[sink[u]] {
                        shift[sink[u]] = candidate;
                    }
                }
            }
        }
        w = align[w];
        if w == v {
            break;
        }
    }
}

/// Return the immediate predecessor (when `left_to_right`) or successor (when `!left_to_right`)
/// of vertex `w` within its layer.
fn layer_neighbor(bk: &BkGraph<'_>, w: usize, left_to_right: bool) -> Option<usize> {
    let layer = &bk.layers[bk.layer_of[w]];
    let pos = bk.pos_in_layer[w];
    if left_to_right {
        (pos > 0).then(|| layer[pos - 1])
    } else {
        (pos + 1 < layer.len()).then(|| layer[pos + 1])
    }
}

/// Align all 4 biased layouts to the narrowest layout and take the average of the two medians.
fn combine_median_balanced(
    ctx: &PipelineContext<'_>,
    bk: &BkGraph<'_>,
    layouts: &[Vec<f32>; 4],
    frame: AxisFrame,
) -> Vec<f32> {
    let n = bk.total_count;
    let mut mins = [0.0_f32; 4];
    let mut maxs = [0.0_f32; 4];
    let mut min_width = f32::INFINITY;
    let mut min_idx = 0_usize;

    for (i, layout) in layouts.iter().enumerate() {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for (v, &c) in layout.iter().enumerate() {
            let half = 0.5 * vertex_secondary_dim(ctx, bk.real_count, v, frame);
            if c - half < lo {
                lo = c - half;
            }
            if c + half > hi {
                hi = c + half;
            }
        }
        mins[i] = lo;
        maxs[i] = hi;
        let w = hi - lo;
        if w < min_width {
            min_width = w;
            min_idx = i;
        }
    }

    let mut shifts = [0.0_f32; 4];
    for i in 0..4 {
        // Indices 0 and 2 are left-aligned; indices 1 and 3 are right-aligned.
        shifts[i] = if i % 2 == 0 {
            mins[min_idx] - mins[i]
        } else {
            maxs[min_idx] - maxs[i]
        };
    }

    let mut combined = vec![0.0_f32; n];
    for v in 0..n {
        let mut vals = [
            layouts[0][v] + shifts[0],
            layouts[1][v] + shifts[1],
            layouts[2][v] + shifts[2],
            layouts[3][v] + shifts[3],
        ];
        // Tiny 4-element sorting network (zero allocations, minimal WASM codegen).
        if vals[0] > vals[1] {
            vals.swap(0, 1);
        }
        if vals[2] > vals[3] {
            vals.swap(2, 3);
        }
        if vals[0] > vals[2] {
            vals.swap(0, 2);
        }
        if vals[1] > vals[3] {
            vals.swap(1, 3);
        }
        if vals[1] > vals[2] {
            vals.swap(1, 2);
        }
        combined[v] = 0.5 * (vals[1] + vals[2]);
    }

    // Averaging the four aligned layouts breaks the straight blocks each one built, so keep a
    // single aligned layout whenever it yields strictly more straight (face-overlapping) segments.
    let straight = |c: &dyn Fn(usize) -> f32| -> usize {
        bk.segs
            .iter()
            .enumerate()
            .filter(|&(i, s)| {
                if bk.seg_skip[i] {
                    return false;
                }
                let cs = c(s.source);
                let ct = c(s.target);
                let (sl, sh) = bk.seg_src_iv[i];
                let (tl, th) = bk.seg_tgt_iv[i];
                cs + sl <= ct + th + 0.25 && ct + tl <= cs + sh + 0.25
            })
            .count()
    };
    let mut best_score = straight(&|v| combined[v]);
    let mut best = usize::MAX;
    let mut best_span = f32::INFINITY;
    for i in 0..4 {
        let sc = straight(&|v| layouts[i][v] + shifts[i]);
        let span = maxs[i] - mins[i];
        if sc > best_score || (best != usize::MAX && sc == best_score && span < best_span - 0.5) {
            best_score = sc;
            best = i;
            best_span = span;
        }
    }
    if best != usize::MAX {
        for v in 0..n {
            combined[v] = layouts[best][v] + shifts[best];
        }
    }

    combined
}

/// Align raw coordinates to the median prior offset and gently blend matched real
/// nodes toward prior Mental-Map secondary centers (idempotent on repeated runs).
pub(super) fn apply_mental_map_damping(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    centers: &mut [f32],
    frame: AxisFrame,
) -> bool {
    let w = ctx.options.stability_weight;
    if w <= 0.0 || ctx.mental_map.is_empty() {
        return false;
    }

    let mut deltas: Vec<f32> = Vec::new();
    for (v, &center) in centers.iter().enumerate().take(real_count) {
        if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[v].id) {
            let s_dim = vertex_secondary_dim(ctx, real_count, v, frame);
            let prev_center = frame.secondary_of(prev.x, prev.y) + s_dim * 0.5;
            deltas.push(prev_center - center);
        }
    }
    if deltas.is_empty() {
        return false;
    }

    crate::index::sort::sort_f32(&mut deltas);
    let median_delta = deltas[deltas.len() / 2];

    let mut max_err = 0.0_f32;
    for (v, &center) in centers.iter().enumerate().take(real_count) {
        if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[v].id) {
            let s_dim = vertex_secondary_dim(ctx, real_count, v, frame);
            let prev_center = frame.secondary_of(prev.x, prev.y) + s_dim * 0.5;
            max_err = max_err.max(crate::geom::math::abs_f32(
                (center + median_delta) - prev_center,
            ));
        }
    }
    if max_err <= 1e-2 {
        return false;
    }

    for c in centers.iter_mut() {
        *c += median_delta;
    }

    for (v, center) in centers.iter_mut().enumerate().take(real_count) {
        if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[v].id) {
            let s_dim = vertex_secondary_dim(ctx, real_count, v, frame);
            let prev_center = frame.secondary_of(prev.x, prev.y) + s_dim * 0.5;
            *center = *center * (1.0 - w) + prev_center * w;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use crate::index::MentalMapIndex;
    use crate::model::{Edge, Graph, LayoutOptions, Node};
    use crate::pipeline::crossing::BarycenterCrossingMinimizer;
    use crate::pipeline::cycle_break::GreedyFasCycleBreaker;
    use crate::pipeline::layering::LongestPathLayerer;
    use crate::pipeline::traits::{CrossingMinimizer, CycleBreaker, LayerAssigner};

    use super::*;

    #[test]
    fn straightens_linear_chain_and_balances_diamond() {
        let graph = Graph {
            nodes: vec![
                Node::new(0, 120.0, 48.0),
                Node::new(1, 120.0, 48.0),
                Node::new(2, 120.0, 48.0),
                Node::new(3, 120.0, 48.0),
            ],
            edges: vec![
                Edge::new(0, 0, 1),
                Edge::new(1, 0, 2),
                Edge::new(2, 1, 3),
                Edge::new(3, 2, 3),
            ],
            ..Graph::default()
        };
        let opts = LayoutOptions::default();
        let mm = MentalMapIndex::from_graph(&graph);
        let ctx = PipelineContext {
            graph: &graph,
            options: &opts,
            mental_map: &mm,
        };
        let acyclic = GreedyFasCycleBreaker.break_cycles(&ctx);
        let layered = LongestPathLayerer.assign_layers(&ctx, acyclic);
        let ordered = BarycenterCrossingMinimizer.minimize_crossings(&ctx, layered);
        let placed = BrandesKopfPlacer.assign_coordinates(&ctx, ordered);

        // Diamond root (0) and sink (3) should align symmetrically on the same horizontal centerline.
        assert!((placed.nodes[0].y - placed.nodes[3].y).abs() < 1e-2);
        // Middle nodes (1, 2) must be separated by at least node_spacing.
        let top = placed.nodes[1].y.min(placed.nodes[2].y);
        let bot = placed.nodes[1].y.max(placed.nodes[2].y);
        assert!(bot >= top + 48.0 + opts.node_spacing - 1e-2);
    }
}
