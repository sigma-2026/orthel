import type { EdgeRoute, Point } from "./types.js";

/**
 * Convert an orthogonal polyline into an SVG `<path d="...">` string with
 * optional quadratic-Bezier rounded corners (`cornerRadius > 0`).
 */
export function pointsToSvgPath(points: readonly Point[], cornerRadius = 8): string {
  if (points.length === 0) return "";
  const first = points[0]!;
  if (points.length === 1) return `M ${fmt(first.x)} ${fmt(first.y)}`;
  if (points.length === 2 || cornerRadius <= 0) {
    return points.map((p, i) => `${i === 0 ? "M" : "L"} ${fmt(p.x)} ${fmt(p.y)}`).join(" ");
  }

  const cmds: string[] = [`M ${fmt(first.x)} ${fmt(first.y)}`];

  for (let i = 1; i < points.length - 1; i++) {
    const prev = points[i - 1]!;
    const cur = points[i]!;
    const next = points[i + 1]!;

    const dx1 = cur.x - prev.x;
    const dy1 = cur.y - prev.y;
    const len1 = Math.hypot(dx1, dy1);

    const dx2 = next.x - cur.x;
    const dy2 = next.y - cur.y;
    const len2 = Math.hypot(dx2, dy2);

    if (len1 < 1e-3 || len2 < 1e-3) {
      cmds.push(`L ${fmt(cur.x)} ${fmt(cur.y)}`);
      continue;
    }

    const r = Math.min(cornerRadius, len1 * 0.5, len2 * 0.5);
    const inX = cur.x - (dx1 / len1) * r;
    const inY = cur.y - (dy1 / len1) * r;
    const outX = cur.x + (dx2 / len2) * r;
    const outY = cur.y + (dy2 / len2) * r;

    cmds.push(`L ${fmt(inX)} ${fmt(inY)}`);
    cmds.push(`Q ${fmt(cur.x)} ${fmt(cur.y)} ${fmt(outX)} ${fmt(outY)}`);
  }

  const last = points[points.length - 1]!;
  cmds.push(`L ${fmt(last.x)} ${fmt(last.y)}`);
  return cmds.join(" ");
}

/**
 * Convert a polyline into a smooth cubic-Bezier Catmull-Rom spline SVG `<path d="...">` string.
 *
 * `tension` controls curve tightness in `[0, 1]` (default `0.5`, where `0` yields straight
 * segments and `0.5` yields classic centripetal-like Catmull-Rom smoothness).
 */
export function pointsToSplineSvgPath(points: readonly Point[], tension = 0.5): string {
  if (points.length === 0) return "";
  const first = points[0]!;
  if (points.length === 1) return `M ${fmt(first.x)} ${fmt(first.y)}`;
  if (points.length === 2) {
    const second = points[1]!;
    return `M ${fmt(first.x)} ${fmt(first.y)} L ${fmt(second.x)} ${fmt(second.y)}`;
  }

  const t = Math.max(0, Math.min(1, Number.isFinite(tension) ? tension : 0.5));
  if (t <= 1e-6) {
    return points.map((p, i) => `${i === 0 ? "M" : "L"} ${fmt(p.x)} ${fmt(p.y)}`).join(" ");
  }

  const cmds: string[] = [`M ${fmt(first.x)} ${fmt(first.y)}`];
  const n = points.length;
  for (let i = 0; i < n - 1; i++) {
    const p0 = points[Math.max(0, i - 1)]!;
    const p1 = points[i]!;
    const p2 = points[i + 1]!;
    const p3 = points[Math.min(n - 1, i + 2)]!;

    const cp1x = p1.x + ((p2.x - p0.x) * t) / 3;
    const cp1y = p1.y + ((p2.y - p0.y) * t) / 3;
    const cp2x = p2.x - ((p3.x - p1.x) * t) / 3;
    const cp2y = p2.y - ((p3.y - p1.y) * t) / 3;

    cmds.push(
      `C ${fmt(cp1x)} ${fmt(cp1y)} ${fmt(cp2x)} ${fmt(cp2y)} ${fmt(p2.x)} ${fmt(p2.y)}`,
    );
  }
  return cmds.join(" ");
}

/**
 * Detect shared orthogonal branch/merge junction points across a collection of routes.
 *
 * A coordinate is reported as a junction point whenever two or more orthogonal polylines
 * meet there with at least 3 distinct cardinal directions (T-junction or 4-way branch/merge).
 */
