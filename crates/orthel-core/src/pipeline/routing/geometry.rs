//! Pure orthogonal polyline geometry: anchors, perpendicular port stubs,
//! multi-hop dummy-corridor polylines, nested self-loops, obstacle avoidance,
//! edge label placement, and collinear simplification.

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::math::{abs_f32, EPS};
use crate::geom::Rect;
use crate::model::{Direction, NodePlacement, Point, PortPlacement, PortSide};

const OBSTACLE_EPS: f32 = 0.25;

pub(super) const fn default_source_side(direction: Direction, reversed: bool) -> PortSide {
    match (direction, reversed) {
        (Direction::Right, false) | (Direction::Left, true) => PortSide::East,
        (Direction::Left, false) | (Direction::Right, true) => PortSide::West,
        (Direction::Down, false) | (Direction::Up, true) => PortSide::South,
        (Direction::Up, false) | (Direction::Down, true) => PortSide::North,
    }
}

pub(super) const fn default_target_side(direction: Direction, reversed: bool) -> PortSide {
    match (direction, reversed) {
        (Direction::Right, false) | (Direction::Left, true) => PortSide::West,
        (Direction::Left, false) | (Direction::Right, true) => PortSide::East,
        (Direction::Down, false) | (Direction::Up, true) => PortSide::North,
        (Direction::Up, false) | (Direction::Down, true) => PortSide::South,
    }
}

pub(super) fn resolve_endpoint(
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
    let pt = match fallback_side {
        PortSide::North => Point::new(node.x + node.width * slot_t, node.y),
        PortSide::South => Point::new(node.x + node.width * slot_t, node.y + node.height),
        PortSide::East => Point::new(node.x + node.width, node.y + node.height * slot_t),
        PortSide::West | PortSide::Auto => Point::new(node.x, node.y + node.height * slot_t),
    };
    (pt, fallback_side)
}

/// Route a self-loop around the node's outer perimeter with distinct margin per loop slot.
pub(super) fn route_self_loop(
    node: &NodePlacement,
    start: Point,
    end: Point,
    margin: f32,
) -> Vec<Point> {
    let top_y = node.y - margin;
    let right_x = node.x + node.width + margin;
    vec![
        start,
        Point::new(right_x, start.y),
        Point::new(right_x, top_y),
        Point::new(end.x, top_y),
        end,
    ]
}

