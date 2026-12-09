//! Stage 3: Clean-room port-aware crossing minimization with Mental-Map stability.
//!
//! Combines:
//! - Alternating forward/backward barycenter sweeps (Sugiyama et al. 1981) over proper
//!   dummy-split `SegmentEdge`s
//! - `O(|E| log |V|)` bilayer cross counting using a Binary Indexed Tree
//!   (Barth, Jünger, & Mutzel 2004)
//! - Bounded adjacent-swap transpose refinement
//! - Prior-order Mental-Map stability blending (Misue et al. 1995)

use alloc::vec;
use alloc::vec::Vec;

use crate::index::sort::{sort_ord, sort_usize_by};
use crate::index::Csr;
use crate::model::{PortConstraint, PortSide};

use super::ir::{LayeredGraph, OrderedGraph, PipelineContext, SegmentEdge, WorkingEdge};
use super::placement::groups::{ancestor_at_depth, group_depth};
use super::traits::CrossingMinimizer;

const PORT_ORDER_BIAS_SCALE: f32 = 0.01;

/// Default Stage 3 strategy: alternating barycenter sweeps + adjacent transpose +
/// Fenwick-tree bilayer cross counting with port bias and Mental-Map stability.
#[derive(Debug, Clone, Copy, Default)]
pub struct BarycenterCrossingMinimizer;

