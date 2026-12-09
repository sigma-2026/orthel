//! Pure orthogonal polyline geometry: anchors, perpendicular port stubs,
//! multi-hop dummy-corridor polylines, nested self-loops, obstacle avoidance,
//! edge label placement, and collinear simplification.

use alloc::vec::Vec;

use crate::geom::math::{abs_f32, EPS};
use crate::geom::Rect;
use crate::index::sort::sort_usize_by;
use crate::model::{Direction, NodePlacement, Point, PortPlacement, PortSide};

const OBSTACLE_EPS: f32 = 0.25;

/// Compact `O(log V + k)` X-interval spatial index over placed nodes.
///
/// Sorts node indices once by `x` and stores prefix `max_right` so horizontal/vertical
/// segment queries and edge-label collision checks inspect only overlapping X bands
/// instead of scanning all `V` nodes on 1,000+ node graphs.
pub(crate) struct NodeSpatialIndex {
    by_x: Vec<usize>,
    max_right: Vec<f32>,
}

impl NodeSpatialIndex {
    pub(crate) fn build(nodes: &[NodePlacement]) -> Self {
        let mut by_x: Vec<usize> = crate::index::sort::iota(nodes.len());
        sort_usize_by(&mut by_x, &mut |a, b| {
            crate::geom::math::cmp_f32(nodes[a].x, nodes[b].x)
        });
        let mut max_right = Vec::with_capacity(by_x.len());
        let mut running = f32::NEG_INFINITY;
        for &idx in &by_x {
            let right = nodes[idx].x + nodes[idx].width;
            if right > running {
                running = right;
            }
            max_right.push(running);
        }
        Self { by_x, max_right }
    }