export function extractJunctionPoints(
  routes: ReadonlyArray<Pick<EdgeRoute, "points"> | readonly Point[]>,
): Point[] {
  type Seg = { x1: number; y1: number; x2: number; y2: number; horiz: boolean };
  const dirsByKey = new Map<string, { x: number; y: number; dirs: Set<number> }>();
  const segments: Seg[] = [];

  const q = (v: number) => Math.round(v * 2) / 2;
  const keyOf = (x: number, y: number) => `${q(x)},${q(y)}`;
  const addDir = (x: number, y: number, dir: number) => {
    const qx = q(x);
    const qy = q(y);
    const k = `${qx},${qy}`;
    let entry = dirsByKey.get(k);
    if (!entry) {
      entry = { x: qx, y: qy, dirs: new Set<number>() };
      dirsByKey.set(k, entry);
    }
    entry.dirs.add(dir);
  };

  for (const item of routes) {
    const pts = Array.isArray(item) ? item : (item as Pick<EdgeRoute, "points">).points;
    if (!pts || pts.length < 2) continue;
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i]!;
      const b = pts[i + 1]!;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      if (Math.abs(dx) < 1e-3 && Math.abs(dy) < 1e-3) continue;
      if (Math.abs(dy) <= 1e-2) {
        const dirAB = dx > 0 ? 1 : 3; // 1=E, 3=W
        const dirBA = dx > 0 ? 3 : 1;
        addDir(a.x, a.y, dirAB);
        addDir(b.x, b.y, dirBA);
        segments.push({
          x1: Math.min(a.x, b.x),
          y1: a.y,
          x2: Math.max(a.x, b.x),
          y2: a.y,
          horiz: true,
        });
      } else if (Math.abs(dx) <= 1e-2) {
        const dirAB = dy > 0 ? 2 : 0; // 2=S, 0=N
        const dirBA = dy > 0 ? 0 : 2;
        addDir(a.x, a.y, dirAB);
        addDir(b.x, b.y, dirBA);
        segments.push({
          x1: a.x,
          y1: Math.min(a.y, b.y),
          x2: a.x,
          y2: Math.max(a.y, b.y),
          horiz: false,
        });
      }
    }
  }

  // Also detect T-junctions where a vertex lies strictly in the interior of another segment.
  const EPS = 0.5;
  for (const entry of dirsByKey.values()) {
    for (const seg of segments) {
      if (seg.horiz) {
        if (
          Math.abs(entry.y - seg.y1) <= EPS &&
          entry.x > seg.x1 + EPS &&
          entry.x < seg.x2 - EPS
        ) {
          entry.dirs.add(1);
          entry.dirs.add(3);
        }
      } else if (
        Math.abs(entry.x - seg.x1) <= EPS &&
        entry.y > seg.y1 + EPS &&
        entry.y < seg.y2 - EPS
      ) {
        entry.dirs.add(0);
        entry.dirs.add(2);
      }
    }
  }

  const out: Point[] = [];
  const seen = new Set<string>();
  for (const entry of dirsByKey.values()) {
    if (entry.dirs.size >= 3) {
      const k = keyOf(entry.x, entry.y);
      if (!seen.has(k)) {
        seen.add(k);
        out.push({ x: entry.x, y: entry.y });
      }
    }
  }
  out.sort((a, b) => a.x - b.x || a.y - b.y);
  return out;
}

/**
 * Format an orthogonal polyline as an SVG `<polyline points="...">` attribute.
 */
export function pointsToPolylineAttr(points: readonly Point[]): string {
  return points.map((p) => `${fmt(p.x)},${fmt(p.y)}`).join(" ");
}

/**
 * Compute the exact arc-length midpoint of a polyline (ideal for edge label placement).
 */
export function edgeMidpoint(points: readonly Point[]): Point {
  if (points.length === 0) return { x: 0, y: 0 };
  if (points.length === 1) return { x: points[0]!.x, y: points[0]!.y };

  let total = 0;
  const lengths: number[] = [];
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i]!;
    const b = points[i + 1]!;
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    lengths.push(len);
    total += len;
  }

  if (total < 1e-6) {
    return { x: points[0]!.x, y: points[0]!.y };
  }

  const half = total * 0.5;
  let acc = 0;
  for (let i = 0; i < lengths.length; i++) {
    const len = lengths[i]!;
    if (acc + len >= half) {
      const t = len > 1e-6 ? (half - acc) / len : 0;
      const a = points[i]!;
      const b = points[i + 1]!;
      return {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
      };
    }
    acc += len;
  }

  const last = points[points.length - 1]!;
  return { x: last.x, y: last.y };
}

