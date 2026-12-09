//! Stage 5: Clean-room Left-Edge orthogonal channel edge router with dummy-corridor
//! support and dedicated outer-perimeter feedback-loop routing.
//!
//! # Submodules
//! - [`channels`]: Left-Edge interval-graph track packing keeping overlapping parallel trunks separated
//! - [`geometry`]: Endpoint anchors, perpendicular port stubs, multi-hop corridors, nested self-loops, and collinear simplification

mod channels;
pub(crate) mod geometry;

use alloc::vec;
use alloc::vec::Vec;

use crate::index::sort::sort_usize_by;
use crate::model::{Edge, EdgeRoute, NodePlacement, Point, PortSide};

use super::ir::{PipelineContext, PlacedGraph, WorkingEdge};
use super::traits::EdgeRouter;
use channels::{ChannelAssignment, ChannelRequest};

/// Default Stage 5 strategy: strictly 90-degree Left-Edge orthogonal channel router
/// routing long edges through Brandes–Köpf dummy corridors and cycle feedback edges
/// along dedicated top/bottom outer perimeter tracks.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelOrthogonalRouter;

#[inline]
const fn is_outer_fb(we: &WorkingEdge, orig: &Edge) -> bool {
    we.reversed && !we.is_self_loop && (orig.source_port.is_some() || orig.target_port.is_some())
}

#[inline]
const fn pt_ps(p: f32, s: f32, horizontal: bool) -> Point {
    if horizontal {
        Point::new(p, s)
    } else {
        Point::new(s, p)
    }
}

#[inline]
const fn ps_of(pt: Point, horizontal: bool) -> (f32, f32) {
    if horizontal {
        (pt.x, pt.y)
    } else {
        (pt.y, pt.x)
    }
}

/// Least-absolute-deviation isotonic fit (pool-adjacent-violators with lower medians):
/// `out` is non-decreasing and maximizes the number of exact hits on `d`.
fn isotonic_l1(d: &[f32], out: &mut [f32]) {
    let mut blocks: Vec<(usize, usize, f32)> = Vec::with_capacity(d.len());
    let mut tmp: Vec<f32> = Vec::new();
    for k in 0..d.len() {
        blocks.push((k, k + 1, d[k]));
        while blocks.len() > 1 {
            let n = blocks.len();
            if blocks[n - 2].2 <= blocks[n - 1].2 {
                break;
            }
            let (s, _, _) = blocks[n - 2];
            let e = blocks[n - 1].1;
            blocks.truncate(n - 2);
            tmp.clear();
            tmp.extend_from_slice(&d[s..e]);
            crate::index::sort::sort_f32(&mut tmp);
            blocks.push((s, e, tmp[(tmp.len() - 1) / 2]));
        }
    }
    for &(s, e, v) in &blocks {
        for o in &mut out[s..e] {
            *o = v;
        }
    }
}

#[inline(never)]
fn escape_back_port(
    anchor: Point,
    side: PortSide,
    node: &NodePlacement,
    target_s: f32,
    stub_len: f32,
    horizontal: bool,
) -> (Point, Point) {
    let s1 = geometry::push_stub(anchor, side, stub_len);
    let (n_s0, n_s1) = if horizontal {
        (node.y, node.y + node.height)
    } else {
        (node.x, node.x + node.width)
    };
    let lo = n_s0 - stub_len;
    let hi = n_s1 + stub_len;
    let clear_s =
        if crate::geom::math::abs_f32(target_s - lo) <= crate::geom::math::abs_f32(target_s - hi) {
            lo
        } else {
            hi
        };
    let s2 = pt_ps(ps_of(s1, horizontal).0, clear_s, horizontal);
    (s1, s2)
}

#[inline(never)]
fn clear_to_vec(
    pts: &[Point],
    nodes: &[NodePlacement],
    spatial: &geometry::NodeSpatialIndex,
) -> Option<Vec<Point>> {
    let mut qx0 = f32::INFINITY;
    let mut qx1 = f32::NEG_INFINITY;
    for pt in pts {
        qx0 = qx0.min(pt.x);
        qx1 = qx1.max(pt.x);
    }
    let mut blocked = false;
    spatial.query_x(nodes, qx0 - 1.0, qx1 + 1.0, &mut |_idx, node| {
        if pts
            .windows(2)
            .any(|w| geometry::segment_intersects_node_interior(w[0], w[1], node))
        {
            blocked = true;
            return true;
        }
        false
    });
    if blocked {
        None
    } else {
        let mut out = Vec::with_capacity(pts.len());
        out.extend_from_slice(pts);
        Some(out)
    }
}