    /// Invoke `visit(node_idx, node)` for every node whose X interval overlaps `(x0, x1)`.
    /// Stops immediately if `visit` returns `true`.
    #[inline(never)]
    pub(crate) fn query_x(
        &self,
        nodes: &[NodePlacement],
        x0: f32,
        x1: f32,
        visit: &mut dyn FnMut(usize, &NodePlacement) -> bool,
    ) {
        let mut lo = 0_usize;
        let mut hi = self.by_x.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if nodes[self.by_x[mid]].x < x1 {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut i = lo;
        while i > 0 {
            i -= 1;
            if self.max_right[i] <= x0 {
                break;
            }
            let idx = self.by_x[i];
            let node = &nodes[idx];
            if node.x + node.width > x0 && visit(idx, node) {
                return;
            }
        }
    }
}

pub(crate) const fn default_source_side(direction: Direction, reversed: bool) -> PortSide {
    match (direction, reversed) {
        (Direction::Right, false) | (Direction::Left, true) => PortSide::East,
        (Direction::Left, false) | (Direction::Right, true) => PortSide::West,
        (Direction::Down, false) | (Direction::Up, true) => PortSide::South,
        (Direction::Up, false) | (Direction::Down, true) => PortSide::North,
    }
}

pub(crate) const fn default_target_side(direction: Direction, reversed: bool) -> PortSide {
    match (direction, reversed) {
        (Direction::Right, false) | (Direction::Left, true) => PortSide::West,
        (Direction::Left, false) | (Direction::Right, true) => PortSide::East,
        (Direction::Down, false) | (Direction::Up, true) => PortSide::North,
        (Direction::Up, false) | (Direction::Down, true) => PortSide::South,
    }
}

pub(crate) fn resolve_endpoint(
    node: &NodePlacement,
    port_opt: Option<u32>,
    placed_ports: &[PortPlacement],
    fallback_side: PortSide,
    slot_t: f32,
) -> (Point, PortSide) {
    if let Some(pid) = port_opt {
        let p = &placed_ports[pid as usize];
        return (Point::new(p.x, p.y), p.side);
    }
    let (x, y) = crate::pipeline::placement::ports::boundary_point(node, fallback_side, slot_t);
    (Point::new(x, y), fallback_side)
}

/// Resolve both source and target anchors/sides for an edge (routing portless self-loops
/// on the perpendicular North/East side so they never displace main-flow edges).
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_edge_endpoints(
    orig: &crate::model::Edge,
    placed_nodes: &[NodePlacement],
    placed_ports: &[PortPlacement],
    direction: Direction,
    reversed: bool,
    src_t: f32,
    tgt_t: f32,
) -> (Point, PortSide, Point, PortSide) {
    let src_idx = orig.source_node as usize;
    let tgt_idx = orig.target_node as usize;
    let (src_fb, st, tgt_fb, tt) = if src_idx == tgt_idx {
        let side = if direction.is_horizontal() {
            PortSide::North
        } else {
            PortSide::East
        };
        (side, 0.35_f32, side, 0.65_f32)
    } else {
        (
            default_source_side(direction, reversed),
            src_t,
            default_target_side(direction, reversed),
            tgt_t,
        )
    };
    let (sa, ss) = resolve_endpoint(
        &placed_nodes[src_idx],
        orig.source_port,
        placed_ports,
        src_fb,
        st,
    );
    let (ea, es) = resolve_endpoint(
        &placed_nodes[tgt_idx],
        orig.target_port,
        placed_ports,
        tgt_fb,
        tt,
    );
    (sa, ss, ea, es)
}

/// Route a self-loop strictly around the node's outer perimeter without ever
/// penetrating the node's interior, for any `(start_side, end_side)` combination.
#[inline(never)]
pub(crate) fn route_self_loop(
    node: &NodePlacement,
    start: Point,
    start_side: PortSide,
    end: Point,
    end_side: PortSide,
    margin: f32,
) -> Vec<Point> {
    let side_idx = |s: PortSide| match s {
        PortSide::North => 0_usize,
        PortSide::East | PortSide::Auto => 1,
        PortSide::South => 2,
        PortSide::West => 3,
    };
    let (x0, x1) = (node.x - margin, node.x + node.width + margin);
    let (y0, y1) = (node.y - margin, node.y + node.height + margin);
    let corners = [
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
        Point::new(x0, y0),
    ];
    let si = side_idx(start_side);
    let ei = side_idx(if end_side == PortSide::Auto {
        PortSide::West
    } else {
        end_side
    });
    let proj = |pt: Point, idx: usize| match idx {
        0 => Point::new(pt.x, y0),
        1 => Point::new(x1, pt.y),
        2 => Point::new(pt.x, y1),
        _ => Point::new(x0, pt.y),
    };
    let (s_out, e_out) = (proj(start, si), proj(end, ei));

    let mut pts = Vec::with_capacity(7);
    pts.push(start);
    pts.push(s_out);

    if si == ei && abs_f32(s_out.x - e_out.x) < EPS && abs_f32(s_out.y - e_out.y) < EPS {
        let corner = corners[match si {
            3 => 3,
            2 => 1,
            _ => 0,
        }];
        pts.push(corner);
        pts.push(if si == 1 || si == 3 {
            Point::new(end.x, corner.y)
        } else {
            Point::new(corner.x, end.y)
        });
        pts.push(end);
        return pts;
    }

    if si != ei {
        let fwd = (ei + 4 - si) % 4;
        let rev = (si + 4 - ei) % 4;
        let use_fwd = fwd < rev || (fwd == rev && si == 3);
        let mut cur = si;
        while cur != ei {
            if use_fwd {
                pts.push(corners[cur]);
                cur = (cur + 1) % 4;
            } else {
                cur = (cur + 3) % 4;
                pts.push(corners[cur]);
            }
        }
    }

    pts.push(e_out);
    pts.push(end);
    pts
}

/// Returns `true` when `side` faces perpendicular to the primary flow axis.
#[inline]
pub(crate) const fn is_perpendicular_side(side: PortSide, horizontal: bool) -> bool {
    if horizontal {
        matches!(side, PortSide::North | PortSide::South)
    } else {
        matches!(side, PortSide::East | PortSide::West)
    }
}

/// Extend a short orthogonal stub out from a port boundary.
#[inline]
pub(super) fn push_stub(pt: Point, side: PortSide, dist: f32) -> Point {
    match side {
        PortSide::North => Point::new(pt.x, pt.y - dist),
        PortSide::South => Point::new(pt.x, pt.y + dist),
        PortSide::East => Point::new(pt.x + dist, pt.y),
        PortSide::West | PortSide::Auto => Point::new(pt.x - dist, pt.y),
    }
}

/// Append a strictly orthogonal 3-segment (Z-shaped) hop connecting `a` to `b`
/// via primary-axis channel track coordinate `track_coord`.
#[allow(clippy::float_cmp)] // Even a subpixel offset needs a right-angle hop.
pub(crate) fn append_channel_hop(
    out: &mut Vec<Point>,
    a: Point,
    b: Point,
    track_coord: f32,
    horizontal: bool,
) {
    let (sa, sb) = if horizontal { (a.y, b.y) } else { (a.x, b.x) };
    if sa != sb {
        out.push(super::pt_ps(track_coord, sa, horizontal));
        out.push(super::pt_ps(track_coord, sb, horizontal));
    }
    out.push(b);
}

/// Returns `true` when axis-aligned segment `a -> b` strictly penetrates the open interior of `node`.
pub(super) fn segment_intersects_node_interior(a: Point, b: Point, node: &NodePlacement) -> bool {
    if node.width <= OBSTACLE_EPS * 2.0 || node.height <= OBSTACLE_EPS * 2.0 {
        return false;
    }
    let rx0 = node.x + OBSTACLE_EPS;
    let rx1 = node.x + node.width - OBSTACLE_EPS;
    let ry0 = node.y + OBSTACLE_EPS;
    let ry1 = node.y + node.height - OBSTACLE_EPS;

    if abs_f32(a.y - b.y) <= EPS {
        let sx0 = a.x.min(b.x);
        let sx1 = a.x.max(b.x);
        a.y > ry0 && a.y < ry1 && sx1 > rx0 && sx0 < rx1
    } else if abs_f32(a.x - b.x) <= EPS {
        let sy0 = a.y.min(b.y);
        let sy1 = a.y.max(b.y);
        a.x > rx0 && a.x < rx1 && sy1 > ry0 && sy0 < ry1
    } else {
        false
    }
}

#[inline]
fn point_strictly_inside(pt: Point, node: &NodePlacement) -> bool {
    node.width > OBSTACLE_EPS * 2.0
        && node.height > OBSTACLE_EPS * 2.0
        && pt.x > node.x + OBSTACLE_EPS
        && pt.x < node.x + node.width - OBSTACLE_EPS
        && pt.y > node.y + OBSTACLE_EPS
        && pt.y < node.y + node.height - OBSTACLE_EPS
}

/// Detour any orthogonal segment that cuts through the interior of any node
/// (including source/target nodes unless the anchor itself is a `FixedPosition`
/// interior port) while preserving strict 90-degree geometry.
#[inline(never)]
pub(crate) fn avoid_node_obstacles(
    mut pts: Vec<Point>,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    src_idx: usize,
    tgt_idx: usize,
    base_clearance: f32,
) -> Vec<Point> {
    if pts.len() < 2 || nodes.is_empty() {
        return pts;
    }
    let clearance = base_clearance.clamp(2.0, 18.0);
    let exempt_src = if point_strictly_inside(pts[0], &nodes[src_idx]) {
        src_idx
    } else {
        usize::MAX
    };
    let exempt_tgt = if point_strictly_inside(pts[pts.len() - 1], &nodes[tgt_idx]) {
        tgt_idx
    } else {
        usize::MAX
    };

    for _ in 0..8 {
        let mut changed = false;
        let mut next: Vec<Point> = Vec::with_capacity(pts.len() + 8);
        next.push(pts[0]);

        for seg in pts.windows(2) {
            let a = seg[0];
            let b = seg[1];
            let horizontal = abs_f32(a.y - b.y) <= EPS;
            let vertical = abs_f32(a.x - b.x) <= EPS;

            if !(horizontal || vertical) {
                next.push(b);
                continue;
            }

            let Some(obs) = query_seg_hit(a, b, nodes, spatial, exempt_src, exempt_tgt, false)
            else {
                next.push(b);
                continue;
            };

            changed = true;
            let (a_along, b_along, c_perp, along_lo, along_hi, perp_lo, perp_hi) = if horizontal {
                (a.x, b.x, a.y, obs.min_x, obs.max_x, obs.min_y, obs.max_y)
            } else {
                (a.y, b.y, a.x, obs.min_y, obs.max_y, obs.min_x, obs.max_x)
            };
            let span0 = a_along.min(b_along);
            let span1 = a_along.max(b_along);
            let p_lo = find_clear_line(
                horizontal,
                perp_lo - clearance,
                -clearance,
                span0,
                span1,
                nodes,
                spatial,
                exempt_src,
                exempt_tgt,
            );
            let p_hi = find_clear_line(
                horizontal,
                perp_hi + clearance,
                clearance,
                span0,
                span1,
                nodes,
                spatial,
                exempt_src,
                exempt_tgt,
            );
            let detour = if abs_f32(p_lo - c_perp) <= abs_f32(p_hi - c_perp) {
                p_lo
            } else {
                p_hi
            };
            let (entry, exit) = if a_along <= b_along {
                (
                    (along_lo - clearance).max(a_along),
                    (along_hi + clearance).min(b_along),
                )
            } else {
                (
                    (along_hi + clearance).min(a_along),
                    (along_lo - clearance).max(b_along),
                )
            };
            let mk = |along: f32, perp: f32| {
                if horizontal {
                    Point::new(along, perp)
                } else {
                    Point::new(perp, along)
                }
            };
            next.push(mk(entry, c_perp));
            next.push(mk(entry, detour));
            next.push(mk(exit, detour));
            next.push(mk(exit, c_perp));
            next.push(b);
        }

        pts = simplify_orthogonal(next);
        if !changed {
            break;
        }
    }

    pts
}

#[inline(never)]
fn query_seg_hit(
    a: Point,
    b: Point,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    exempt_src: usize,
    exempt_tgt: usize,
    first_only: bool,
) -> Option<Rect> {
    let mut hit: Option<Rect> = None;
    let qx0 = a.x.min(b.x) - OBSTACLE_EPS;
    let qx1 = a.x.max(b.x) + OBSTACLE_EPS;
    spatial.query_x(nodes, qx0, qx1, &mut |idx, node| {
        if idx != exempt_src && idx != exempt_tgt && segment_intersects_node_interior(a, b, node) {
            let r = Rect::from_xywh(node.x, node.y, node.width, node.height);
            match &mut hit {
                Some(acc) => acc.expand(r),
                None => hit = Some(r),
            }
            if first_only {
                return true;
            }
        }
        false
    });
    hit
}

#[allow(clippy::too_many_arguments)]
fn find_clear_line(
    horizontal: bool,
    mut coord: f32,
    step: f32,
    span0: f32,
    span1: f32,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    src_idx: usize,
    tgt_idx: usize,
) -> f32 {
    for _ in 0..16 {
        let (p0, p1) = if horizontal {
            (Point::new(span0, coord), Point::new(span1, coord))
        } else {
            (Point::new(coord, span0), Point::new(coord, span1))
        };
        let Some(b) = query_seg_hit(p0, p1, nodes, spatial, src_idx, tgt_idx, true) else {
            return coord;
        };
        coord = if horizontal {
            if step < 0.0 {
                b.min_y + step
            } else {
                b.max_y + step
            }
        } else if step < 0.0 {
            b.min_x + step
        } else {
            b.max_x + step
        };
    }
    coord
}

/// Place edge labels for all routed edges in a second pass after every edge's
/// final orthogonal polyline is known, avoiding nodes, previously placed labels,
/// and all edge segments across all four cardinal directions with a tight visual gap.
#[inline(never)]
pub(crate) fn place_all_edge_labels(
    routes: &mut [crate::model::EdgeRoute],
    orig_edges: &[crate::model::Edge],
    orig_indices: Option<&[usize]>,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    edge_spacing: f32,
) {
    // Place labels on shorter, more constrained edges first (e.g. direct 2-point edges)
    // so long multi-segment feedback corridors cannot steal a direct edge's only clean slot.
    let mut order: Vec<usize> = crate::index::sort::iota(routes.len());
    sort_usize_by(&mut order, &mut |a, b| {
        routes[a]
            .points
            .len()
            .cmp(&routes[b].points.len())
            .then_with(|| a.cmp(&b))
    });
    let mut placed_labels: Vec<Rect> = Vec::new();
    for i in order {
        let orig_idx = orig_indices.map_or(i, |map| map[i]);
        let orig = &orig_edges[orig_idx];
        if orig.label_width <= 0.0 || orig.label_height <= 0.0 {
            continue;
        }
        let pos = place_edge_label(
            i,
            routes,
            orig.label_width,
            orig.label_height,
            orig.label_placement,
            nodes,
            spatial,
            &placed_labels,
            edge_spacing,
        );
        placed_labels.push(Rect::from_xywh(
            pos.x,
            pos.y,
            orig.label_width,
            orig.label_height,
        ));
        routes[i].label_pos = Some(pos);
    }
}

/// Place a rectangular edge label `(label_w, label_h)` along `routes[route_idx]`,
/// searching all 4 directions around the edge's best segments to avoid nodes,
/// previously placed labels, and all routed edge segments while staying snug to the line.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn place_edge_label(
    route_idx: usize,
    routes: &[crate::model::EdgeRoute],
    label_w: f32,
    label_h: f32,
    placement: crate::model::LabelPlacement,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    placed_labels: &[Rect],
    edge_spacing: f32,
) -> Point {
    const HORIZ_MUL: [(i8, i8, u8); 8] = [
        (0, -1, 0),
        (0, 1, 1),
        (-1, 0, 2),
        (1, 0, 2),
        (0, -2, 4),
        (0, 2, 4),
        (0, -3, 6),
        (0, 3, 6),
    ];
    const RING_DIRS: [(i8, i8); 8] = [
        (0, -1),
        (0, 1),
        (1, 0),
        (-1, 0),
        (1, -1),
        (-1, -1),
        (1, 1),
        (-1, 1),
    ];
    let points = &routes[route_idx].points;
    if points.is_empty() {
        return Point::default();
    }

    // Collect up to 3 primary candidate segments (ordered by preference).
    let mut segs: [(Point, Point, f32); 3] = [(points[0], points[0], -1.0); 3];
    segs[0] = (points[0], *points.last().unwrap_or(&points[0]), 0.0);
    let mut seg_count = 1_usize;

    if placement == crate::model::LabelPlacement::Tail && points.len() >= 2 {
        segs[0] = (points[0], points[1], 1.0);
    } else if placement == crate::model::LabelPlacement::Head && points.len() >= 2 {
        segs[0] = (points[points.len() - 2], points[points.len() - 1], 1.0);
    } else {
        segs[0].2 = -1.0;
        for seg in points.windows(2) {
            let len = abs_f32(seg[1].x - seg[0].x) + abs_f32(seg[1].y - seg[0].y);
            if len > segs[0].2 {
                segs[2] = segs[1];
                segs[1] = segs[0];
                segs[0] = (seg[0], seg[1], len);
            } else if len > segs[1].2 {
                segs[2] = segs[1];
                segs[1] = (seg[0], seg[1], len);
            } else if len > segs[2].2 {
                segs[2] = (seg[0], seg[1], len);
            }
        }
        seg_count = 1 + usize::from(segs[1].2 >= 16.0) + usize::from(segs[2].2 >= 16.0);
    }

    // Crisp visual attachment gap (~4px) so labels feel clearly bound to their edge.
    let margin = crate::geom::math::clamp_f32(edge_spacing * 0.35, 3.0, 5.0);
    let step_x = label_w * 0.5 + margin;
    let step_y = label_h * 0.5 + margin;
    let fracs = [0.5_f32, 0.35, 0.65, 0.2, 0.8];

    let mut best_pos: Option<Point> = None;
    let mut best_cost = u32::MAX;

    for (seg_rank, &(a, b, _)) in segs[..seg_count].iter().enumerate() {
        let is_horiz = abs_f32(a.y - b.y) <= EPS;
        for &(mx, my, ring_cost_u8) in &HORIZ_MUL {
            let ring_cost = u32::from(ring_cost_u8);
            let (ox, oy) = if is_horiz {
                (f32::from(mx) * step_x, f32::from(my) * step_y)
            } else {
                (-f32::from(my) * step_x, f32::from(mx) * step_y)
            };
            for (f_idx, &raw_t) in fracs.iter().enumerate() {
                let t = match placement {
                    crate::model::LabelPlacement::Tail => raw_t * 0.5,
                    crate::model::LabelPlacement::Head => 1.0 - raw_t * 0.5,
                    crate::model::LabelPlacement::Center => raw_t,
                };
                let ax = a.x + (b.x - a.x) * t;
                let ay = a.y + (b.y - a.y) * t;
                let cand = Rect::from_xywh(
                    ax + ox - label_w * 0.5,
                    ay + oy - label_h * 0.5,
                    label_w,
                    label_h,
                );
                if rect_overlaps_any(cand, nodes, spatial, placed_labels) {
                    continue;
                }
                let edge_hits = count_edge_overlaps(cand, routes);
                let cross_other = if ring_cost >= 4 {
                    // Penalize jumping across another edge to sit on its far side.
                    let bridge = Rect {
                        min_x: cand.min_x.min(ax),
                        max_x: cand.max_x.max(ax),
                        min_y: cand.min_y.min(ay),
                        max_y: cand.max_y.max(ay),
                    };
                    count_edge_overlaps(bridge, routes).saturating_sub(1)
                } else {
                    0
                };
                let cost = edge_hits * 1000
                    + cross_other * 400
                    + (seg_rank as u32) * 40
                    + ring_cost * 10
                    + (f_idx as u32);
                if cost < best_cost {
                    best_cost = cost;
                    best_pos = Some(Point::new(cand.min_x, cand.min_y));
                    if cost == 0 {
                        return Point::new(cand.min_x, cand.min_y);
                    }
                }
            }
        }
    }

    if let Some(pos) = best_pos {
        return pos;
    }

    // Local 8-direction expanding radial ring search centered on the primary segment midpoint
    // so crowded edge labels stay visually near their own edge instead of jumping far away.
    let (best_a, best_b, _) = segs[0];
    let mid_x = (best_a.x + best_b.x) * 0.5;
    let mid_y = (best_a.y + best_b.y) * 0.5;
    let ring_step_x = label_w * 0.55 + margin;
    let ring_step_y = label_h * 0.55 + margin;
    for ring in 1..=8_u32 {
        let rf = ring as f32;
        for &(dx, dy) in &RING_DIRS {
            let cand = Rect::from_xywh(
                (mid_x + f32::from(dx) * rf * ring_step_x - label_w * 0.5).max(0.0),
                (mid_y + f32::from(dy) * rf * ring_step_y - label_h * 0.5).max(0.0),
                label_w,
                label_h,
            );
            if !rect_overlaps_any(cand, nodes, spatial, placed_labels) {
                return Point::new(cand.min_x, cand.min_y);
            }
        }
    }

    // Guaranteed obstacle-free fallback: stack below the lowest obstacle.
    let mut max_y = mid_y;
    for n in nodes {
        if n.y + n.height > max_y {
            max_y = n.y + n.height;
        }
    }
    for r in placed_labels {
        if r.max_y > max_y {
            max_y = r.max_y;
        }
    }
    let anchor_x = ((best_a.x + best_b.x) * 0.5 - label_w * 0.5).max(0.0);
    Point::new(anchor_x, max_y + margin)
}

