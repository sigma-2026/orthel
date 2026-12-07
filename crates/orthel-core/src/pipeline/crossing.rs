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

use crate::index::sort::{sort_by, sort_ord};
use crate::index::Csr;

use super::ir::{LayeredGraph, OrderedGraph, PipelineContext, SegmentEdge};
use super::placement::groups::ancestor_at_depth;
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

        seed_initial_layer_order(ctx, real_count, &mut layered.layers);

        let (incoming, outgoing) =
            build_weighted_neighbors(ctx, real_count, total_count, &layered.segment_edges);
        let mut pos_in_layer = vec![0_usize; total_count];
        refresh_all_positions(&layered.layers, &mut pos_in_layer);

        let mut best_layers = layered.layers.clone();
        let mut best_crossings = count_all_crossings(
            &layered.segment_edges,
            &layered.layer_of_node,
            &layered.layers,
            &pos_in_layer,
        );

        let sweeps = ctx.options.crossing_sweeps.max(1);
        for sweep in 0..sweeps {
            if sweep % 2 == 0 {
                for layer in layered.layers.iter_mut().skip(1) {
                    sort_layer_by_barycenter(ctx, real_count, layer, &incoming, &pos_in_layer);
                    refresh_single_layer(layer, &mut pos_in_layer);
                }
            } else {
                for layer in layered.layers.iter_mut().rev().skip(1) {
                    sort_layer_by_barycenter(ctx, real_count, layer, &outgoing, &pos_in_layer);
                    refresh_single_layer(layer, &mut pos_in_layer);
                }
            }

            if ctx.options.stability_weight < 0.9 {
                transpose_pass(
                    ctx,
                    real_count,
                    &mut layered.layers,
                    &incoming,
                    &outgoing,
                    &mut pos_in_layer,
                );
            }

            let cur_crossings = count_all_crossings(
                &layered.segment_edges,
                &layered.layer_of_node,
                &layered.layers,
                &pos_in_layer,
            );
            if cur_crossings < best_crossings {
                best_crossings = cur_crossings;
                best_layers.clone_from(&layered.layers);
                if best_crossings == 0 {
                    break;
                }
            }
        }

        layered.layers = best_layers;
        enforce_group_cohesion(ctx, real_count, &mut layered.layers);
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

/// Keep nodes sharing the same group (or nested ancestor group) contiguous within
/// every layer so sibling and nested group bounding boxes never interleave or overlap.
fn enforce_group_cohesion(ctx: &PipelineContext<'_>, real_count: usize, layers: &mut [Vec<usize>]) {
    let has_groups = ctx.graph.nodes.iter().any(|n| n.group_id.is_some());
    if !has_groups {
        return;
    }

    for layer in layers.iter_mut() {
        if layer.len() <= 2 {
            continue;
        }
        let snapshot = layer.clone();
        layer.clear();
        cluster_layer_at_depth(ctx, real_count, &snapshot, 0, layer);
    }
}