/** Supported geometric node contours for shape-aware edge clipping. */
export type NodeShape = "rect" | "diamond" | "ellipse" | "pill";

/** Axis-aligned bounding box of a node (`x`, `y`, `width`, `height`). */
export interface NodeBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Clip an edge polyline endpoint (`"source"` or `"target"`) to the exact geometric boundary
 * of a non-rectangular node shape (`"rect"` | `"diamond"` | `"ellipse"` | `"pill"`).
 *
 * When a layout engine routes to a node's rectangular bounding box, endpoints near the corners
 * of a diamond, ellipse, or pill can float outside the visible shape. `clipEdgeToShape()`
 * casts the terminal segment ray against the true contour and returns a new polyline whose
 * endpoint sits cleanly on the shape boundary.
 */
export function clipEdgeToShape(
  points: readonly Point[],
  shape: NodeShape,
  box: NodeBox,
  end: "source" | "target" = "target",
): Point[] {
  const out = points.map((p) => ({ x: p.x, y: p.y }));
  if (out.length < 2 || box.width <= 0 || box.height <= 0 || shape === "rect") {
    return out;
  }

  const endIdx = end === "target" ? out.length - 1 : 0;
  const prevIdx = end === "target" ? out.length - 2 : 1;
  const pEnd = out[endIdx]!;
  const pPrev = out[prevIdx]!;
  const dx = pEnd.x - pPrev.x;
  const dy = pEnd.y - pPrev.y;
  const len = Math.hypot(dx, dy);
  if (len < 1e-6) return out;

  const ux = dx / len;
  const uy = dy / len;
  const hit = intersectRayWithShape(pPrev.x, pPrev.y, ux, uy, shape, box);
  if (hit) {
    out[endIdx] = hit;
  }
  return out;
}

function intersectRayWithShape(
  ox: number,
  oy: number,
  ux: number,
  uy: number,
  shape: NodeShape,
  box: NodeBox,
): Point | null {
  const cx = box.x + box.width * 0.5;
  const cy = box.y + box.height * 0.5;
  const rx = box.width * 0.5;
  const ry = box.height * 0.5;
  let bestT = Number.POSITIVE_INFINITY;

  const acceptT = (t: number) => {
    if (Number.isFinite(t) && t >= 0 && t < bestT) bestT = t;
  };

  if (shape === "diamond") {
    const verts: readonly [number, number][] = [
      [cx, box.y],
      [box.x + box.width, cy],
      [cx, box.y + box.height],
      [box.x, cy],
    ];
    for (let i = 0; i < 4; i++) {
      const [ax, ay] = verts[i]!;
      const [bx, by] = verts[(i + 1) % 4]!;
      const t = raySegmentIntersect(ox, oy, ux, uy, ax, ay, bx, by);
      if (t !== null) acceptT(t);
    }
  } else if (shape === "ellipse") {
    const lx = (ox - cx) / rx;
    const ly = (oy - cy) / ry;
    const dx = ux / rx;
    const dy = uy / ry;
    const a = dx * dx + dy * dy;
    const b = 2 * (lx * dx + ly * dy);
    const c = lx * lx + ly * ly - 1;
    const disc = b * b - 4 * a * c;
    if (disc >= 0 && a > 1e-12) {
      const sq = Math.sqrt(disc);
      acceptT((-b - sq) / (2 * a));
      acceptT((-b + sq) / (2 * a));
    }
  } else if (shape === "pill") {
    const horizontal = box.width >= box.height;
    const r = Math.min(rx, ry);
    if (horizontal) {
      const leftCx = box.x + r;
      const rightCx = box.x + box.width - r;
      const tTop = raySegmentIntersect(ox, oy, ux, uy, leftCx, box.y, rightCx, box.y);
      const tBot = raySegmentIntersect(
        ox,
        oy,
        ux,
        uy,
        leftCx,
        box.y + box.height,
        rightCx,
        box.y + box.height,
      );
      if (tTop !== null) acceptT(tTop);
      if (tBot !== null) acceptT(tBot);
      for (const t of rayCircleIntersect(ox, oy, ux, uy, leftCx, cy, r)) {
        if (ox + ux * t <= leftCx + 1e-4) acceptT(t);
      }
      for (const t of rayCircleIntersect(ox, oy, ux, uy, rightCx, cy, r)) {
        if (ox + ux * t >= rightCx - 1e-4) acceptT(t);
      }
    } else {
      const topCy = box.y + r;
      const botCy = box.y + box.height - r;
      const tLeft = raySegmentIntersect(ox, oy, ux, uy, box.x, topCy, box.x, botCy);
      const tRight = raySegmentIntersect(
        ox,
        oy,
        ux,
        uy,
        box.x + box.width,
        topCy,
        box.x + box.width,
        botCy,
      );
      if (tLeft !== null) acceptT(tLeft);
      if (tRight !== null) acceptT(tRight);
      for (const t of rayCircleIntersect(ox, oy, ux, uy, cx, topCy, r)) {
        if (oy + uy * t <= topCy + 1e-4) acceptT(t);
      }
      for (const t of rayCircleIntersect(ox, oy, ux, uy, cx, botCy, r)) {
        if (oy + uy * t >= botCy - 1e-4) acceptT(t);
      }
    }
  }

  if (!Number.isFinite(bestT)) return null;
  return { x: ox + ux * bestT, y: oy + uy * bestT };
}

