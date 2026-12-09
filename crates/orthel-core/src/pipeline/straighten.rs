//! Remove unnecessary turns from the winning unconstrained DAG drawing. In the
//! working frame x runs across ranks. Attachment slots remain on the same face;
//! every unchanged edge keeps its world-space polyline, even if its node slides.
#![allow(clippy::float_cmp)] // A replacement must be exactly orthogonal.
use crate::geom::math::{abs_f32, clamp_f32};
use crate::model::{Graph, LayoutOptions, LayoutResult, Point, PortConstraint};
use alloc::{vec, vec::Vec};

#[derive(Clone, Copy)]
struct Box2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Box2 {
    fn hits(self, a: Point, b: Point, pad: f32) -> bool {
        a.x.max(b.x) > self.x - pad
            && a.x.min(b.x) < self.x + self.w + pad
            && a.y.max(b.y) > self.y - pad
            && a.y.min(b.y) < self.y + self.h + pad
    }
}

#[derive(Default, Clone, Copy)]
struct Ink {
    strict: usize,
    visible: usize,
    resolved: usize,
    contacts: usize,
    shared: f32,
    close: f32,
}

impl Ink {
    fn pair(&mut self, a: Point, b: Point, c: Point, d: Point, spacing: f32) {
        let horizontal = a.y == b.y;
        if horizontal == (c.y == d.y) {
            let (a0, a1, b0, b1, gap) = if horizontal {
                (a.x, b.x, c.x, d.x, abs_f32(a.y - c.y))
            } else {
                (a.y, b.y, c.y, d.y, abs_f32(a.x - c.x))
            };
            if gap < spacing {
                let span = (a0.max(a1).min(b0.max(b1)) - a0.min(a1).max(b0.min(b1))).max(0.);
                self.close += span;
                if gap < 0.01 {
                    self.shared += span;
                }
            }
        } else {
            let (a, b, c, d) = if horizontal {
                (a, b, c, d)
            } else {
                (c, d, a, b)
            };
            let inside = (c.x - a.x.min(b.x))
                .min(a.x.max(b.x) - c.x)
                .min(a.y - c.y.min(d.y))
                .min(c.y.max(d.y) - a.y);
            self.strict += usize::from(inside > 0.);
            self.visible += usize::from(inside > 0.25);
            self.resolved += usize::from(inside > 0.001);
            self.contacts += usize::from(inside >= -0.01);
        }
    }
    fn within(self, other: Self) -> bool {
        self.strict <= other.strict
            && self.visible <= other.visible
            && self.resolved <= other.resolved
            && self.contacts <= other.contacts
            && self.shared <= other.shared + 0.001
            && self.close <= other.close + 0.001
    }
}

#[derive(Clone, Copy)]
struct Slot {
    left: f32,
    right: f32,
    inset: f32,
    w: f32,
    origin: f32,
    lo: f32,
    hi: f32,
}
impl Slot {
    fn place(self, x: f32) -> f32 {
        clamp_f32(
            clamp_f32(self.origin, x - (self.w - self.inset), x - self.inset),
            self.left,
            self.right,
        )
    }
}

struct Drawing<'a> {
    graph: &'a Graph,
    boxes: Vec<Box2>,
    edges: Vec<Vec<Point>>,
    incident: Vec<Vec<(usize, bool)>>,
    min: f32,
    max: f32,
    spacing: f32,
    wire_gap: f32,
}

