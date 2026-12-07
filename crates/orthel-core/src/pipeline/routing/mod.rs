//! Stage 5: Clean-room Left-Edge orthogonal channel edge router with dummy-corridor support.
//!
//! # Submodules
//! - [`channels`]: Left-Edge interval-graph track packing keeping overlapping parallel trunks separated
//! - [`geometry`]: Endpoint anchors, perpendicular port stubs, multi-hop corridors, nested self-loops, and collinear simplification

mod channels;
mod geometry;

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::Rect;
use crate::index::SortedMap;
use crate::model::{EdgeRoute, Point, PortSide};

use super::ir::{PipelineContext, PlacedGraph};
use super::traits::EdgeRouter;
use channels::{ChannelAssignment, ChannelRequest};

/// Default Stage 5 strategy: strictly 90-degree Left-Edge orthogonal channel router
/// routing long edges through Brandes–Köpf dummy corridors to avoid intermediate nodes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelOrthogonalRouter;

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
    /// Waypoints in working acyclic order (first -> dummies -> last) after perpendicular stubs.
    working_waypoints: Vec<Point>,
    /// Starting channel index (`layer_of_node[we.source]`).
    start_channel: usize,
    /// Indices into the global `ChannelRequest` array for each hop in `working_waypoints`.
    hop_ids: Vec<usize>,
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

        // Pre-count portless attachments per `(node_idx, side)` so parallel portless
        // edges fan out cleanly from distinct anchor slots along the node boundary.
        let mut side_totals: SortedMap<(usize, PortSide), usize> = SortedMap::new();
        for we in working_edges {
            let orig = &ctx.graph.edges[we.original_index];
            if orig.source_port.is_none() {
                let s = geometry::default_source_side(ctx.options.direction, we.reversed);
                *side_totals.entry_or_insert_with((orig.source_node as usize, s), || 0) += 1;
            }
            if orig.target_port.is_none() {
                let s = geometry::default_target_side(ctx.options.direction, we.reversed);
                *side_totals.entry_or_insert_with((orig.target_node as usize, s), || 0) += 1;
            }
        }
        let mut side_cursors: SortedMap<(usize, PortSide), usize> = SortedMap::new();

        let mut requests: Vec<ChannelRequest> = Vec::new();
        let mut prepared: Vec<PreparedEdge> = Vec::with_capacity(working_edges.len());

        for we in working_edges {
            let orig = &ctx.graph.edges[we.original_index];
            let src_idx = orig.source_node as usize;
            let tgt_idx = orig.target_node as usize;

            let src_fallback = geometry::default_source_side(ctx.options.direction, we.reversed);
            let src_t = if orig.source_port.is_none() {
                let total = side_totals
                    .get(&(src_idx, src_fallback))
                    .copied()
                    .unwrap_or(1);
                let cur = side_cursors.entry_or_insert_with((src_idx, src_fallback), || 0);
                let slot = *cur;
                *cur += 1;
                ((slot as f32) + 1.0) / ((total as f32) + 1.0)
            } else {
                0.5
            };

            let tgt_fallback = geometry::default_target_side(ctx.options.direction, we.reversed);
            let tgt_t = if orig.target_port.is_none() {
                let total = side_totals
                    .get(&(tgt_idx, tgt_fallback))
                    .copied()
                    .unwrap_or(1);
                let cur = side_cursors.entry_or_insert_with((tgt_idx, tgt_fallback), || 0);
                let slot = *cur;
                *cur += 1;
                ((slot as f32) + 1.0) / ((total as f32) + 1.0)
            } else {
                0.5
            };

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
                    working_waypoints: Vec::new(),
                    start_channel: 0,
                    hop_ids: Vec::new(),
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
            let mut waypoints = Vec::with_capacity(chain.len() + 2);
            waypoints.push(effective_start);
            for &dummy_v in chain {
                waypoints.push(placed.dummy_points[dummy_v - real_count]);
            }
            waypoints.push(effective_end);

            let start_channel = layered.layer_of_node[we.source];
            let mut hop_ids = Vec::with_capacity(waypoints.len().saturating_sub(1));

            for (hop_offset, seg) in waypoints.windows(2).enumerate() {
                let hop_id = requests.len();
                let (s_a, s_b) = if horizontal {
                    (seg[0].y, seg[1].y)
                } else {
                    (seg[0].x, seg[1].x)
                };
                requests.push(ChannelRequest {
                    hop_id,
                    channel: start_channel + hop_offset,
                    lo: s_a.min(s_b),
                    hi: s_a.max(s_b),
                });
                hop_ids.push(hop_id);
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
                working_waypoints: waypoints,
                start_channel,
                hop_ids,
                leading_anchor,
                trailing_anchor,
            });
        }

        let assignment = ChannelAssignment::solve(
            &requests,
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

        let clearance = (ctx.options.node_spacing * 0.25)
            .min(ctx.options.edge_spacing * 0.5)
            .max(3.0);

        for item in prepared {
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
                let mut pts = Vec::with_capacity(item.working_waypoints.len() * 3 + 2);
                if let Some(lead) = item.leading_anchor {
                    pts.push(lead);
                }
                pts.push(item.working_waypoints[0]);

                for (idx, seg) in item.working_waypoints.windows(2).enumerate() {
                    let track = if item.start_channel + idx + 1 < placed.layer_primary_bounds.len()
                    {
                        assignment.coord_for(item.hop_ids[idx])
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