function raySegmentIntersect(
  ox: number,
  oy: number,
  ux: number,
  uy: number,
  ax: number,
  ay: number,
  bx: number,
  by: number,
): number | null {
  const sx = bx - ax;
  const sy = by - ay;
  const denom = ux * sy - uy * sx;
  if (Math.abs(denom) < 1e-9) return null;
  const qpx = ax - ox;
  const qpy = ay - oy;
  const t = (qpx * sy - qpy * sx) / denom;
  const u = (qpx * uy - qpy * ux) / denom;
  if (t >= 0 && u >= -1e-6 && u <= 1 + 1e-6) return t;
  return null;
}

function rayCircleIntersect(
  ox: number,
  oy: number,
  ux: number,
  uy: number,
  cx: number,
  cy: number,
  r: number,
): number[] {
  const lx = ox - cx;
  const ly = oy - cy;
  const b = 2 * (lx * ux + ly * uy);
  const c = lx * lx + ly * ly - r * r;
  const disc = b * b - 4 * c;
  if (disc < 0) return [];
  const sq = Math.sqrt(disc);
  return [(-b - sq) * 0.5, (-b + sq) * 0.5];
}

/** Visual style for orthogonal edge crossing bridges (`insertEdgeBridges`). */
export type EdgeBridgeStyle = "arc" | "gap";

/** Tuning options for `insertEdgeBridges()`. */
export interface EdgeBridgeOptions {
  /** Semicircle hop radius (or half-gap width) in px. Default: `5`. */
  radius?: number;
  /** Bridge style: `"arc"` (semicircular line jump) or `"gap"` (clean break). Default: `"arc"`. */
  style?: EdgeBridgeStyle;
  /** Rounded corner radius at orthogonal bends in px. Default: `8`. */
  cornerRadius?: number;
}

/**
 * Render orthogonal polylines into SVG `<path d="...">` strings with automatic
 * line-jump bridges (semicircular arcs or clean gaps) wherever horizontal segments
 * cross vertical segments of other edges.
 *
 * Strictly excludes shared endpoints and T-junctions so branching buses remain intact.
 */
