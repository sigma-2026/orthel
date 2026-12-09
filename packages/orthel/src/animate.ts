import type {
  EdgeRoute,
  GroupBounds,
  NodePlacement,
  OrthelResult,
  Point,
  PortPlacement,
} from "./types.js";

/** Options for `interpolateLayout()`. */
export interface InterpolateLayoutOptions {
  /**
   * Optional easing function mapping raw progress `t` in `[0, 1]` to eased progress.
   * Default: cubic ease-out (`1 - (1 - t)^3`). Pass `(t) => t` for linear interpolation.
   */
  easing?: (t: number) => number;
}

/** Standard cubic ease-out curve for smooth UI layout transitions. */
export function easeOutCubic(t: number): number {
  const c = clamp01(t);
  const inv = 1 - c;
  return 1 - inv * inv * inv;
}

/**
 * Smoothly interpolate between two `OrthelResult` layouts at progress `t` in `[0, 1]`.
 *
 * Designed to pair with Orthel's Mental-Map incremental layout (`toPreviousLayout()`):
 * - Matching nodes, ports, and groups smoothly tween `(x, y, width, height)` by ID.
 * - Newly added items appear cleanly at their target coordinates.
 * - Edge polylines with differing vertex counts are arc-length resampled to a common
 *   vertex count so orthogonal bends morph smoothly at 60fps without snapping.
 */
export function interpolateLayout(
  prev: OrthelResult,
  next: OrthelResult,
  t: number,
  options: InterpolateLayoutOptions = {},
): OrthelResult {
  const rawT = clamp01(t);
  const alpha = options.easing ? options.easing(rawT) : easeOutCubic(rawT);
  if (rawT <= 0) return prev;
  if (rawT >= 1) return next;

  const prevNodes = new Map<number, NodePlacement>();
  for (const n of prev.nodes) prevNodes.set(n.id, n);

  const nodes: NodePlacement[] = next.nodes.map((n) => {
    const p = prevNodes.get(n.id);
    if (!p) return { ...n };
    return {
      ...n,
      x: lerp(p.x, n.x, alpha),
      y: lerp(p.y, n.y, alpha),
      width: lerp(p.width, n.width, alpha),
      height: lerp(p.height, n.height, alpha),
    };
  });

  const prevPorts = new Map<number, PortPlacement>();
  for (const p of prev.ports) prevPorts.set(p.id, p);

  const ports: PortPlacement[] = next.ports.map((p) => {
    const pp = prevPorts.get(p.id);
    if (!pp) return { ...p };
    return {
      ...p,
      x: lerp(pp.x, p.x, alpha),
      y: lerp(pp.y, p.y, alpha),
    };
  });

  const prevEdges = new Map<number, EdgeRoute>();
  for (const e of prev.edges) prevEdges.set(e.id, e);

  const edges: EdgeRoute[] = next.edges.map((e) => {
    const pe = prevEdges.get(e.id);
    if (!pe || pe.points.length === 0 || e.points.length === 0) {
      return {
        ...e,
        points: e.points.map((pt) => ({ x: pt.x, y: pt.y })),
        ...(e.labelPos ? { labelPos: { ...e.labelPos } } : {}),
      };
    }

    const points = interpolatePolyline(pe.points, e.points, alpha);
    const labelPos =
      e.labelPos && pe.labelPos
        ? {
            x: lerp(pe.labelPos.x, e.labelPos.x, alpha),
            y: lerp(pe.labelPos.y, e.labelPos.y, alpha),
          }
        : e.labelPos
          ? { ...e.labelPos }
          : undefined;

    return {
      ...e,
      points,
      ...(labelPos ? { labelPos } : {}),
    };
  });

  const prevGroups = new Map<number, GroupBounds>();
  for (const g of prev.groups) prevGroups.set(g.groupId, g);

  const groups: GroupBounds[] = next.groups.map((g) => {
    const pg = prevGroups.get(g.groupId);
    if (!pg) return { ...g };
    return {
      ...g,
      x: lerp(pg.x, g.x, alpha),
      y: lerp(pg.y, g.y, alpha),
      width: lerp(pg.width, g.width, alpha),
      height: lerp(pg.height, g.height, alpha),
    };
  });

  return {
    width: lerp(prev.width, next.width, alpha),
    height: lerp(prev.height, next.height, alpha),
    nodes,
    ports,
    edges,
    groups,
    metrics: next.metrics,
  };
}

/**
 * Interpolate between two polylines of potentially different vertex counts using
 * uniform arc-length resampling.
 */
export function interpolatePolyline(
  from: readonly Point[],
  to: readonly Point[],
  alpha: number,
): Point[] {
  if (from.length === 0) return to.map((p) => ({ x: p.x, y: p.y }));
  if (to.length === 0) return from.map((p) => ({ x: p.x, y: p.y }));

  if (from.length === to.length) {
    return from.map((p, i) => ({
      x: lerp(p.x, to[i]!.x, alpha),
      y: lerp(p.y, to[i]!.y, alpha),
    }));
  }

  const count = Math.max(from.length, to.length);
  const aPts = resamplePolyline(from, count);
  const bPts = resamplePolyline(to, count);
  const out: Point[] = new Array(count);
  for (let i = 0; i < count; i++) {
    out[i] = {
      x: lerp(aPts[i]!.x, bPts[i]!.x, alpha),
      y: lerp(aPts[i]!.y, bPts[i]!.y, alpha),
    };
  }
  return out;
}

function resamplePolyline(points: readonly Point[], count: number): Point[] {
  if (points.length === 1 || count <= 1) {
    return Array.from({ length: Math.max(1, count) }, () => ({
      x: points[0]!.x,
      y: points[0]!.y,
    }));
  }

  const cumLen: number[] = [0];
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1]!;
    const b = points[i]!;
    total += Math.hypot(b.x - a.x, b.y - a.y);
    cumLen.push(total);
  }

  if (total < 1e-6) {
    return Array.from({ length: count }, () => ({ x: points[0]!.x, y: points[0]!.y }));
  }

  const out: Point[] = new Array(count);
  out[0] = { x: points[0]!.x, y: points[0]!.y };
  out[count - 1] = { x: points[points.length - 1]!.x, y: points[points.length - 1]!.y };

  let seg = 0;
  for (let k = 1; k < count - 1; k++) {
    const targetDist = (k / (count - 1)) * total;
    while (seg + 1 < cumLen.length - 1 && cumLen[seg + 1]! < targetDist) {
      seg++;
    }
    const segStart = cumLen[seg]!;
    const segLen = cumLen[seg + 1]! - segStart;
    const localT = segLen > 1e-6 ? (targetDist - segStart) / segLen : 0;
    const p0 = points[seg]!;
    const p1 = points[seg + 1]!;
    out[k] = {
      x: lerp(p0.x, p1.x, localT),
      y: lerp(p0.y, p1.y, localT),
    };
  }
  return out;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function clamp01(t: number): number {
  if (!Number.isFinite(t) || t <= 0) return 0;
  if (t >= 1) return 1;
  return t;
}