fn cluster_layer_at_depth(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    items: &[usize],
    depth: usize,
    out: &mut Vec<usize>,
) {
    let mut c_gid: Vec<u32> = Vec::with_capacity(items.len()); // u32::MAX == None
    let mut c_pos: Vec<f32> = Vec::with_capacity(items.len());
    let mut c_key: Vec<u32> = Vec::with_capacity(items.len());
    let mut c_members: Vec<Vec<usize>> = Vec::with_capacity(items.len());

    for (pos, &v) in items.iter().enumerate() {
        let gid = (v < real_count)
            .then(|| ctx.graph.nodes[v].group_id)
            .flatten()
            .and_then(|g| ancestor_at_depth(&ctx.graph.groups, g, depth));
        let key = vertex_sort_key(ctx, real_count, v);
        if let Some(g) = gid {
            if let Some(idx) = c_gid.iter().position(|&id| id == g) {
                c_members[idx].push(v);
                c_pos[idx] += pos as f32;
                if key < c_key[idx] {
                    c_key[idx] = key;
                }
                continue;
            }
        }
        c_gid.push(gid.unwrap_or(u32::MAX));
        c_pos.push(pos as f32);
        c_key.push(key);
        c_members.push(vec![v]);
    }

    for idx in 0..c_gid.len() {
        c_pos[idx] /= c_members[idx].len() as f32;
    }

    let mut order: Vec<usize> = (0..c_gid.len()).collect();
    sort_by(&mut order, |&a, &b| {
        crate::geom::math::cmp_f32(c_pos[a], c_pos[b]).then_with(|| c_key[a].cmp(&c_key[b]))
    });

    let has_hierarchy = !ctx.graph.groups.is_empty();
    for idx in order {
        let members = &c_members[idx];
        if has_hierarchy
            && c_gid[idx] != u32::MAX
            && members.len() > 1
            && members.iter().any(|&v| {
                v < real_count
                    && ctx.graph.nodes[v]
                        .group_id
                        .and_then(|g| ancestor_at_depth(&ctx.graph.groups, g, depth + 1))
                        .is_some()
            })
        {
            cluster_layer_at_depth(ctx, real_count, members, depth + 1, out);
        } else {
            out.extend_from_slice(members);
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
    for layer in layers.iter_mut() {
        sort_by(layer, |&a, &b| {
            let pa = (a < real_count)
                .then(|| ctx.mental_map.get(ctx.graph.nodes[a].id).map(|p| p.order))
                .flatten();
            let pb = (b < real_count)
                .then(|| ctx.mental_map.get(ctx.graph.nodes[b].id).map(|p| p.order))
                .flatten();
            match (pa, pb) {
                (Some(oa), Some(ob)) => oa.cmp(&ob).then_with(|| {
                    vertex_sort_key(ctx, real_count, a).cmp(&vertex_sort_key(ctx, real_count, b))
                }),
                (Some(_), None) => core::cmp::Ordering::Less,
                (None, Some(_)) => core::cmp::Ordering::Greater,
                (None, None) => {
                    vertex_sort_key(ctx, real_count, a).cmp(&vertex_sort_key(ctx, real_count, b))
                }
            }
        });
    }
}

type WeightedAdj = Csr<(u32, u32)>;

fn build_weighted_neighbors(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    total_count: usize,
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
        let src_bias = if seg.source < real_count {
            orig.source_port.map_or(0.0, |p| {
                (ctx.graph.ports[p as usize].order as f32) * PORT_ORDER_BIAS_SCALE
            })
        } else {
            0.0
        };
        let tgt_bias = if seg.target < real_count {
            orig.target_port.map_or(0.0, |p| {
                (ctx.graph.ports[p as usize].order as f32) * PORT_ORDER_BIAS_SCALE
            })
        } else {
            0.0
        };

        outgoing.push_at(
            &mut out_cur,
            seg.source,
            (seg.target as u32, tgt_bias.to_bits()),
        );
        incoming.push_at(
            &mut in_cur,
            seg.target,
            (seg.source as u32, src_bias.to_bits()),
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

fn sort_layer_by_barycenter(
    ctx: &PipelineContext<'_>,
    real_count: usize,
    layer: &mut [usize],
    neighbors: &WeightedAdj,
    pos_in_layer: &[usize],
) {
    let stability_weight = ctx.options.stability_weight;
    let mut scored: Vec<(usize, f32)> = Vec::with_capacity(layer.len());

    for (current_idx, &u) in layer.iter().enumerate() {
        let nbrs = neighbors.row(u);
        let bary = if nbrs.is_empty() {
            current_idx as f32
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

        scored.push((u, final_score));
    }

    sort_by(&mut scored, |&(ua, sa), &(ub, sb)| {
        crate::geom::math::cmp_f32(sa, sb).then_with(|| {
            vertex_sort_key(ctx, real_count, ua).cmp(&vertex_sort_key(ctx, real_count, ub))
        })
    });

    for (dst, (u, _)) in layer.iter_mut().zip(scored) {
        *dst = u;
    }
}

/// Local adjacent-exchange pass swapping `(a, b)` whenever doing so strictly reduces
/// local adjacent-layer crossings without violating high-stability Mental-Map pinning.
fn transpose_pass(
    ctx: &PipelineContext<'_>,
    real_count: usize,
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
        for i in 0..(layer.len() - 1) {
            let a = layer[i];
            let b = layer[i + 1];

            // Avoid inverting two real nodes whose Mental-Map order is pinned under high stability.
            if pin_mental_map && a < real_count && b < real_count {
                if let (Some(pa), Some(pb)) = (
                    ctx.mental_map.get(ctx.graph.nodes[a].id),
                    ctx.mental_map.get(ctx.graph.nodes[b].id),
                ) {
                    if pa.order < pb.order {
                        continue;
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
    for &(ln, _) in left_nbrs {
        let lp = pos_in_layer[ln as usize];
        for &(rn, _) in right_nbrs {
            if lp > pos_in_layer[rn as usize] {
                count += 1;
            }
        }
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
        total += count_bilayer_fenwick(pairs, layers[l + 1].len(), &mut bit);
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
        crossings += (inserted as u32) - le_t;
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