export function insertEdgeBridges(
  routes: ReadonlyArray<Pick<EdgeRoute, "points"> | readonly Point[]>,
  options: EdgeBridgeOptions = {},
): string[] {
  const radius = Math.max(1, options.radius ?? 5);
  const style: EdgeBridgeStyle = options.style ?? "arc";
  const cornerRadius = Math.max(0, options.cornerRadius ?? 8);
  const EPS = 1e-2;
  const CLEAR = radius + 2;

  const polylines: ReadonlyArray<readonly Point[]> = routes.map((item) =>
    Array.isArray(item) ? item : (item as Pick<EdgeRoute, "points">).points,
  );

  interface VSeg {
    routeIdx: number;
    x: number;
    y0: number;
    y1: number;
  }
  const verticalSegs: VSeg[] = [];
  for (let r = 0; r < polylines.length; r++) {
    const pts = polylines[r]!;
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i]!;
      const b = pts[i + 1]!;
      if (Math.abs(a.x - b.x) <= EPS && Math.abs(b.y - a.y) > EPS) {
        verticalSegs.push({
          routeIdx: r,
          x: (a.x + b.x) * 0.5,
          y0: Math.min(a.y, b.y),
          y1: Math.max(a.y, b.y),
        });
      }
    }
  }

  return polylines.map((pts, routeIdx) => {
    if (pts.length === 0) return "";
    if (pts.length === 1) return `M ${fmt(pts[0]!.x)} ${fmt(pts[0]!.y)}`;

    const n = pts.length;
    const cornerR = new Float64Array(n);
    if (cornerRadius > 0) {
      for (let i = 1; i < n - 1; i++) {
        const len1 = Math.hypot(pts[i]!.x - pts[i - 1]!.x, pts[i]!.y - pts[i - 1]!.y);
        const len2 = Math.hypot(pts[i + 1]!.x - pts[i]!.x, pts[i + 1]!.y - pts[i]!.y);
        if (len1 >= 1e-3 && len2 >= 1e-3) {
          cornerR[i] = Math.min(cornerRadius, len1 * 0.5, len2 * 0.5);
        }
      }
    }

    const cmds: string[] = [`M ${fmt(pts[0]!.x)} ${fmt(pts[0]!.y)}`];

    for (let i = 0; i < n - 1; i++) {
      const a = pts[i]!;
      const b = pts[i + 1]!;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const len = Math.hypot(dx, dy);
      if (len < 1e-3) continue;

      const trimStart = i > 0 ? cornerR[i]! : 0;
      const trimEnd = i + 1 < n - 1 ? cornerR[i + 1]! : 0;
      const ux = dx / len;
      const uy = dy / len;
      const sx = a.x + ux * trimStart;
      const sy = a.y + uy * trimStart;
      const ex = b.x - ux * trimEnd;
      const ey = b.y - uy * trimEnd;

      const isHoriz = Math.abs(dy) <= EPS && Math.abs(dx) > EPS;
      if (isHoriz && verticalSegs.length > 0) {
        const y = (a.y + b.y) * 0.5;
        const minX = Math.min(sx, ex);
        const maxX = Math.max(sx, ex);
        const crossings: number[] = [];

        for (let k = 0; k < verticalSegs.length; k++) {
          const v = verticalSegs[k]!;
          if (v.routeIdx === routeIdx) continue;
          if (
            v.x > minX + CLEAR &&
            v.x < maxX - CLEAR &&
            y > v.y0 + 1.0 &&
            y < v.y1 - 1.0
          ) {
            crossings.push(v.x);
          }
        }

        if (crossings.length > 0) {
          const dir = dx > 0 ? 1 : -1;
          crossings.sort((x1, x2) => (x1 - x2) * dir);

          const filtered: number[] = [];
          for (const cx of crossings) {
            if (
              filtered.length === 0 ||
              Math.abs(cx - filtered[filtered.length - 1]!) >= radius * 2 + 1
            ) {
              filtered.push(cx);
            }
          }

          for (const cx of filtered) {
            const preX = cx - dir * radius;
            const postX = cx + dir * radius;
            cmds.push(`L ${fmt(preX)} ${fmt(y)}`);
            if (style === "arc") {
              const sweep = dir > 0 ? 1 : 0;
              cmds.push(
                `A ${fmt(radius)} ${fmt(radius)} 0 0 ${sweep} ${fmt(postX)} ${fmt(y)}`,
              );
            } else {
              cmds.push(`M ${fmt(postX)} ${fmt(y)}`);
            }
          }
        }
      }

      cmds.push(`L ${fmt(ex)} ${fmt(ey)}`);

      if (i + 1 < n - 1 && cornerR[i + 1]! > 0) {
        const next = pts[i + 2]!;
        const ndx = next.x - b.x;
        const ndy = next.y - b.y;
        const nlen = Math.hypot(ndx, ndy);
        if (nlen >= 1e-3) {
          const r = cornerR[i + 1]!;
          const outX = b.x + (ndx / nlen) * r;
          const outY = b.y + (ndy / nlen) * r;
          cmds.push(`Q ${fmt(b.x)} ${fmt(b.y)} ${fmt(outX)} ${fmt(outY)}`);
        }
      }
    }

    return cmds.join(" ");
  });
}

function fmt(n: number): string {
  return Number.isInteger(n) ? String(n) : n.toFixed(2);
}