impl EdgeRouter for ChannelOrthogonalRouter {
    fn route_edges(&self, ctx: &PipelineContext<'_>, placed: &PlacedGraph) -> Vec<EdgeRoute> {
        let layered = &placed.ordered.layered;
        let working_edges = &layered.acyclic.edges;
        let real_count = layered.real_node_count;
        let horizontal = ctx.options.direction.is_horizontal();
        let stub_len = (ctx.options.layer_spacing * 0.2)
            .max(ctx.options.edge_spacing.max(6.0))
            .min((ctx.options.node_spacing * 0.4).max(4.0));

        // Order portless boundary attachment slots per `(node_idx, side)` monotonically
        // by each edge's adjacent waypoint coordinate so 1-to-N fan-outs and N-to-1
        // fan-ins never invert at the node border.
        let slot_cap = working_edges.len() * 2;
        let mut slot_side_key = vec![usize::MAX; slot_cap];
        let mut slot_coord = vec![0.0_f32; slot_cap];
        let mut active_slots: Vec<usize> = Vec::with_capacity(slot_cap);
        for (e_idx, we) in working_edges.iter().enumerate() {
            if we.is_self_loop {
                continue;
            }
            let orig = &ctx.graph.edges[we.original_index];
            let src_idx = orig.source_node as usize;
            let tgt_idx = orig.target_node as usize;
            let chain = &layered.edge_chains[we.original_index];
            let outer_fb = is_outer_fb(we, orig);
            let rev_corridor = we.reversed && !outer_fb;
            for is_target in [false, true] {
                let is_portless = if is_target {
                    orig.target_port.is_none()
                } else {
                    orig.source_port.is_none()
                };
                if !is_portless {
                    continue;
                }
                let (owner_idx, other_idx, side) = if is_target {
                    (
                        tgt_idx,
                        src_idx,
                        geometry::default_target_side(ctx.options.direction, rev_corridor),
                    )
                } else {
                    (
                        src_idx,
                        tgt_idx,
                        geometry::default_source_side(ctx.options.direction, rev_corridor),
                    )
                };
                let adj_pt = if chain.is_empty() || outer_fb {
                    let other_port = if is_target {
                        orig.source_port
                    } else {
                        orig.target_port
                    };
                    if let Some(pid) = other_port {
                        let p = &placed.ports[pid as usize];
                        Point::new(p.x, p.y)
                    } else {
                        let b = &placed.nodes[other_idx];
                        Point::new(b.x + b.width * 0.5, b.y + b.height * 0.5)
                    }
                } else {
                    let d = if is_target == rev_corridor {
                        chain[0]
                    } else {
                        chain[chain.len() - 1]
                    };
                    placed.dummy_points[d - real_count]
                };
                let s_id = e_idx * 2 + usize::from(is_target);
                slot_side_key[s_id] = owner_idx * 5 + (side as usize);
                slot_coord[s_id] = if matches!(side, PortSide::East | PortSide::West) {
                    adj_pt.y
                } else {
                    adj_pt.x
                };
                active_slots.push(s_id);
            }
        }
        sort_usize_by(&mut active_slots, &mut |a, b| {
            slot_side_key[a]
                .cmp(&slot_side_key[b])
                .then_with(|| crate::geom::math::cmp_f32(slot_coord[a], slot_coord[b]))
                .then_with(|| a.cmp(&b))
        });
        let mut face_groups: Vec<(usize, usize, f32, f32, f32)> = Vec::new();
        let mut face_counts = vec![0_usize; placed.nodes.len() * 5];
        let mut portless_t = vec![0.5_f32; slot_cap];
        let mut i = 0;
        while i < active_slots.len() {
            let key = slot_side_key[active_slots[i]];
            let owner = &placed.nodes[key / 5];
            let side_id = key % 5;
            let (origin, span) =
                if side_id == (PortSide::East as usize) || side_id == (PortSide::West as usize) {
                    (owner.y, owner.height)
                } else {
                    (owner.x, owner.width)
                };
            let mut j = i + 1;
            while j < active_slots.len() && slot_side_key[active_slots[j]] == key {
                j += 1;
            }
            let count = j - i;
            face_counts[key] = count;
            if span <= 1e-3 {
                let total = count as f32;
                for (slot, &s_id) in active_slots[i..j].iter().enumerate() {
                    portless_t[s_id] = ((slot as f32) + 1.0) / (total + 1.0);
                }
            } else {
                let desired_px = (ctx.options.edge_spacing * 0.5).max(6.0);
                let min_gap = (0.84_f32 / (count as f32)).min(desired_px / span);
                let t_hi = 0.92 - ((count - 1) as f32) * min_gap;
                let mut d: Vec<f32> = Vec::with_capacity(count);
                for (slot, &s_id) in active_slots[i..j].iter().enumerate() {
                    d.push((slot_coord[s_id] - origin) / span - (slot as f32) * min_gap);
                }
                let mut q = vec![0.0_f32; count];
                isotonic_l1(&d, &mut q);
                for (slot, &s_id) in active_slots[i..j].iter().enumerate() {
                    portless_t[s_id] = crate::geom::math::clamp_f32(q[slot], 0.08, t_hi.max(0.08))
                        + (slot as f32) * min_gap;
                }
                face_groups.push((i, j, origin, span, min_gap));
            }
            i = j;
        }

        // Pass 2 (Anti-Micro-Jog Relaxation): for every portless slot (single or multi),
        // first try to snap straight onto the opposite anchor/dummy within its legal
        // face bracket; if a straight line is blocked and the residual jog would fall
        // in the uncanny `(0.2, MIN_JOG)` band, pull the slot away so the orthogonal
        // step reads as intentional (>= MIN_JOG) rather than an alignment glitch.
        let min_jog = 10.0_f32;
        for _relax in 0..2 {
            for &(gi, gj, origin, span, min_gap) in &face_groups {
                let count = gj - gi;
                for slot in 0..count {
                    let s_id = active_slots[gi + slot];
                    let e_idx = s_id / 2;
                    let is_target = (s_id & 1) != 0;
                    let we = &working_edges[e_idx];
                    let orig = &ctx.graph.edges[we.original_index];
                    if is_outer_fb(we, orig) {
                        continue;
                    }
                    let lo_t = if slot == 0 {
                        0.08
                    } else {
                        (portless_t[active_slots[gi + slot - 1]] + min_gap).min(0.92)
                    };
                    let hi_t = if slot + 1 == count {
                        0.92
                    } else {
                        (portless_t[active_slots[gi + slot + 1]] - min_gap).max(0.08)
                    };
                    if lo_t > hi_t + 1e-4 {
                        continue;
                    }
                    let side_id = slot_side_key[s_id] % 5;
                    let is_ew = side_id == (PortSide::East as usize)
                        || side_id == (PortSide::West as usize);
                    let chain = &layered.edge_chains[we.original_index];
                    let rev_corridor = we.reversed;
                    let other_coord = if chain.is_empty() {
                        let (other_idx, other_port) = if is_target {
                            (orig.source_node as usize, orig.source_port)
                        } else {
                            (orig.target_node as usize, orig.target_port)
                        };
                        if let Some(pid) = other_port {
                            let p = &placed.ports[pid as usize];
                            let pt = if geometry::is_perpendicular_side(p.side, horizontal) {
                                geometry::push_stub(Point::new(p.x, p.y), p.side, stub_len)
                            } else {
                                Point::new(p.x, p.y)
                            };
                            if is_ew {
                                pt.y
                            } else {
                                pt.x
                            }
                        } else {
                            let other_node = &placed.nodes[other_idx];
                            let t = portless_t[e_idx * 2 + usize::from(!is_target)];
                            if is_ew {
                                other_node.y + other_node.height * t
                            } else {
                                other_node.x + other_node.width * t
                            }
                        }
                    } else {
                        let d = if is_target == rev_corridor {
                            chain[0]
                        } else {
                            chain[chain.len() - 1]
                        };
                        let dp = placed.dummy_points[d - real_count];
                        if is_ew {
                            dp.y
                        } else {
                            dp.x
                        }
                    };
                    let raw_t = (other_coord - origin) / span;
                    let tol_t = (crate::geom::math::EPS / span).max(1e-5);
                    if raw_t >= lo_t - tol_t && raw_t <= hi_t + tol_t {
                        portless_t[s_id] = crate::geom::math::clamp_f32(raw_t, lo_t, hi_t);
                    } else {
                        let clamped_t = crate::geom::math::clamp_f32(raw_t, lo_t, hi_t);
                        let clamped_s = origin + clamped_t * span;
                        let diff = other_coord - clamped_s;
                        if crate::geom::math::abs_f32(diff) >= crate::geom::math::EPS
                            && crate::geom::math::abs_f32(diff) < min_jog
                        {
                            if count == 1
                                && crate::geom::math::abs_f32(origin + 0.5 * span - other_coord)
                                    >= min_jog
                            {
                                portless_t[s_id] = 0.5;
                            } else {
                                let want_s = if diff > 0.0 {
                                    other_coord - min_jog
                                } else {
                                    other_coord + min_jog
                                };
                                portless_t[s_id] = crate::geom::math::clamp_f32(
                                    (want_s - origin) / span,
                                    lo_t,
                                    hi_t,
                                );
                            }
                        } else if count == 1 && crate::geom::math::abs_f32(diff) >= min_jog {
                            portless_t[s_id] = 0.5;
                        } else {
                            portless_t[s_id] = clamped_t;
                        }
                    }
                }
            }
        }

        let edge_count = working_edges.len();
        let mut requests: Vec<ChannelRequest> = Vec::new();
        let mut all_waypoints: Vec<Point> = Vec::with_capacity(edge_count * 2);
        let mut way_offsets = vec![0_usize; edge_count + 1];
        let mut first_hop = vec![0_usize; edge_count];
        let mut endpoints: Vec<(Point, PortSide)> = Vec::with_capacity(slot_cap);

        for (e_idx, we) in working_edges.iter().enumerate() {
            let orig = &ctx.graph.edges[we.original_index];
            let outer_fb = is_outer_fb(we, orig);
            let rev_corridor = we.reversed && !outer_fb;
            let (start_anchor, start_side, end_anchor, end_side) = geometry::resolve_edge_endpoints(
                orig,
                &placed.nodes,
                &placed.ports,
                ctx.options.direction,
                rev_corridor,
                portless_t[e_idx * 2],
                portless_t[e_idx * 2 + 1],
            );
            endpoints.push((start_anchor, start_side));
            endpoints.push((end_anchor, end_side));

            let way_offset = all_waypoints.len();
            way_offsets[e_idx] = way_offset;
            if we.is_self_loop || outer_fb {
                way_offsets[e_idx + 1] = way_offset;
                continue;
            }

            let s_perp = geometry::is_perpendicular_side(start_side, horizontal);
            let e_perp = geometry::is_perpendicular_side(end_side, horizontal);
            let s_back = !s_perp
                && start_side != PortSide::Auto
                && start_side != geometry::default_source_side(ctx.options.direction, rev_corridor);
            let e_back = !e_perp
                && end_side != PortSide::Auto
                && end_side != geometry::default_target_side(ctx.options.direction, rev_corridor);
            let eff_s = if s_perp {
                geometry::push_stub(start_anchor, start_side, stub_len)
            } else if s_back {
                escape_back_port(
                    start_anchor,
                    start_side,
                    &placed.nodes[orig.source_node as usize],
                    ps_of(end_anchor, horizontal).1,
                    stub_len,
                    horizontal,
                )
                .1
            } else {
                start_anchor
            };
            let eff_e = if e_perp {
                geometry::push_stub(end_anchor, end_side, stub_len)
            } else if e_back {
                escape_back_port(
                    end_anchor,
                    end_side,
                    &placed.nodes[orig.target_node as usize],
                    ps_of(start_anchor, horizontal).1,
                    stub_len,
                    horizontal,
                )
                .1
            } else {
                end_anchor
            };
            let (flow_start, flow_end) = if rev_corridor {
                (eff_e, eff_s)
            } else {
                (eff_s, eff_e)
            };

            all_waypoints.push(flow_start);
            for &dummy_v in &layered.edge_chains[we.original_index] {
                all_waypoints.push(placed.dummy_points[dummy_v - real_count]);
            }
            all_waypoints.push(flow_end);
            let way_end = all_waypoints.len();
            way_offsets[e_idx + 1] = way_end;

            let start_channel = layered.layer_of_node[we.source];
            first_hop[e_idx] = requests.len();
            for (hop_offset, seg) in all_waypoints[way_offset..way_end].windows(2).enumerate() {
                let (s_a, s_b) = if horizontal {
                    (seg[0].y, seg[1].y)
                } else {
                    (seg[0].x, seg[1].x)
                };
                requests.push(ChannelRequest {
                    hop_id: requests.len(),
                    channel: start_channel + hop_offset,
                    src_s: s_a,
                    tgt_s: s_b,
                    dir: 0,
                });
            }
        }

        let assignment = ChannelAssignment::solve(
            &mut requests,
            &placed.layer_primary_bounds,
            &placed.groups,
            horizontal,
            ctx.options.edge_spacing,
        );

        let mut band_min = f32::INFINITY;
        let mut band_max = f32::NEG_INFINITY;
        for np in &placed.nodes {
            let (s0, s1) = if horizontal {
                (np.y, np.y + np.height)
            } else {
                (np.x, np.x + np.width)
            };
            band_min = band_min.min(s0);
            band_max = band_max.max(s1);
        }
        let mut fb_slot = 0_usize;
        let fb_step = crate::geom::math::clamp_f32(ctx.options.edge_spacing, 8.0, 14.0);
        let fb_margin = (ctx.options.node_spacing * 0.5).max(16.0);

        let mut self_loop_slots = vec![0_usize; ctx.graph.nodes.len()];
        let mut orig_indices = Vec::with_capacity(working_edges.len());
        let mut routes = Vec::with_capacity(working_edges.len());

        let spatial = geometry::NodeSpatialIndex::build(&placed.nodes);
        let clearance = (ctx.options.node_spacing * 0.25)
            .min(ctx.options.edge_spacing * 0.5)
            .max(3.0);

        for (e_idx, we) in working_edges.iter().enumerate() {
            let orig = &ctx.graph.edges[we.original_index];
            let src_idx = orig.source_node as usize;
            let tgt_idx = orig.target_node as usize;
            let (start_anchor, start_side) = endpoints[e_idx * 2];
            let (end_anchor, end_side) = endpoints[e_idx * 2 + 1];
            let outer_fb = is_outer_fb(we, orig);
            let rev_corridor = we.reversed && !outer_fb;

            let raw_points = if we.is_self_loop {
                let slot = self_loop_slots[src_idx];
                self_loop_slots[src_idx] += 1;
                let base_margin = ctx
                    .options
                    .edge_spacing
                    .max(6.0)
                    .min((ctx.options.node_spacing * 0.45).max(6.0));
                let margin = base_margin
                    + (slot as f32)
                        * crate::geom::math::clamp_f32(ctx.options.edge_spacing, 4.0, 8.0);
                geometry::route_self_loop(
                    &placed.nodes[src_idx],
                    start_anchor,
                    start_side,
                    end_anchor,
                    end_side,
                    margin,
                )
            } else if outer_fb {
                let mid_s =
                    (ps_of(start_anchor, horizontal).1 + ps_of(end_anchor, horizontal).1) * 0.5;
                let off = fb_margin + (fb_slot as f32) * fb_step;
                fb_slot += 1;
                let outer_s = if (mid_s - band_min) <= (band_max - mid_s) {
                    band_min - off
                } else {
                    band_max + off
                };
                let s_out = geometry::push_stub(start_anchor, start_side, stub_len);
                let e_out = geometry::push_stub(end_anchor, end_side, stub_len);
                vec![
                    start_anchor,
                    s_out,
                    pt_ps(ps_of(s_out, horizontal).0, outer_s, horizontal),
                    pt_ps(ps_of(e_out, horizontal).0, outer_s, horizontal),
                    e_out,
                    end_anchor,
                ]
            } else {
                let mut custom_pts: Option<Vec<Point>> = None;
                let is_short = layered.edge_chains[we.original_index].is_empty();
                let s_perp = geometry::is_perpendicular_side(start_side, horizontal);
                let e_perp = geometry::is_perpendicular_side(end_side, horizontal);

                if is_short
                    && !s_perp
                    && !e_perp
                    && (orig.label_height > 0.0 || orig.label_width > 0.0)
                {
                    let (mut grp_len, mut grp_idx, mut max_lbl) = (0_usize, 0_usize, 0.0_f32);
                    for (k, other) in working_edges.iter().enumerate() {
                        let oe = &ctx.graph.edges[other.original_index];
                        if !other.is_self_loop
                            && !is_outer_fb(other, oe)
                            && other.source == we.source
                            && other.target == we.target
                            && layered.edge_chains[other.original_index].is_empty()
                        {
                            max_lbl = max_lbl.max(if horizontal {
                                oe.label_height
                            } else {
                                oe.label_width
                            });
                            if k == e_idx {
                                grp_idx = grp_len;
                            }
                            grp_len += 1;
                        }
                    }
                    if grp_len > 1 && max_lbl > 0.0 {
                        let la = layered.layer_of_node[we.source];
                        let lb = layered.layer_of_node[we.target];
                        let (a_p, a_s) = ps_of(start_anchor, horizontal);
                        let (b_p, b_s) = ps_of(end_anchor, horizontal);
                        let (gap_lo, gap_hi) =
                            if la + 1 == lb && lb < placed.layer_primary_bounds.len() {
                                let (_, hi_a) = placed.layer_primary_bounds[la];
                                let (lo_b, _) = placed.layer_primary_bounds[lb];
                                if a_p <= b_p {
                                    (hi_a.max(a_p), lo_b.min(b_p))
                                } else {
                                    (lo_b.min(a_p), hi_a.max(b_p))
                                }
                            } else {
                                (a_p, b_p)
                            };
                        let span_p = crate::geom::math::abs_f32(gap_hi - gap_lo);
                        let inset = ((grp_idx.min(grp_len - 1 - grp_idx) + 1) as f32)
                            * crate::geom::math::clamp_f32(span_p * 0.1, 6.0, 12.0);
                        if span_p > inset * 2.0 + 12.0 {
                            let dir_sign = if gap_hi >= gap_lo { 1.0_f32 } else { -1.0_f32 };
                            let p_in = gap_lo + dir_sign * inset;
                            let p_out = gap_hi - dir_sign * inset;
                            let pitch = max_lbl + ctx.options.edge_spacing.max(8.0);
                            let lane_s = (a_s + b_s) * 0.5
                                + ((grp_idx as f32) - 0.5 * ((grp_len - 1) as f32)) * pitch;
                            let clamp_face_lane = |node_idx: usize,
                                                   port_opt: Option<u32>,
                                                   side: PortSide,
                                                   fallback_s: f32|
                             -> f32 {
                                let side_key = node_idx * 5 + (side as usize);
                                if port_opt.is_none() && face_counts[side_key] == grp_len {
                                    let node = &placed.nodes[node_idx];
                                    let (orig_s, span_s) = if horizontal {
                                        (node.y, node.height)
                                    } else {
                                        (node.x, node.width)
                                    };
                                    if span_s > 1e-3 {
                                        let min_g = (0.84_f32 / (grp_len as f32)).min(6.0 / span_s);
                                        let lo_s =
                                            orig_s + (0.08 + (grp_idx as f32) * min_g) * span_s;
                                        let hi_s = orig_s
                                            + (0.92 - ((grp_len - 1 - grp_idx) as f32) * min_g)
                                                * span_s;
                                        return crate::geom::math::clamp_f32(
                                            lane_s,
                                            lo_s,
                                            hi_s.max(lo_s),
                                        );
                                    }
                                }
                                fallback_s
                            };
                            let lane_src_s =
                                clamp_face_lane(src_idx, orig.source_port, start_side, a_s);
                            let lane_tgt_s =
                                clamp_face_lane(tgt_idx, orig.target_port, end_side, b_s);
                            let cand = [
                                pt_ps(a_p, lane_src_s, horizontal),
                                pt_ps(p_in, lane_src_s, horizontal),
                                pt_ps(p_in, lane_s, horizontal),
                                pt_ps(p_out, lane_s, horizontal),
                                pt_ps(p_out, lane_tgt_s, horizontal),
                                pt_ps(b_p, lane_tgt_s, horizontal),
                            ];
                            custom_pts = clear_to_vec(&cand, &placed.nodes, &spatial);
                        }
                    }
                }

                if custom_pts.is_none() && is_short && s_perp && e_perp {
                    let (a_p, a_s) = ps_of(start_anchor, horizontal);
                    let (b_p, b_s) = ps_of(end_anchor, horizontal);
                    let start_neg = matches!(start_side, PortSide::North | PortSide::West);
                    let end_neg = matches!(end_side, PortSide::North | PortSide::West);
                    let bridge_s = if start_neg != end_neg
                        && ((start_neg && a_s > b_s + 2.0) || (!start_neg && a_s + 2.0 < b_s))
                    {
                        (a_s + b_s) * 0.5
                    } else if start_neg {
                        a_s.min(b_s) - stub_len
                    } else {
                        a_s.max(b_s) + stub_len
                    };
                    let cand = [
                        start_anchor,
                        pt_ps(a_p, bridge_s, horizontal),
                        pt_ps(b_p, bridge_s, horizontal),
                        end_anchor,
                    ];
                    custom_pts = clear_to_vec(&cand, &placed.nodes, &spatial);
                }

                if let Some(pts) = custom_pts {
                    pts
                } else {
                    let wps = &all_waypoints[way_offsets[e_idx]..way_offsets[e_idx + 1]];
                    let start_channel = layered.layer_of_node[we.source];
                    let mut pts = Vec::with_capacity(wps.len() * 3 + 6);
                    let s_back = !s_perp
                        && start_side != PortSide::Auto
                        && start_side
                            != geometry::default_source_side(ctx.options.direction, rev_corridor);
                    let e_back = !e_perp
                        && end_side != PortSide::Auto
                        && end_side
                            != geometry::default_target_side(ctx.options.direction, rev_corridor);
                    let (
                        head_anc,
                        head_side,
                        head_perp,
                        head_back,
                        tail_anc,
                        tail_side,
                        tail_perp,
                        tail_back,
                    ) = if rev_corridor {
                        (
                            end_anchor,
                            end_side,
                            e_perp,
                            e_back,
                            start_anchor,
                            start_side,
                            s_perp,
                            s_back,
                        )
                    } else {
                        (
                            start_anchor,
                            start_side,
                            s_perp,
                            s_back,
                            end_anchor,
                            end_side,
                            e_perp,
                            e_back,
                        )
                    };
                    if head_back {
                        pts.push(head_anc);
                        pts.push(geometry::push_stub(head_anc, head_side, stub_len));
                    } else if head_perp {
                        pts.push(head_anc);
                    }
                    pts.push(wps[0]);
                    for (idx, seg) in wps.windows(2).enumerate() {
                        let track = if start_channel + idx + 1 < placed.layer_primary_bounds.len() {
                            assignment.coord_for(first_hop[e_idx] + idx)
                        } else if horizontal {
                            (seg[0].x + seg[1].x) * 0.5
                        } else {
                            (seg[0].y + seg[1].y) * 0.5
                        };
                        geometry::append_channel_hop(&mut pts, seg[0], seg[1], track, horizontal);
                    }
                    if tail_back {
                        pts.push(geometry::push_stub(tail_anc, tail_side, stub_len));
                        pts.push(tail_anc);
                    } else if tail_perp {
                        pts.push(tail_anc);
                    }
                    if rev_corridor {
                        pts.reverse();
                    }
                    pts
                }
            };

            orig_indices.push(we.original_index);
            let edge_clearance = clearance + ((e_idx & 3) as f32) * 2.5;
            routes.push(geometry::finalize_edge_route(
                orig.id,
                we.reversed,
                raw_points,
                &placed.nodes,
                &spatial,
                src_idx,
                tgt_idx,
                edge_clearance,
                false,
            ));
        }

        geometry::place_all_edge_labels(
            &mut routes,
            &ctx.graph.edges,
            Some(&orig_indices),
            &placed.nodes,
            &spatial,
            ctx.options.edge_spacing,
        );

        routes
    }
}
