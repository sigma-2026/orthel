//! Stage 5: Clean-room Left-Edge orthogonal channel edge router with dummy-corridor support.
//!
//! # Submodules
//! - [`channels`]: Left-Edge interval-graph track packing keeping overlapping parallel trunks separated
//! - [`geometry`]: Endpoint anchors, perpendicular port stubs, multi-hop corridors, nested self-loops, and collinear simplification

mod channels;
pub(crate) mod geometry;

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::Rect;
use crate::index::sort::sort_by;
use crate::model::{EdgeRoute, Point, PortSide};

use super::ir::{PipelineContext, PlacedGraph};
use super::traits::EdgeRouter;
use channels::{ChannelAssignment, ChannelRequest};

/// Default Stage 5 strategy: strictly 90-degree Left-Edge orthogonal channel router
/// routing long edges through Brandes–Köpf dummy corridors to avoid intermediate nodes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelOrthogonalRouter;

#[derive(Clone, Copy)]
struct PreparedEdge {
    original_index: usize,
    edge_id: u32,
    reversed: bool,
    is_self_loop: bool,
    src_node_idx: usize,
    tgt_node_idx: usize,
    label_width: f32,
    label_height: f32,
    start_anchor: Point,
    end_anchor: Point,
    /// Slice `[wp_start .. wp_start + wp_len]` into the flat `all_waypoints` buffer.
    wp_start: usize,
    wp_len: usize,
    /// Starting channel index (`layer_of_node[we.source]`).
    start_channel: usize,
    /// First index into the global `ChannelRequest` array for `working_waypoints` hops.
    first_hop: usize,
    /// Optional perpendicular stub prefix/suffix in working order.
    leading_anchor: Option<Point>,
    trailing_anchor: Option<Point>,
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
        // fan-ins never invert at the node border. Uses existing `Vec<usize>` / `Vec<f32>`
        // buffers to avoid extra tuple `Vec` monomorphizations in WASM.
        let slot_cap = working_edges.len() * 2;
        let mut slot_side_key = vec![usize::MAX; slot_cap];
        let mut slot_coord = vec![0.0_f32; slot_cap];
        let mut active_slots: Vec<usize> = Vec::with_capacity(slot_cap);
        for (e_idx, we) in working_edges.iter().enumerate() {
            let orig = &ctx.graph.edges[we.original_index];
            let src_idx = orig.source_node as usize;
            let tgt_idx = orig.target_node as usize;
            let chain = &layered.edge_chains[we.original_index];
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
                        geometry::default_target_side(ctx.options.direction, we.reversed),
                    )
                } else {
                    (
                        src_idx,
                        tgt_idx,
                        geometry::default_source_side(ctx.options.direction, we.reversed),
                    )
                };
                let adj_pt = if chain.is_empty() {
                    let n = &placed.nodes[other_idx];
                    Point::new(n.x + n.width * 0.5, n.y + n.height * 0.5)
                } else {
                    let use_last = is_target ^ we.reversed;
                    let d = if use_last {
                        chain[chain.len() - 1]
                    } else {
                        chain[0]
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
        sort_by(&mut active_slots, |&a, &b| {
            slot_side_key[a]
                .cmp(&slot_side_key[b])
                .then_with(|| crate::geom::math::cmp_f32(slot_coord[a], slot_coord[b]))
                .then_with(|| a.cmp(&b))
        });
        let mut portless_t = vec![0.5_f32; slot_cap];
        let mut i = 0;
        while i < active_slots.len() {
            let key = slot_side_key[active_slots[i]];
            let mut j = i + 1;
            while j < active_slots.len() && slot_side_key[active_slots[j]] == key {
                j += 1;
            }
            let total = (j - i) as f32;
            for (slot, &s_id) in active_slots[i..j].iter().enumerate() {
                portless_t[s_id] = ((slot as f32) + 1.0) / (total + 1.0);
            }
            i = j;
        }

        let mut requests: Vec<ChannelRequest> = Vec::new();
        let mut all_waypoints: Vec<Point> = Vec::with_capacity(working_edges.len() * 2);
        let mut prepared: Vec<PreparedEdge> = Vec::with_capacity(working_edges.len());

        for (e_idx, we) in working_edges.iter().enumerate() {
            let orig = &ctx.graph.edges[we.original_index];
            let src_idx = orig.source_node as usize;
            let tgt_idx = orig.target_node as usize;

            let src_fallback = geometry::default_source_side(ctx.options.direction, we.reversed);
            let src_t = portless_t[e_idx * 2];

            let tgt_fallback = geometry::default_target_side(ctx.options.direction, we.reversed);
            let tgt_t = portless_t[e_idx * 2 + 1];

            let (start_anchor, start_side) = geometry::resolve_endpoint(
                &placed.nodes[src_idx],
                orig.source_port,
                &placed.ports,
                src_fallback,
                src_t,
            );
            let (end_anchor, end_side) = geometry::resolve_endpoint(
                &placed.nodes[tgt_idx],
                orig.target_port,
                &placed.ports,
                tgt_fallback,
                tgt_t,
            );

            if we.is_self_loop {
                prepared.push(PreparedEdge {
                    original_index: we.original_index,
                    edge_id: orig.id,
                    reversed: we.reversed,
                    is_self_loop: true,
                    src_node_idx: src_idx,
                    tgt_node_idx: tgt_idx,
                    label_width: orig.label_width,
                    label_height: orig.label_height,
                    start_anchor,
                    end_anchor,
                    wp_start: 0,
                    wp_len: 0,
                    start_channel: 0,
                    first_hop: 0,
                    leading_anchor: None,
                    trailing_anchor: None,
                });
                continue;
            }

            // Orient endpoints in working acyclic order (source -> target) so hops align with channels.
            let ((w_start, w_start_side), (w_end, w_end_side)) = if we.reversed {
                ((end_anchor, end_side), (start_anchor, start_side))
            } else {
                ((start_anchor, start_side), (end_anchor, end_side))
            };

            let (leading_anchor, effective_start) =
                apply_perpendicular_stub(w_start, w_start_side, stub_len, horizontal);
            let (trailing_anchor, effective_end) =
                apply_perpendicular_stub(w_end, w_end_side, stub_len, horizontal);

            let chain = &layered.edge_chains[we.original_index];
            let way_offset = all_waypoints.len();
            all_waypoints.push(effective_start);
            for &dummy_v in chain {
                all_waypoints.push(placed.dummy_points[dummy_v - real_count]);
            }
            all_waypoints.push(effective_end);
            let wp_len = all_waypoints.len() - way_offset;

            let start_channel = layered.layer_of_node[we.source];
            let first_hop = requests.len();

            for (hop_offset, seg) in all_waypoints[way_offset..(way_offset + wp_len)]
                .windows(2)
                .enumerate()
            {
                let hop_id = requests.len();
                let (s_a, s_b) = if horizontal {
                    (seg[0].y, seg[1].y)
                } else {
                    (seg[0].x, seg[1].x)
                };
                requests.push(ChannelRequest {
                    hop_id,
                    channel: start_channel + hop_offset,
                    src_s: s_a,
                    tgt_s: s_b,
                    dir: 0,
                });
            }

            prepared.push(PreparedEdge {
                original_index: we.original_index,
                edge_id: orig.id,
                reversed: we.reversed,
                is_self_loop: false,
                src_node_idx: src_idx,
                tgt_node_idx: tgt_idx,
                label_width: orig.label_width,
                label_height: orig.label_height,
                start_anchor,
                end_anchor,
                wp_start: way_offset,
                wp_len,
                start_channel,
                first_hop,
                leading_anchor,
                trailing_anchor,
            });
        }

        let assignment = ChannelAssignment::solve(
            &mut requests,
            &placed.layer_primary_bounds,
            ctx.options.edge_spacing,
        );

        let mut self_loop_slots = vec![0_usize; ctx.graph.nodes.len()];
        let mut placed_labels: Vec<Rect> = Vec::new();
        let mut routes = vec![
            EdgeRoute {
                id: 0,
                points: Vec::new(),
                was_reversed: false,
                label_pos: None,
            };
            ctx.graph.edges.len()
        ];

        let spatial = geometry::NodeSpatialIndex::build(&placed.nodes);
        let clearance = (ctx.options.node_spacing * 0.25)
            .min(ctx.options.edge_spacing * 0.5)
            .max(3.0);

        for item in &prepared {
            let raw_points = if item.is_self_loop {
                let slot = self_loop_slots[item.src_node_idx];
                self_loop_slots[item.src_node_idx] += 1;
                let base_margin = ctx.options.edge_spacing.max(12.0);
                let margin = base_margin + (slot as f32) * ctx.options.edge_spacing.max(8.0);
                geometry::route_self_loop(
                    &placed.nodes[item.src_node_idx],
                    item.start_anchor,
                    item.end_anchor,
                    margin,
                )
            } else {
                let wps = &all_waypoints[item.wp_start..(item.wp_start + item.wp_len)];
                let mut pts = Vec::with_capacity(wps.len() * 3 + 2);
                if let Some(lead) = item.leading_anchor {
                    pts.push(lead);
                }
                pts.push(wps[0]);

                for (idx, seg) in wps.windows(2).enumerate() {
                    let track = if item.start_channel + idx + 1 < placed.layer_primary_bounds.len()
                    {
                        assignment.coord_for(item.first_hop + idx)
                    } else if horizontal {
                        (seg[0].x + seg[1].x) * 0.5
                    } else {
                        (seg[0].y + seg[1].y) * 0.5
                    };
                    geometry::append_channel_hop(&mut pts, seg[0], seg[1], track, horizontal);
                }

                if let Some(trail) = item.trailing_anchor {
                    pts.push(trail);
                }

                if item.reversed {
                    pts.reverse();
                }
                pts
            };

            let simplified = geometry::simplify_orthogonal(raw_points);
            let polyline = geometry::avoid_node_obstacles(
                simplified,
                &placed.nodes,
                &spatial,
                item.src_node_idx,
                item.tgt_node_idx,
                clearance,
            );

            let label_pos = if item.label_width > 0.0 && item.label_height > 0.0 {
                let pos = geometry::place_edge_label(
                    &polyline,
                    item.label_width,
                    item.label_height,
                    &placed.nodes,
                    &spatial,
                    &placed_labels,
                    ctx.options.edge_spacing.max(4.0),
                );
                placed_labels.push(Rect::from_xywh(
                    pos.x,
                    pos.y,
                    item.label_width,
                    item.label_height,
                ));
                Some(pos)
            } else {
                None
            };

            routes[item.original_index] = EdgeRoute {
                id: item.edge_id,
                points: polyline,
                was_reversed: item.reversed,
                label_pos,
            };
        }

        routes
    }
}

fn apply_perpendicular_stub(
    anchor: Point,
    side: PortSide,
    stub_len: f32,
    horizontal: bool,
) -> (Option<Point>, Point) {
    if geometry::is_perpendicular_side(side, horizontal) {
        (Some(anchor), geometry::push_stub(anchor, side, stub_len))
    } else {
        (None, anchor)
    }
}