impl Drawing<'_> {
    // Intersect room between neighboring boxes with space needed to retain
    // every other incident anchor. Also respect the order and pitch on this face.
    fn slot(&self, edge: usize, node: usize, target: bool) -> Slot {
        let rect = self.boxes[node];
        let mut left = self.min;
        let mut right = (self.max - rect.w).max(rect.x);
        for (idx, &other) in self.boxes.iter().enumerate() {
            if idx == node || other.y >= rect.y + rect.h || other.y + other.h <= rect.y {
                continue;
            }
            if other.x < rect.x {
                left = left.max((other.x + other.w + self.spacing).min(rect.x));
            } else {
                right = right.min((other.x - self.spacing - rect.w).max(rect.x));
            }
        }
        let incident = &self.incident[node];
        let count = incident
            .iter()
            .filter(|(_, at_end)| *at_end == target)
            .count();
        let gap = (self.wire_gap * 0.5)
            .max(6.)
            .min(rect.w * 0.84 / count as f32);
        let inset = rect.w * 0.08;
        let anchor = |index: usize, end: bool| {
            let pts = &self.edges[index];
            pts[if end { pts.len() - 1 } else { 0 }].x
        };
        let current = anchor(edge, target);
        let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
        for &(index, end) in incident {
            if index == edge {
                continue;
            }
            let slot_x = anchor(index, end);
            left = left.max((slot_x - (rect.w - inset)).min(rect.x));
            right = right.min((slot_x - inset).max(rect.x));
            if end == target {
                if slot_x < current {
                    lo = lo.max((slot_x + gap).min(current));
                } else {
                    hi = hi.min((slot_x - gap).max(current));
                }
            }
        }
        Slot {
            left,
            right,
            inset,
            w: rect.w,
            origin: rect.x,
            lo: lo.max(left + inset),
            hi: hi.min(right + (rect.w - inset)),
        }
    }
    fn ink(&self, id: usize, pts: &[Point]) -> Ink {
        let mut ink = Ink::default();
        let spacing = clamp_f32(self.wire_gap, 1., 6.);
        for (i, line) in self.edges.iter().enumerate() {
            if i == id {
                continue;
            }
            for p in pts.windows(2) {
                for q in line.windows(2) {
                    ink.pair(p[0], p[1], q[0], q[1], spacing);
                }
            }
        }
        ink
    }
    fn move_clear(&self, id: usize, node: usize, x: f32) -> bool {
        let mut b = self.boxes[node];
        if x == b.x {
            return true;
        }
        b.x = x;
        for (i, line) in self.edges.iter().enumerate() {
            if i == id {
                continue;
            }
            let e = &self.graph.edges[i];
            let pad = if e.source_node as usize == node || e.target_node as usize == node {
                0.
            } else {
                clamp_f32(self.wire_gap, 0., 4.)
            };
            if line.windows(2).any(|p| b.hits(p[0], p[1], pad)) {
                return false;
            }
        }
        true
    }
    fn accept(&mut self, id: usize, pts: Vec<Point>, sx: f32, tx: f32, old: Ink) -> bool {
        let e = &self.graph.edges[id];
        let (src, tgt) = (e.source_node as usize, e.target_node as usize);
        for (i, mut b) in self.boxes.iter().copied().enumerate() {
            let pad = if i == src {
                b.x = sx;
                0.
            } else if i == tgt {
                b.x = tx;
                0.
            } else {
                clamp_f32(self.wire_gap, 0., 4.)
            };
            if pts.windows(2).any(|p| b.hits(p[0], p[1], pad)) {
                return false;
            }
        }
        if !self.move_clear(id, src, sx)
            || !self.move_clear(id, tgt, tx)
            || !self.ink(id, &pts).within(old)
        {
            return false;
        }
        self.boxes[src].x = sx;
        self.boxes[tgt].x = tx;
        self.edges[id] = pts;
        true
    }
    /// Use a side face only at an explicitly free node. Keep the opposite
    /// terminal on the primary face and reject longer paths or occupied sockets.
    fn side_elbow(&mut self, id: usize, at_target: bool) {
        let edge = &self.graph.edges[id];
        let (src, dst) = (edge.source_node as usize, edge.target_node as usize);
        let line = &self.edges[id];
        let node = if at_target { dst } else { src };
        if self.graph.nodes[node].port_constraint != PortConstraint::Free || line.len() < 4 {
            return;
        }
        let fixed = line[if at_target { 0 } else { line.len() - 1 }];
        let rect = self.boxes[node];
        let side_x = if fixed.x < rect.x {
            rect.x
        } else if fixed.x > rect.x + rect.w {
            rect.x + rect.w
        } else {
            return;
        };
        let original = line
            .windows(2)
            .map(|point| abs_f32(point[0].x - point[1].x) + abs_f32(point[0].y - point[1].y))
            .sum::<f32>();
        let occupied: Vec<_> = self.incident[node]
            .iter()
            .filter_map(|&(i, target)| {
                if i == id {
                    return None;
                }
                let point = if target {
                    self.edges[i].last()?
                } else {
                    self.edges[i].first()?
                };
                (point.x == side_x).then_some(point.y)
            })
            .collect();
        let old = self.ink(id, line);
        let leading = if fixed.y < rect.y { 0.12 } else { 0.88 };
        for ratio in [0.5, leading, 1. - leading, 0.25, 0.75] {
            let level = rect.y + rect.h * ratio;
            if abs_f32(level - fixed.y) + abs_f32(side_x - fixed.x) > original
                || occupied
                    .iter()
                    .any(|&point| abs_f32(point - level) < self.wire_gap.max(6.))
            {
                continue;
            }
            if self.accept(
                id,
                if at_target {
                    vec![fixed, Point::new(fixed.x, level), Point::new(side_x, level)]
                } else {
                    vec![Point::new(side_x, level), Point::new(fixed.x, level), fixed]
                },
                self.boxes[src].x,
                self.boxes[dst].x,
                old,
            ) {
                break;
            }
        }
    }
    fn straighten(&mut self, id: usize) -> bool {
        let route = &self.edges[id];
        if !(4..=24).contains(&route.len()) {
            return false;
        }
        let edge = &self.graph.edges[id];
        let (src, tgt) = (edge.source_node as usize, edge.target_node as usize);
        let start = route[0];
        let finish = route[route.len() - 1];
        // Only modify alternating forward routes with both termini normal to their faces.
        if route.len() % 2 != 0
            || !route.windows(2).enumerate().all(|(i, p)| {
                if i % 2 == 0 {
                    p[0].x == p[1].x
                        && ((p[1].y > p[0].y) == (finish.y > start.y))
                        && p[1].y != p[0].y
                } else {
                    p[0].y == p[1].y && p[0].x != p[1].x
                }
            })
        {
            return false;
        }
        let source_slot = self.slot(id, src, false);
        let target_slot = self.slot(id, tgt, true);
        let (lo, hi) = (
            source_slot.lo.max(target_slot.lo),
            source_slot.hi.min(target_slot.hi),
        );
        if lo > hi && route.len() == 4 {
            return false;
        }
        let before = self.ink(id, route);
        if lo <= hi {
            // Prefer start straight line requiring the least total movement of boxes.
            let middle = (start.x + finish.x) * 0.5;
            let mut xs = [
                clamp_f32(middle, lo, hi),
                clamp_f32(start.x, lo, hi),
                clamp_f32(finish.x, lo, hi),
                lo,
                hi,
                (lo + hi) * 0.5,
            ];
            let cost = |v: f32| {
                abs_f32(source_slot.place(v) - source_slot.origin)
                    + abs_f32(target_slot.place(v) - target_slot.origin)
            };
            for i in 1..xs.len() {
                let mut j = i;
                while j > 0 && cost(xs[j]) < cost(xs[j - 1]) {
                    xs.swap(j, j - 1);
                    j -= 1;
                }
            }
            let mut prior = None;
            for x in xs {
                if prior == Some(x) {
                    continue;
                }
                prior = Some(x);
                if self.accept(
                    id,
                    vec![Point::new(x, start.y), Point::new(x, finish.y)],
                    source_slot.place(x),
                    target_slot.place(x),
                    before,
                ) {
                    return true;
                }
            }
        }
        let path = self.edges[id].clone();
        let last = path.len() - 1;
        if last < 5 {
            return false;
        }
        // Peel one or more terminal steps by extending an interior trunk to start face.
        for k in (2..last).step_by(2).rev() {
            for end in [false, true] {
                let (slot, x) = if end {
                    (target_slot, path[last - k].x)
                } else {
                    (source_slot, path[k].x)
                };
                if x < slot.lo || x > slot.hi {
                    continue;
                }
                let (candidate, sx, tx) = if end {
                    let mut p = path[..last - k].to_vec();
                    p.push(Point::new(x, finish.y));
                    (p, source_slot.origin, target_slot.place(x))
                } else {
                    let mut p = vec![Point::new(x, start.y)];
                    p.extend_from_slice(&path[k + 1..]);
                    (p, source_slot.place(x), target_slot.origin)
                };
                if self.accept(id, candidate, sx, tx, before) {
                    return true;
                }
            }
        }
        // Replace start staircase with one cross-rank run on an existing channel.
        for removed in (1..(last / 2)).rev() {
            for start in (0..=last - 3 - 2 * removed).step_by(2) {
                let end = start + 3 + 2 * removed;
                for k in (start + 1..end).step_by(2) {
                    let (u, v) = (path[start], path[end]);
                    let mut p = path[..=start].to_vec();
                    if u.x != v.x {
                        p.push(Point::new(u.x, path[k].y));
                        p.push(Point::new(v.x, path[k].y));
                    }
                    p.extend_from_slice(&path[end..]);
                    if self.accept(id, p, source_slot.origin, target_slot.origin, before) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// A different global placement can introduce a shared track even if its
/// crossing count is lower. Apply the same overlap/contact rules as for edits.
pub(super) fn no_more_crowded(new: &LayoutResult, old: &LayoutResult, spacing: f32) -> bool {
    let measure = |r: &LayoutResult| {
        let mut score = Ink::default();
        for (i, e) in r.edges.iter().enumerate() {
            for f in &r.edges[..i] {
                for p in e.points.windows(2) {
                    for q in f.points.windows(2) {
                        score.pair(p[0], p[1], q[0], q[1], clamp_f32(spacing, 1., 6.));
                    }
                }
            }
        }
        score
    };
    measure(new).within(measure(old))
}

pub(super) fn reduce(graph: &Graph, o: &LayoutOptions, r: &mut LayoutResult) {
    if r.edges.iter().map(|e| e.points.len()).sum::<usize>() > 1600 {
        return;
    }
    let swap = o.direction.is_horizontal();
    let point = |p: Point| if swap { Point::new(p.y, p.x) } else { p };
    let boxes: Vec<_> = r
        .nodes
        .iter()
        .map(|n| {
            if swap {
                Box2 {
                    x: n.y,
                    y: n.x,
                    w: n.height,
                    h: n.width,
                }
            } else {
                Box2 {
                    x: n.x,
                    y: n.y,
                    w: n.width,
                    h: n.height,
                }
            }
        })
        .collect();
    let min = boxes.iter().map(|b| b.x).fold(f32::INFINITY, f32::min);
    let max = boxes
        .iter()
        .map(|b| b.x + b.w)
        .fold(f32::NEG_INFINITY, f32::max);
    let mut incident = vec![Vec::new(); boxes.len()];
    for (i, e) in graph.edges.iter().enumerate() {
        incident[e.source_node as usize].push((i, false));
        incident[e.target_node as usize].push((i, true));
    }
    let mut d = Drawing {
        graph,
        boxes,
        edges: r
            .edges
            .iter()
            .map(|e| e.points.iter().copied().map(point).collect())
            .collect(),
        incident,
        min,
        max,
        spacing: o.node_spacing,
        wire_gap: o.edge_spacing,
    };
    for _ in 0..2 {
        let mut changed = false;
        for i in 0..d.edges.len() {
            changed |= d.straighten(i);
        }
        if !changed {
            break;
        }
    }
    for i in 0..d.edges.len() {
        d.side_elbow(i, true);
        d.side_elbow(i, false);
    }
    for (n, b) in r.nodes.iter_mut().zip(d.boxes) {
        if swap {
            n.y = b.x;
        } else {
            n.x = b.x;
        }
    }
    for (e, line) in r.edges.iter_mut().zip(d.edges) {
        e.points = line.into_iter().map(point).collect();
    }
}