/// Returns `true` when `side` faces perpendicular to the primary flow axis.
#[inline]
pub(super) const fn is_perpendicular_side(side: PortSide, horizontal: bool) -> bool {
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
pub(super) fn append_channel_hop(
    out: &mut Vec<Point>,
    a: Point,
    b: Point,
    track_coord: f32,
    horizontal: bool,
) {
    if horizontal {
        if abs_f32(a.y - b.y) < EPS {
            out.push(b);
        } else {
            out.push(Point::new(track_coord, a.y));
            out.push(Point::new(track_coord, b.y));
            out.push(b);
        }
    } else if abs_f32(a.x - b.x) < EPS {
        out.push(b);
    } else {
        out.push(Point::new(a.x, track_coord));
        out.push(Point::new(b.x, track_coord));
        out.push(b);
    }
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

/// Detour any orthogonal segment that cuts through the interior of an unrelated node
/// (`idx != src_idx && idx != tgt_idx`) while preserving strict 90-degree geometry.
pub(super) fn avoid_node_obstacles(
    mut pts: Vec<Point>,
    nodes: &[NodePlacement],
    src_idx: usize,
    tgt_idx: usize,
    base_clearance: f32,
) -> Vec<Point> {
    if pts.len() < 2 || nodes.len() <= 2 {
        return pts;
    }
    let clearance = base_clearance.clamp(2.0, 10.0);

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

            // Find the union bounding box of all unrelated nodes pierced by this segment.
            let mut hit: Option<Rect> = None;
            for (idx, node) in nodes.iter().enumerate() {
                if idx == src_idx || idx == tgt_idx {
                    continue;
                }
                if segment_intersects_node_interior(a, b, node) {
                    let r = Rect::from_xywh(node.x, node.y, node.width, node.height);
                    match &mut hit {
                        Some(acc) => acc.expand(r),
                        None => hit = Some(r),
                    }
                }
            }

            let Some(obs) = hit else {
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
                src_idx,
                tgt_idx,
            );
            let p_hi = find_clear_line(
                horizontal,
                perp_hi + clearance,
                clearance,
                span0,
                span1,
                nodes,
                src_idx,
                tgt_idx,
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

#[allow(clippy::too_many_arguments)]
fn find_clear_line(
    horizontal: bool,
    mut coord: f32,
    step: f32,
    span0: f32,
    span1: f32,
    nodes: &[NodePlacement],
    src_idx: usize,
    tgt_idx: usize,
) -> f32 {
    for _ in 0..16 {
        let mut blocker: Option<&NodePlacement> = None;
        let (p0, p1) = if horizontal {
            (Point::new(span0, coord), Point::new(span1, coord))
        } else {
            (Point::new(coord, span0), Point::new(coord, span1))
        };
        for (idx, node) in nodes.iter().enumerate() {
            if idx == src_idx || idx == tgt_idx {
                continue;
            }
            if segment_intersects_node_interior(p0, p1, node) {
                blocker = Some(node);
                break;
            }
        }
        let Some(b) = blocker else {
            return coord;
        };
        coord = if horizontal {
            if step < 0.0 {
                b.y + step
            } else {
                b.y + b.height + step
            }
        } else if step < 0.0 {
            b.x + step
        } else {
            b.x + b.width + step
        };
    }
    coord
}

/// Place a rectangular edge label `(label_w, label_h)` along `points`, avoiding all
/// placed nodes and any previously placed edge labels.
pub(super) fn place_edge_label(
    points: &[Point],
    label_w: f32,
    label_h: f32,
    nodes: &[NodePlacement],
    placed_labels: &[Rect],
    gap: f32,
) -> Point {
    if points.is_empty() {
        return Point::default();
    }

    // Pick the longest orthogonal segment as the primary anchor.
    let mut best_a = points[0];
    let mut best_b = *points.last().unwrap_or(&points[0]);
    let mut best_len = -1.0_f32;
    for seg in points.windows(2) {
        let len = abs_f32(seg[1].x - seg[0].x) + abs_f32(seg[1].y - seg[0].y);
        if len > best_len {
            best_len = len;
            best_a = seg[0];
            best_b = seg[1];
        }
    }

    let is_horiz = abs_f32(best_a.y - best_b.y) <= EPS;
    let margin = gap.max(4.0);
    let step_x = label_w * 0.5 + margin;
    let step_y = label_h * 0.5 + margin;

    let fracs = [0.5_f32, 0.35, 0.65, 0.2, 0.8];
    let rings: [f32; 7] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0];

    // Search outward in rings perpendicular to the anchor segment, then fallback below canvas.
    for &ring in &rings {
        for &t in &fracs {
            let ax = best_a.x + (best_b.x - best_a.x) * t;
            let ay = best_a.y + (best_b.y - best_a.y) * t;
            let (cx, cy) = if is_horiz {
                (ax, ay + ring * step_y)
            } else {
                (ax + ring * step_x, ay)
            };
            let cand = Rect::from_xywh(cx - label_w * 0.5, cy - label_h * 0.5, label_w, label_h);
            if !rect_overlaps_any(cand, nodes, placed_labels) {
                return Point::new(cand.min_x, cand.min_y);
            }
        }
    }

    // Guaranteed obstacle-free fallback: stack below the lowest obstacle at the anchor X.
    let mut max_y = (best_a.y + best_b.y) * 0.5;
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

fn rect_overlaps_any(cand: Rect, nodes: &[NodePlacement], placed_labels: &[Rect]) -> bool {
    for n in nodes {
        let nr = Rect::from_xywh(n.x, n.y, n.width, n.height);
        if rects_overlap(cand, nr) {
            return true;
        }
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
pub(super) fn simplify_orthogonal(points: Vec<Point>) -> Vec<Point> {
    let mut dedup: Vec<Point> = Vec::with_capacity(points.len());
    for pt in points {
        if let Some(&last) = dedup.last() {
            if abs_f32(last.x - pt.x) < EPS && abs_f32(last.y - pt.y) < EPS {
                continue;
            }
        }
        dedup.push(pt);
    }

    if dedup.len() <= 2 {
        return dedup;
    }

    let mut out: Vec<Point> = Vec::with_capacity(dedup.len());
    out.push(dedup[0]);
    for i in 1..(dedup.len() - 1) {
        let a = *out.last().unwrap();
        let b = dedup[i];
        let c = dedup[i + 1];
        let same_x = abs_f32(a.x - b.x) < EPS && abs_f32(b.x - c.x) < EPS;
        let same_y = abs_f32(a.y - b.y) < EPS && abs_f32(b.y - c.y) < EPS;
        if !(same_x || same_y) {
            out.push(b);
        }
    }
    out.push(*dedup.last().unwrap());
    out
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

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