impl CrossingMinimizer for BarycenterCrossingMinimizer {
    fn minimize_crossings(
        &self,
        ctx: &PipelineContext<'_>,
        mut layered: LayeredGraph,
    ) -> OrderedGraph {
        let layer_count = layered.layer_count();
        if layer_count <= 1 {
            return OrderedGraph {
                layered,
                crossings: 0,
            };
        }

        let real_count = layered.real_node_count;
        let total_count = layered.total_node_count;

        let has_groups = ctx.graph.nodes.iter().any(|n| n.group_id.is_some());
        seed_initial_layer_order(ctx, real_count, &mut layered.layers);
        if has_groups {
            for layer in &mut layered.layers {
                cohese_single_layer(ctx, real_count, layer);
            }
        }

        let (incoming, outgoing) = build_weighted_neighbors(
            ctx,
            real_count,
            total_count,
            &layered.acyclic.edges,
            &layered.segment_edges,
        );
        let mut pos_in_layer = vec![0_usize; total_count];
        refresh_all_positions(&layered.layers, &mut pos_in_layer);

        let mut best_layers = layered.layers.clone();
        let mut best_score = count_all_crossings(
            &layered.segment_edges,
            &layered.layer_of_node,
            &layered.layers,
            &pos_in_layer,
        ) + count_port_order_crossings(
            ctx,
            real_count,
            &layered.acyclic.edges,
            &layered.segment_edges,
            &pos_in_layer,
        );

        let sweeps = ctx.options.crossing_sweeps.max(1);
        run_crossing_schedule(
            ctx,
            real_count,
            has_groups,
            &mut layered,
            &incoming,
            &outgoing,
            &mut pos_in_layer,
            &mut best_layers,
            &mut best_score,
            sweeps,
            false,
            false,
        );

        // Multi-start UX refinement: when crossings remain and Mental-Map / model-order
        // constraints allow, try median-heuristic sweeps (Gansner et al. 1993) and a
        // reverse-seeded start to escape greedy barycenter local minima.
        if best_score > 0
            && !ctx.options.preserve_model_order
            && ctx.options.stability_weight < 0.9
            && total_count <= 450
        {
            layered.layers.clone_from(&best_layers);
            refresh_all_positions(&layered.layers, &mut pos_in_layer);
            run_crossing_schedule(
                ctx,
                real_count,
                has_groups,
                &mut layered,
                &incoming,
                &outgoing,
                &mut pos_in_layer,
                &mut best_layers,
                &mut best_score,
                sweeps,
                true,
                true,
            );

            if best_score > 0 && total_count <= 260 && ctx.mental_map.is_empty() {
                seed_initial_layer_order(ctx, real_count, &mut layered.layers);
                for layer in &mut layered.layers {
                    layer.reverse();
                    if has_groups {
                        cohese_single_layer(ctx, real_count, layer);
                    }
                }
                refresh_all_positions(&layered.layers, &mut pos_in_layer);
                run_crossing_schedule(
                    ctx,
                    real_count,
                    has_groups,
                    &mut layered,
                    &incoming,
                    &outgoing,
                    &mut pos_in_layer,
                    &mut best_layers,
                    &mut best_score,
                    sweeps,
                    true,
                    false,
                );
            }
        }

        // Final global intra-layer Sifting refinement (Matuszewski et al. 1999):
        // relocates each vertex to its exact global-minimum slot within its legal
        // intra-layer block (escaping non-adjacent swap traps that transpose misses).
        if best_score > 0
            && !ctx.options.preserve_model_order
            && ctx.options.stability_weight < 0.9
            && total_count <= 450
        {
            layered.layers.clone_from(&best_layers);
            refresh_all_positions(&layered.layers, &mut pos_in_layer);
            sifting_pass(
                ctx,
                real_count,
                has_groups,
                &mut layered.layers,
                &incoming,
                &outgoing,
                &mut pos_in_layer,
            );
            let sifted = count_all_crossings(
                &layered.segment_edges,
                &layered.layer_of_node,
                &layered.layers,
                &pos_in_layer,
            ) + count_port_order_crossings(
                ctx,
                real_count,
                &layered.acyclic.edges,
                &layered.segment_edges,
                &pos_in_layer,
            );
            if sifted < best_score {
                best_layers.clone_from(&layered.layers);
            }
        }

        layered.layers = best_layers;
        refresh_all_positions(&layered.layers, &mut pos_in_layer);
        let final_crossings = count_all_crossings(
            &layered.segment_edges,
            &layered.layer_of_node,
            &layered.layers,
            &pos_in_layer,
        );
        OrderedGraph {
            layered,
            crossings: final_crossings,
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn run_crossing_schedule(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    has_groups: bool,
    layered: &mut LayeredGraph,
    incoming: &WeightedAdj,
    outgoing: &WeightedAdj,
    pos_in_layer: &mut [usize],
    best_layers: &mut [Vec<usize>],
    best_crossings: &mut u32,
    sweeps: u32,
    use_median: bool,
    start_backward: bool,
) {
    let layer_count = layered.layer_count();
    for sweep in 0..sweeps {
        let forward = (sweep % 2 == 0) ^ start_backward;
        let nbrs = if forward { incoming } else { outgoing };
        for step in 1..layer_count {
            let l = if forward {
                step
            } else {
                layer_count - 1 - step
            };
            let layer = &mut layered.layers[l];
            sort_layer_by_heuristic(ctx, real_count, layer, nbrs, pos_in_layer, use_median);
            if has_groups {
                cohese_single_layer(ctx, real_count, layer);
            }
            refresh_single_layer(layer, pos_in_layer);
        }

        if ctx.options.stability_weight < 0.9 {
            transpose_pass(
                ctx,
                real_count,
                has_groups,
                &mut layered.layers,
                incoming,
                outgoing,
                pos_in_layer,
            );
        }

        let cur_score = count_all_crossings(
            &layered.segment_edges,
            &layered.layer_of_node,
            &layered.layers,
            pos_in_layer,
        ) + count_port_order_crossings(
            ctx,
            real_count,
            &layered.acyclic.edges,
            &layered.segment_edges,
            pos_in_layer,
        );
        if cur_score < *best_crossings {
            *best_crossings = cur_score;
            for (dst, src) in best_layers.iter_mut().zip(layered.layers.iter()) {
                dst.clone_from(src);
            }
            if *best_crossings == 0 {
                break;
            }
        }
    }
}

/// Keep nodes sharing the same group (or nested ancestor group) contiguous within
/// a single layer while preserving barycenter-sorted group and intra-group order.
/// Layers whose real nodes all belong to a single group are left untouched so long-edge
/// dummy waypoints can route cleanly between intra-group nodes without forced detours.
#[inline(never)]
fn group_at_depth(ctx: &PipelineContext<'_>, real_count: usize, v: usize, depth: usize) -> u32 {
    if v >= real_count {
        return u32::MAX;
    }
    ctx.graph.nodes[v]
        .group_id
        .and_then(|gid| ancestor_at_depth(&ctx.graph.groups, gid, depth))
        .unwrap_or(u32::MAX)
}

#[inline(never)]
fn cohese_single_layer(ctx: &PipelineContext<'_>, real_count: usize, layer: &mut [usize]) {
    let n = layer.len();
    if n <= 2 {
        return;
    }
    let mut max_d = 1_usize;
    for g in &ctx.graph.groups {
        max_d = max_d.max(group_depth(&ctx.graph.groups, g.id));
    }
    let mut keys = vec![u32::MAX; n];
    let mut pos_avg = vec![0.0_f32; n];
    for depth in 0..max_d {
        let mut first = u32::MAX - 1;
        let mut multi = false;
        for (i, &v) in layer.iter().enumerate() {
            let k = group_at_depth(ctx, real_count, v, depth);
            keys[i] = k;
            if v < real_count {
                if first == u32::MAX - 1 {
                    first = k;
                } else if first != k {
                    multi = true;
                }
            }
        }
        if !multi {
            continue;
        }
        for i in 0..n {
            if keys[i] == u32::MAX {
                pos_avg[i] = i as f32;
            } else {
                let (mut sum, mut cnt) = (0.0_f32, 0.0_f32);
                for (j, &kj) in keys.iter().enumerate() {
                    if kj == keys[i] {
                        sum += j as f32;
                        cnt += 1.0;
                    }
                }
                pos_avg[i] = sum / cnt;
            }
        }
        let mut ord: Vec<usize> = crate::index::sort::iota(n);
        sort_usize_by(&mut ord, &mut |a, b| {
            if depth > 0
                && group_at_depth(ctx, real_count, layer[a], depth - 1)
                    != group_at_depth(ctx, real_count, layer[b], depth - 1)
            {
                return a.cmp(&b);
            }
            crate::geom::math::cmp_f32(pos_avg[a], pos_avg[b])
                .then_with(|| keys[a].cmp(&keys[b]))
                .then_with(|| a.cmp(&b))
        });
        let snap = layer.to_vec();
        for i in 0..n {
            layer[i] = snap[ord[i]];
        }
    }
}

fn vertex_sort_key(ctx: &PipelineContext<'_>, real_count: usize, v: usize) -> u32 {
    if v < real_count {
        ctx.graph.nodes[v].id
    } else {
        u32::MAX - ((v - real_count) as u32)
    }
}

fn seed_initial_layer_order(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    layers: &mut [Vec<usize>],
) {
    let preserve_model = ctx.options.preserve_model_order;
    let mm_ord = |v: usize| -> u32 {
        if v < real_count {
            ctx.mental_map
                .get(ctx.graph.nodes[v].id)
                .map_or(u32::MAX, |p| p.order)
        } else {
            u32::MAX
        }
    };
    for layer in layers.iter_mut() {
        sort_usize_by(layer, &mut |a, b| {
            if preserve_model && a < real_count && b < real_count {
                return a.cmp(&b);
            }
            mm_ord(a).cmp(&mm_ord(b)).then_with(|| {
                vertex_sort_key(ctx, real_count, a).cmp(&vertex_sort_key(ctx, real_count, b))
            })
        });
    }
}

type WeightedAdj = Csr<(u32, u32)>;

fn port_order_bias(ctx: &PipelineContext<'_>, real_count: usize, v: usize, p: Option<u32>) -> f32 {
    if v >= real_count {
        return 0.0;
    }
    let Some(pid) = p else {
        return 0.0;
    };
    let port = &ctx.graph.ports[pid as usize];
    if super::routing::geometry::is_perpendicular_side(
        port.side,
        ctx.options.direction.is_horizontal(),
    ) {
        return 0.0;
    }
    match ctx.graph.nodes[v].port_constraint {
        PortConstraint::FixedOrder => (port.order as f32) * PORT_ORDER_BIAS_SCALE,
        PortConstraint::FixedPosition => {
            (if ctx.options.direction.is_horizontal() {
                port.offset_y
            } else {
                port.offset_x
            }) * 1e-4
        }
        PortConstraint::FixedRatio => {
            let r = if matches!(port.side, PortSide::East | PortSide::West) {
                if port.offset_y != 0.0 || port.offset_x == 0.0 || port.offset_x >= 1.0 {
                    port.offset_y
                } else {
                    port.offset_x
                }
            } else {
                port.offset_x
            };
            r * 1e-3
        }
        PortConstraint::Free | PortConstraint::FixedSide => 0.0,
    }
}

fn build_weighted_neighbors(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    total_count: usize,
    working_edges: &[WorkingEdge],
    segments: &[SegmentEdge],
) -> (WeightedAdj, WeightedAdj) {
    let mut in_deg = vec![0_usize; total_count];
    let mut out_deg = vec![0_usize; total_count];
    for seg in segments {
        out_deg[seg.source] += 1;
        in_deg[seg.target] += 1;
    }

    let (mut incoming, mut in_cur) = Csr::allocate(&in_deg, (0_u32, 0_u32));
    let (mut outgoing, mut out_cur) = Csr::allocate(&out_deg, (0_u32, 0_u32));

    for seg in segments {
        let orig = &ctx.graph.edges[seg.original_edge_index];
        let reversed = working_edges[seg.original_edge_index].reversed;
        let (eff_src_port, eff_tgt_port) = if reversed {
            (orig.target_port, orig.source_port)
        } else {
            (orig.source_port, orig.target_port)
        };

        outgoing.push_at(
            &mut out_cur,
            seg.source,
            (
                seg.target as u32,
                port_order_bias(ctx, real_count, seg.target, eff_tgt_port).to_bits(),
            ),
        );
        incoming.push_at(
            &mut in_cur,
            seg.target,
            (
                seg.source as u32,
                port_order_bias(ctx, real_count, seg.source, eff_src_port).to_bits(),
            ),
        );
    }

    (incoming, outgoing)
}

fn refresh_all_positions(layers: &[Vec<usize>], pos_in_layer: &mut [usize]) {
    for layer in layers {
        refresh_single_layer(layer, pos_in_layer);
    }
}

fn refresh_single_layer(layer: &[usize], pos_in_layer: &mut [usize]) {
    for (idx, &node_idx) in layer.iter().enumerate() {
        pos_in_layer[node_idx] = idx;
    }
}

fn sort_layer_by_heuristic(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    layer: &mut [usize],
    neighbors: &WeightedAdj,
    pos_in_layer: &[usize],
    use_median: bool,
) {
    let stability_weight = ctx.options.stability_weight;
    let len = layer.len();
    let mut scores: Vec<f32> = Vec::with_capacity(len);
    let mut scratch: Vec<f32> = Vec::new();

    for (current_idx, &u) in layer.iter().enumerate() {
        let nbrs = neighbors.row(u);
        let bary = if nbrs.is_empty() {
            current_idx as f32
        } else if use_median {
            scratch.clear();
            for &(v, bias_bits) in nbrs {
                scratch.push((pos_in_layer[v as usize] as f32) + f32::from_bits(bias_bits));
            }
            crate::index::sort::sort_f32(&mut scratch);
            let m = scratch.len();
            if m % 2 == 1 {
                scratch[m / 2]
            } else if m == 2 {
                (scratch[0] + scratch[1]) * 0.5
            } else {
                // Weighted median (Gansner et al. 1993) favors the tighter side.
                let left = scratch[m / 2 - 1] - scratch[0];
                let right = scratch[m - 1] - scratch[m / 2];
                let denom = left + right;
                if denom > 1e-4 {
                    (scratch[m / 2 - 1] * right + scratch[m / 2] * left) / denom
                } else {
                    (scratch[m / 2 - 1] + scratch[m / 2]) * 0.5
                }
            }
        } else {
            let mut sum = 0.0_f32;
            for &(v, bias_bits) in nbrs {
                sum += (pos_in_layer[v as usize] as f32) + f32::from_bits(bias_bits);
            }
            sum / (nbrs.len() as f32)
        };

        let final_score = if u < real_count && stability_weight > 0.0 {
            if let Some(prev) = ctx.mental_map.get(ctx.graph.nodes[u].id) {
                let anchor = prev.order as f32;
                bary * (1.0 - stability_weight) + anchor * stability_weight
            } else {
                bary
            }
        } else {
            bary
        };

        scores.push(final_score);
    }

    let preserve_model = ctx.options.preserve_model_order;
    let mut order: Vec<usize> = crate::index::sort::iota(len);
    sort_usize_by(&mut order, &mut |ia, ib| {
        let va = layer[ia];
        let vb = layer[ib];
        if preserve_model && va < real_count && vb < real_count {
            return va.cmp(&vb);
        }
        crate::geom::math::cmp_f32(scores[ia], scores[ib]).then_with(|| {
            vertex_sort_key(ctx, real_count, va).cmp(&vertex_sort_key(ctx, real_count, vb))
        })
    });

    let snap = layer.to_vec();
    for i in 0..len {
        layer[i] = snap[order[i]];
    }
}

/// 1-Layer Sifting pass (Matuszewski, Schönfeld, & Molitor 1999):
/// For each vertex `v` in a layer, sweeps `v` across all legal positions in its
/// contiguous same-group block and relocates it to the exact global crossing minimum.
#[inline(never)]
fn sifting_pass(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    has_groups: bool,
    layers: &mut [Vec<usize>],
    incoming: &WeightedAdj,
    outgoing: &WeightedAdj,
    pos_in_layer: &mut [usize],
) {
    let preserve_existing = !ctx.mental_map.is_empty() && ctx.options.stability_weight >= 0.5;
    let mut order_by_deg: Vec<usize> = Vec::new();
    for _round in 0..2 {
        let mut any_improved = false;
        for layer in layers.iter_mut() {
            let n = layer.len();
            if !(3..=64).contains(&n) {
                continue;
            }
            order_by_deg.clear();
            order_by_deg.extend_from_slice(layer);
            sort_usize_by(&mut order_by_deg, &mut |a, b| {
                let da = incoming.row(a).len() + outgoing.row(a).len();
                let db = incoming.row(b).len() + outgoing.row(b).len();
                db.cmp(&da).then_with(|| a.cmp(&b))
            });

            for &v in &order_by_deg {
                if preserve_existing
                    && v < real_count
                    && ctx.mental_map.get(ctx.graph.nodes[v].id).is_some()
                {
                    continue;
                }
                let Some(cur_pos) = layer.iter().position(|&x| x == v) else {
                    continue;
                };
                if has_groups && v < real_count {
                    let g = ctx.graph.nodes[v].group_id;
                    let mut lo = cur_pos;
                    while lo > 0
                        && layer[lo - 1] < real_count
                        && ctx.graph.nodes[layer[lo - 1]].group_id == g
                    {
                        lo -= 1;
                    }
                    let mut hi = cur_pos;
                    while hi + 1 < n
                        && layer[hi + 1] < real_count
                        && ctx.graph.nodes[layer[hi + 1]].group_id == g
                    {
                        hi += 1;
                    }
                    if lo < hi
                        && sift_vertex_in_range(
                            layer,
                            cur_pos,
                            lo,
                            hi,
                            incoming,
                            outgoing,
                            pos_in_layer,
                        )
                    {
                        any_improved = true;
                    }
                } else if !has_groups
                    && sift_vertex_in_range(
                        layer,
                        cur_pos,
                        0,
                        n - 1,
                        incoming,
                        outgoing,
                        pos_in_layer,
                    )
                {
                    any_improved = true;
                }
            }
        }
        if !any_improved {
            break;
        }
    }
}

fn sift_vertex_in_range(
    layer: &mut [usize],
    cur_pos: usize,
    lo: usize,
    hi: usize,
    incoming: &WeightedAdj,
    outgoing: &WeightedAdj,
    pos_in_layer: &mut [usize],
) -> bool {
    let v = layer[cur_pos];
    let v_in = incoming.row(v);
    let v_out = outgoing.row(v);

    let mut delta = 0_i64;
    let mut best_delta = 0_i64;
    let mut best_pos = cur_pos;

    let mut pos = cur_pos;
    while pos > lo {
        let u = layer[pos - 1];
        let before = pair_crossings(incoming.row(u), v_in, pos_in_layer)
            + pair_crossings(outgoing.row(u), v_out, pos_in_layer);
        let after = pair_crossings(v_in, incoming.row(u), pos_in_layer)
            + pair_crossings(v_out, outgoing.row(u), pos_in_layer);
        delta += i64::from(after) - i64::from(before);
        layer.swap(pos - 1, pos);
        pos -= 1;
        if delta < best_delta {
            best_delta = delta;
            best_pos = pos;
        }
    }

    while pos < hi {
        let u = layer[pos + 1];
        let before = pair_crossings(v_in, incoming.row(u), pos_in_layer)
            + pair_crossings(v_out, outgoing.row(u), pos_in_layer);
        let after = pair_crossings(incoming.row(u), v_in, pos_in_layer)
            + pair_crossings(outgoing.row(u), v_out, pos_in_layer);
        delta += i64::from(after) - i64::from(before);
        layer.swap(pos, pos + 1);
        pos += 1;
        if delta < best_delta {
            best_delta = delta;
            best_pos = pos;
        }
    }

    while pos > best_pos {
        layer.swap(pos - 1, pos);
        pos -= 1;
    }

    refresh_single_layer(layer, pos_in_layer);
    best_delta < 0
}

/// Local adjacent-exchange pass swapping `(a, b)` whenever doing so strictly reduces
/// local adjacent-layer crossings without violating high-stability Mental-Map pinning.
fn transpose_pass(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    has_groups: bool,
    layers: &mut [Vec<usize>],
    incoming: &WeightedAdj,
    outgoing: &WeightedAdj,
    pos_in_layer: &mut [usize],
) {
    let pin_mental_map = ctx.options.stability_weight >= 0.5;

    for layer in layers.iter_mut() {
        if layer.len() < 2 {
            continue;
        }
        for _round in 0..3 {
            let mut improved = false;
            for i in 0..(layer.len() - 1) {
                let a = layer[i];
                let b = layer[i + 1];

                if a < real_count && b < real_count {
                    if (has_groups && ctx.graph.nodes[a].group_id != ctx.graph.nodes[b].group_id)
                        || (ctx.options.preserve_model_order && a < b)
                    {
                        continue;
                    }
                    // Avoid inverting two real nodes whose Mental-Map order is pinned under high stability.
                    if pin_mental_map {
                        if let (Some(pa), Some(pb)) = (
                            ctx.mental_map.get(ctx.graph.nodes[a].id),
                            ctx.mental_map.get(ctx.graph.nodes[b].id),
                        ) {
                            if pa.order < pb.order {
                                continue;
                            }
                        }
                    }
                }

                let before = pair_crossings(incoming.row(a), incoming.row(b), pos_in_layer)
                    + pair_crossings(outgoing.row(a), outgoing.row(b), pos_in_layer);
                let after = pair_crossings(incoming.row(b), incoming.row(a), pos_in_layer)
                    + pair_crossings(outgoing.row(b), outgoing.row(a), pos_in_layer);

                if after < before {
                    layer.swap(i, i + 1);
                    pos_in_layer[b] = i;
                    pos_in_layer[a] = i + 1;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }
}

/// Count crossings generated by vertex `left` placed immediately before `right`.
fn pair_crossings(
    left_nbrs: &[(u32, u32)],
    right_nbrs: &[(u32, u32)],
    pos_in_layer: &[usize],
) -> u32 {
    let mut count = 0_u32;
    for &(ln, lb) in left_nbrs {
        let lp = pos_in_layer[ln as usize];
        for &(rn, rb) in right_nbrs {
            let rp = pos_in_layer[rn as usize];
            if lp > rp || (lp == rp && f32::from_bits(lb) > f32::from_bits(rb)) {
                count += 1;
            }
        }
    }
    count
}

fn count_port_order_crossings(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    working_edges: &[WorkingEdge],
    segments: &[SegmentEdge],
    pos_in_layer: &[usize],
) -> u32 {
    if ctx.graph.ports.is_empty() {
        return 0;
    }
    let mut entries: Vec<(usize, usize, f32)> = Vec::new();
    for seg in segments {
        let orig = &ctx.graph.edges[seg.original_edge_index];
        let reversed = working_edges[seg.original_edge_index].reversed;
        let (eff_src_port, eff_tgt_port) = if reversed {
            (orig.target_port, orig.source_port)
        } else {
            (orig.source_port, orig.target_port)
        };
        for (is_in, owner, other, port_opt) in [
            (0_usize, seg.source, seg.target, eff_src_port),
            (1_usize, seg.target, seg.source, eff_tgt_port),
        ] {
            if owner >= real_count {
                continue;
            }
            let Some(pid) = port_opt else {
                continue;
            };
            let bias = port_order_bias(ctx, real_count, owner, Some(pid));
            if matches!(
                ctx.graph.nodes[owner].port_constraint,
                PortConstraint::FixedOrder
                    | PortConstraint::FixedPosition
                    | PortConstraint::FixedRatio
            ) && !super::routing::geometry::is_perpendicular_side(
                ctx.graph.ports[pid as usize].side,
                ctx.options.direction.is_horizontal(),
            ) {
                let side_id = ctx.graph.ports[pid as usize].side as usize;
                let owner_key = (owner * 2 + is_in) * 5 + side_id;
                entries.push((owner_key, pos_in_layer[other], bias));
            }
        }
    }
    if entries.len() < 2 {
        return 0;
    }
    crate::index::sort::sort_by(&mut entries, |a, b| {
        a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
    });
    let mut count = 0_u32;
    let mut start = 0;
    while start < entries.len() {
        let key = entries[start].0;
        let mut end = start + 1;
        while end < entries.len() && entries[end].0 == key {
            end += 1;
        }
        for i in start..end {
            for j in (i + 1)..end {
                if entries[i].1 < entries[j].1 && entries[i].2 > entries[j].2 {
                    count += 1;
                }
            }
        }
        start = end;
    }
    count
}

/// Count total bilayer crossings across all consecutive layer pairs using a
/// Binary Indexed Tree (`O(|E| log |V|)`, Barth–Jünger–Mutzel 2004).
pub(crate) fn count_all_crossings(
    segments: &[SegmentEdge],
    layer_of_node: &[usize],
    layers: &[Vec<usize>],
    pos_in_layer: &[usize],
) -> u32 {
    let layer_count = layers.len();
    if layer_count <= 1 {
        return 0;
    }

    let mut bucket_counts = vec![0_usize; layer_count - 1];
    for seg in segments {
        let ls = layer_of_node[seg.source];
        if ls + 1 < layer_count {
            bucket_counts[ls] += 1;
        }
    }
    let (mut buckets, mut bcur) = Csr::allocate(&bucket_counts, (0_u32, 0_u32));
    for seg in segments {
        let ls = layer_of_node[seg.source];
        if ls + 1 < layer_count {
            buckets.push_at(
                &mut bcur,
                ls,
                (
                    pos_in_layer[seg.source] as u32,
                    pos_in_layer[seg.target] as u32,
                ),
            );
        }
    }

    let mut total = 0_u32;
    let mut bit: Vec<u32> = Vec::new();
    for l in 0..(layer_count - 1) {
        let pairs = buckets.row_mut(l);
        if pairs.len() < 2 {
            continue;
        }
        total = total.saturating_add(count_bilayer_fenwick(pairs, layers[l + 1].len(), &mut bit));
    }
    total
}

/// Fenwick-tree (BIT) bilayer cross counter for adjacent layers (reusing `bit` scratch buffer).
fn count_bilayer_fenwick(pairs: &mut [(u32, u32)], lower_len: usize, bit: &mut Vec<u32>) -> u32 {
    if lower_len <= 1 {
        return 0;
    }
    sort_ord(pairs);

    bit.clear();
    bit.resize(lower_len + 1, 0);
    let mut crossings = 0_u32;

    for (inserted, &(_, t)) in pairs.iter().enumerate() {
        let ti = t as usize;
        let le_t = bit_prefix_sum(bit, ti + 1);
        crossings = crossings.saturating_add((inserted as u32).saturating_sub(le_t));
        bit_add(bit, ti + 1, 1);
    }

    crossings
}

#[inline]
fn bit_add(bit: &mut [u32], mut idx: usize, delta: u32) {
    while idx < bit.len() {
        bit[idx] += delta;
        idx += idx & idx.wrapping_neg();
    }
}

#[inline]
fn bit_prefix_sum(bit: &[u32], mut idx: usize) -> u32 {
    let mut sum = 0_u32;
    while idx > 0 {
        sum += bit[idx];
        idx &= idx - 1;
    }
    sum
}

/// Coordinate starts across layers: consecutive vertices on a DFS branch get
/// nearby keys even when connected by many virtual vertices. A reversed sweep of
/// the original ordering alone cannot escape a mirrored local minimum.
pub(super) fn branch_order(ctx: &PipelineContext<'_>, mut best: OrderedGraph) -> OrderedGraph {
    let g = &mut best.layered;
    let n = g.total_node_count;
    let (incoming, outgoing) = build_weighted_neighbors(
        ctx,
        g.real_node_count,
        n,
        &g.acyclic.edges,
        &g.segment_edges,
    );
    let mut pos = vec![0; n];
    let mut rows = g.layers.clone();
    let mut score = best.crossings;
    for attempt in 0..4 {
        if score == 0 {
            break;
        }
        let backward = attempt % 2 != 0;
        let mut keys = vec![usize::MAX; n];
        let mut stack = Vec::new();
        let mut next = 0;
        for level in 0..rows.len() {
            let row = &rows[if backward {
                rows.len() - 1 - level
            } else {
                level
            }];
            for &root in row {
                stack.push(root);
                while let Some(u) = stack.pop() {
                    if keys[u] != usize::MAX {
                        continue;
                    }
                    keys[u] = next;
                    next += 1;
                    let neighbors = if backward {
                        incoming.row(u)
                    } else {
                        outgoing.row(u)
                    };
                    if attempt < 2 {
                        for &(v, _) in neighbors {
                            stack.push(v as usize);
                        }
                    } else {
                        for &(v, _) in neighbors.iter().rev() {
                            stack.push(v as usize);
                        }
                    }
                }
            }
        }
        for row in &mut g.layers {
            sort_usize_by(row, &mut |a, b| keys[a].cmp(&keys[b]));
        }
        refresh_all_positions(&g.layers, &mut pos);
        run_crossing_schedule(
            ctx,
            g.real_node_count,
            false,
            g,
            &incoming,
            &outgoing,
            &mut pos,
            &mut rows,
            &mut score,
            ctx.options.crossing_sweeps.clamp(2, 6),
            attempt % 3 == 0,
            backward,
        );
        // Sifting a different basin can beat the best barycenter solution.
        sifting_pass(
            ctx,
            g.real_node_count,
            false,
            &mut g.layers,
            &incoming,
            &outgoing,
            &mut pos,
        );
        let current = count_all_crossings(&g.segment_edges, &g.layer_of_node, &g.layers, &pos);
        if current < score {
            rows.clone_from(&g.layers);
            score = current;
        }
    }
    refresh_all_positions(&rows, &mut pos);
    for backward in [false, true] {
        for k in 0..rows.len() {
            let layer = if backward { rows.len() - k - 1 } else { k };
            exact_small_row(&mut rows[layer], &incoming, &outgoing, &mut pos);
        }
    }
    score = count_all_crossings(&g.segment_edges, &g.layer_of_node, &rows, &pos);
    g.layers = rows;
    best.crossings = score;
    best
}

/// Optimize one small rank exactly for fixed neighbor orders. For a subset of
/// vertices, choosing its last vertex fixes all crossing costs involving that
/// vertex. Larger ranks keep the cheaper heuristic. Ties preserve the old order.
fn exact_small_row(
    row: &mut [usize],
    incoming: &WeightedAdj,
    outgoing: &WeightedAdj,
    pos: &mut [usize],
) {
    let len = row.len();
    if !(3..=10).contains(&len) {
        return;
    }
    let mut pair = [0u32; 100];
    let mut original = 0;
    for (i, &a) in row.iter().enumerate() {
        for (j, &b) in row.iter().enumerate() {
            if i != j {
                let cost = pair_crossings(incoming.row(a), incoming.row(b), pos)
                    + pair_crossings(outgoing.row(a), outgoing.row(b), pos);
                pair[i * 10 + j] = cost;
                if i < j {
                    original += cost;
                }
            }
        }
    }
    if original == 0 {
        return;
    }
    let full = (1usize << len) - 1;
    let mut dp = vec![u32::MAX; full + 1];
    dp[0] = 0;
    let mut last = vec![0; full + 1];
    for mask in 1..=full {
        let mut candidates = mask;
        while candidates > 0 {
            let j = candidates.trailing_zeros() as usize;
            candidates &= candidates - 1;
            let mut others = mask ^ (1 << j);
            let mut cost = dp[others];
            while others > 0 {
                let i = others.trailing_zeros() as usize;
                others &= others - 1;
                cost += pair[i * 10 + j];
            }
            if cost < dp[mask] {
                dp[mask] = cost;
                last[mask] = j;
            }
        }
    }
    if dp[full] >= original {
        return;
    }
    let orig = row.to_vec();
    let mut mask = full;
    for k in (0..len).rev() {
        let j = last[mask];
        row[k] = orig[j];
        pos[row[k]] = k;
        mask ^= 1 << j;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use crate::index::MentalMapIndex;
    use crate::model::{Edge, Graph, LayoutOptions, Node};
    use crate::pipeline::cycle_break::GreedyFasCycleBreaker;
    use crate::pipeline::layering::LongestPathLayerer;
    use crate::pipeline::traits::{CycleBreaker, LayerAssigner};

    use super::*;

    #[test]
    fn fenwick_cross_counter_matches_exact_inversions() {
        let mut bit = Vec::new();
        let mut pairs = vec![(0, 2), (1, 0), (2, 1)];
        assert_eq!(count_bilayer_fenwick(&mut pairs, 3, &mut bit), 2);

        let mut k33 = vec![
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 0),
            (2, 1),
            (2, 2),
        ];
        // K_{3,3} has C(3,2)*C(3,2) = 9 crossings in any linear order
        assert_eq!(count_bilayer_fenwick(&mut k33, 3, &mut bit), 9);
    }

    #[test]
    fn untangles_crossed_bipartite_pair() {
        let graph = Graph {
            nodes: vec![
                Node::new(0, 80.0, 40.0),
                Node::new(1, 80.0, 40.0),
                Node::new(2, 80.0, 40.0),
                Node::new(3, 80.0, 40.0),
            ],
            edges: vec![Edge::new(0, 0, 3), Edge::new(1, 1, 2)],
            ..Graph::default()
        };
        let opts = LayoutOptions {
            stability_weight: 0.0,
            ..LayoutOptions::default()
        };
        let mm = MentalMapIndex::from_graph(&graph);
        let ctx = PipelineContext {
            graph: &graph,
            options: &opts,
            mental_map: &mm,
        };
        let acyclic = GreedyFasCycleBreaker.break_cycles(&ctx);
        let layered = LongestPathLayerer.assign_layers(&ctx, acyclic);
        let ordered = BarycenterCrossingMinimizer.minimize_crossings(&ctx, layered);
        assert_eq!(ordered.crossings, 0);
    }
}