/// Count how many routed orthogonal edge segments intersect `cand` (inflated by 1.5px
/// stroke clearance so labels never touch or graze any line).
#[inline(never)]
fn count_edge_overlaps(cand: Rect, routes: &[crate::model::EdgeRoute]) -> u32 {
    let pad = 1.5_f32;
    let rx0 = cand.min_x - pad;
    let rx1 = cand.max_x + pad;
    let ry0 = cand.min_y - pad;
    let ry1 = cand.max_y + pad;
    let mut hits = 0_u32;

    for route in routes {
        for seg in route.points.windows(2) {
            let a = seg[0];
            let b = seg[1];
            if abs_f32(a.y - b.y) <= EPS {
                let sx0 = a.x.min(b.x);
                let sx1 = a.x.max(b.x);
                if a.y > ry0 && a.y < ry1 && sx1 > rx0 && sx0 < rx1 {
                    hits += 1;
                }
            } else if abs_f32(a.x - b.x) <= EPS {
                let sy0 = a.y.min(b.y);
                let sy1 = a.y.max(b.y);
                if a.x > rx0 && a.x < rx1 && sy1 > ry0 && sy0 < ry1 {
                    hits += 1;
                }
            }
        }
    }
    hits
}

#[inline(never)]
fn rect_overlaps_any(
    cand: Rect,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    placed_labels: &[Rect],
) -> bool {
    let mut hit = false;
    spatial.query_x(nodes, cand.min_x, cand.max_x, &mut |_, n| {
        let nr = Rect::from_xywh(n.x, n.y, n.width, n.height);
        if rects_overlap(cand, nr) {
            hit = true;
            return true;
        }
        false
    });
    if hit {
        return true;
    }
    for &lr in placed_labels {
        if rects_overlap(cand, lr) {
            return true;
        }
    }
    false
}

#[inline]
fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.min_x < b.max_x - EPS
        && b.min_x < a.max_x - EPS
        && a.min_y < b.max_y - EPS
        && b.min_y < a.max_y - EPS
}

/// Remove consecutive duplicate and collinear redundant points while preserving
/// strict 90-degree orthogonal segments.
#[inline(never)]
#[allow(clippy::float_cmp)] // Merging merely near-collinear runs would create a diagonal.
pub(crate) fn simplify_orthogonal(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for pt in points {
        if let Some(&last) = out.last() {
            if last == pt {
                continue;
            }
        }
        let len = out.len();
        if len >= 2 {
            let a = out[len - 2];
            let b = out[len - 1];
            let same_x = a.x == b.x && b.x == pt.x;
            let same_y = a.y == b.y && b.y == pt.y;
            if same_x || same_y {
                out[len - 1] = pt;
                continue;
            }
        }
        out.push(pt);
    }
    out
}

/// Shared edge-route finalizer: simplifies orthogonal polyline and optionally detours
/// around unrelated node obstacles. Edge labels are placed afterward via
/// [`place_all_edge_labels`] once all edge polylines are finalized.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_edge_route(
    edge_id: u32,
    was_reversed: bool,
    raw_points: Vec<Point>,
    nodes: &[NodePlacement],
    spatial: &NodeSpatialIndex,
    src_idx: usize,
    tgt_idx: usize,
    clearance: f32,
    skip_avoid: bool,
) -> crate::model::EdgeRoute {
    let simplified = simplify_orthogonal(raw_points);
    let polyline = if skip_avoid {
        simplified
    } else {
        avoid_node_obstacles(simplified, nodes, spatial, src_idx, tgt_idx, clearance)
    };

    crate::model::EdgeRoute {
        id: edge_id,
        points: polyline,
        was_reversed,
        label_pos: None,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    #[allow(clippy::float_cmp)] // Strict axis alignment is the invariant under test.
    fn fractional_port_offset_keeps_a_strictly_orthogonal_hop() {
        let a = Point::new(32., 0.);
        let b = Point::new(32.0005, 100.);
        let mut points = vec![a];
        append_channel_hop(&mut points, a, b, 50., false);
        let simplified = simplify_orthogonal(points);
        assert_eq!(simplified.first(), Some(&a));
        assert_eq!(simplified.last(), Some(&b));
        assert!(simplified
            .windows(2)
            .all(|w| w[0].x == w[1].x || w[0].y == w[1].y));
    }

    #[test]
    fn simplify_removes_duplicates_and_collinear_midpoints() {
        let pts = vec![
            Point::new(0.0, 0.0),
            Point::new(0.0, 0.0),
            Point::new(50.0, 0.0),
            Point::new(100.0, 0.0),
            Point::new(100.0, 40.0),
            Point::new(100.0, 80.0),
        ];
        let simplified = simplify_orthogonal(pts);
        assert_eq!(
            simplified,
            vec![
                Point::new(0.0, 0.0),
                Point::new(100.0, 0.0),
                Point::new(100.0, 80.0),
            ]
        );
    }
}
