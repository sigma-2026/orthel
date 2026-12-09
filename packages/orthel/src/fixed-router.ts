import type { Point, PortSide } from "./types.js";

/** Fixed-position node obstacle rectangle for interactive canvas routing. */
export interface FixedNodeBox {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Container boundaries may be crossed by edges of their descendants. */
  permeable?: boolean;
}

/** Edge connection request between two fixed-position nodes. */
export interface FixedEdgeRequest {
  id: number;
  /** `id` of the source node in `nodes`. */
  sourceNode: number;
  /** `id` of the target node in `nodes`. */
  targetNode: number;
  /** Optional explicit world-space source anchor on the source node border. */
  sourcePort?: Point;
  /** Optional explicit world-space target anchor on the target node border. */
  targetPort?: Point;
  /** Optional preferred exit side (`"north" | "east" | "south" | "west"`). */
  sourceSide?: PortSide;
  /** Optional preferred entry side (`"north" | "east" | "south" | "west"`). */
  targetSide?: PortSide;
  /** Previous route for this edge only. Retain its legal interior corridor while dragging. */
  previousPoints?: readonly Point[];
}

/** Tuning parameters for `routeFixedNodes()`. */
export interface FixedRouterOptions {
  /** Preferred obstacle-channel and port-stub offset in px. Default: `16`. */
  margin?: number;
  /** Cost penalty per 90-degree bend (in equivalent px). Default: `48`. */
  bendPenalty?: number;
  /** Spacing applied when nudging parallel overlapping segments. Default: `10`. */
  segmentSpacing?: number;
  /** Soft penalty for reusing a grid segment already claimed by another edge. Default: `24`. */
  overlapPenalty?: number;
}

/** Routed orthogonal polyline for a fixed-node edge. */
export interface FixedEdgeRoute {
  id: number;
  points: Point[];
}

type Cardinal = "north" | "east" | "south" | "west";

interface ResolvedEndpoint {
  anchor: Point;
  stub: Point;
  side: Cardinal;
}

const EPS = 1e-3;

/**
 * Clean-room obstacle-avoiding orthogonal connector router for fixed-position nodes.
 *
 * Designed for 60fps interactive canvas dragging (React Flow, Excalidraw, whiteboard tools)
 * where nodes stay at user-dragged coordinates and only edges need to reroute cleanly
 * around node obstacles with bend minimization and parallel-segment nudging.
 */
export function routeFixedNodes(
  boxes: readonly FixedNodeBox[],
  edges: readonly FixedEdgeRequest[],
  options: FixedRouterOptions = {},
): FixedEdgeRoute[] {
  const nodes = boxes.filter((box) => !box.permeable);
  const margin = Math.max(4, options.margin ?? 16);
  const bendPenalty = Math.max(0, options.bendPenalty ?? 48);
  const segmentSpacing = Math.max(2, options.segmentSpacing ?? 10);
  const overlapPenalty = Math.max(0, options.overlapPenalty ?? 24);

  const nodeById = new Map<number, FixedNodeBox>();
  for (const n of boxes) nodeById.set(n.id, n);

  // Base visibility coordinates from obstacle margins + outer canvas corridor.
  const baseXs: number[] = [];
  const baseYs: number[] = [];
  let minX = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;

  for (const n of nodes) {
    const x0 = n.x - margin;
    const x1 = n.x + n.width + margin;
    const y0 = n.y - margin;
    const y1 = n.y + n.height + margin;
    baseXs.push(x0, x1);
    baseYs.push(y0, y1);
    if (x0 < minX) minX = x0;
    if (x1 > maxX) maxX = x1;
    if (y0 < minY) minY = y0;
    if (y1 > maxY) maxY = y1;
  }

  if (nodes.length > 0) {
    baseXs.push(minX - margin, maxX + margin);
    baseYs.push(minY - margin, maxY + margin);
  }

  const spatial = buildNodeSpatialIndex(nodes);
  const usedEdges = new Map<number, number>();
  const results: FixedEdgeRoute[] = [];
  const skipMidpoints = nodes.length > 32 && baseXs.length > 80;

  for (const edge of edges) {
    const src = nodeById.get(edge.sourceNode);
    const tgt = nodeById.get(edge.targetNode);
    if (!src || !tgt) {
      results.push({ id: edge.id, points: [] });
      continue;
    }

    const loop = src.id === tgt.id;
    const srcEp = resolveEndpoint(
      src,
      tgt,
      edge.sourcePort,
      edge.sourceSide ?? (loop && !edge.sourcePort ? "east" : undefined),
      margin,
    );
    const tgtEp = resolveEndpoint(
      tgt,
      src,
      edge.targetPort,
      edge.targetSide ?? (loop && !edge.targetPort ? "north" : undefined),
      margin,
    );

    const clear = (a: Point, b: Point) =>
      (a.x === b.x || a.y === b.y) && segmentClearOfAll(a.x, a.y, b.x, b.y, nodes, spatial);
    // A port can have a valid exit in a gap narrower than the preferred margin.
    // Halve only the obstructed stubs; never move the actual handle.
    for (const ep of [srcEp, tgtEp]) {
      for (let tries = 0; tries < 12 && !clear(ep.anchor, ep.stub); tries++) {
        ep.stub = { x: (ep.anchor.x + ep.stub.x) / 2, y: (ep.anchor.y + ep.stub.y) / 2 };
      }
    }
    let routed: Point[] | null = null;
    if (
      (srcEp.stub.x === tgtEp.stub.x || srcEp.stub.y === tgtEp.stub.y) &&
      clear(srcEp.stub, tgtEp.stub)
    ) {
      const direct = simplifyOrthogonal([srcEp.anchor, srcEp.stub, tgtEp.stub, tgtEp.anchor]);
      if (
        direct.length >= 2 &&
        exitsSide(srcEp, direct[1]!) &&
        exitsSide(tgtEp, direct[direct.length - 2]!)
      )
        routed = direct;
    }
    if (!routed && !loop && edge.previousPoints) {
      routed = repairRoute(edge.previousPoints, srcEp, tgtEp, clear, margin);
    }

    if (!routed && !loop && clear(srcEp.anchor, srcEp.stub) && clear(tgtEp.anchor, tgtEp.stub)) {
      routed = shortChannel(srcEp, tgtEp, clear, usedEdges);
    }

    if (!routed) {
      const xs = dedupeSorted(
        skipMidpoints
          ? [...baseXs, srcEp.stub.x, tgtEp.stub.x]
          : [...baseXs, srcEp.stub.x, tgtEp.stub.x, (srcEp.stub.x + tgtEp.stub.x) * 0.5],
      );
      const ys = dedupeSorted(
        skipMidpoints
          ? [...baseYs, srcEp.stub.y, tgtEp.stub.y]
          : [...baseYs, srcEp.stub.y, tgtEp.stub.y, (srcEp.stub.y + tgtEp.stub.y) * 0.5],
      );

      const path = astarOrthogonal(
        xs,
        ys,
        srcEp.stub,
        tgtEp.stub,
        srcEp.side,
        tgtEp.side,
        nodes,
        usedEdges,
        bendPenalty,
        overlapPenalty,
      );

      if (path) {
        routed = simplifyOrthogonal([srcEp.anchor, ...path, tgtEp.anchor]);
      } else {
        routed = []; // Blocked anchors / overlapping boxes can have no legal route.
      }
    }

    // When a self-loop uses the very same handle, draw a small loop outside it.
    if (
      loop &&
      srcEp.anchor.x === tgtEp.anchor.x &&
      srcEp.anchor.y === tgtEp.anchor.y &&
      srcEp.side === tgtEp.side
    ) {
      const { anchor, stub, side } = srcEp;
      const dx = side === "east" ? margin : side === "west" ? -margin : 0;
      const dy = side === "south" ? margin : side === "north" ? -margin : 0;
      routed = [
        anchor,
        stub,
        { x: stub.x + dx, y: stub.y + dy },
        { x: stub.x + dx - dy, y: stub.y + dy + dx },
        { x: stub.x - dy, y: stub.y + dx },
        { ...stub },
        { ...anchor },
      ];
    }
    const pathPoints = routed;
    if (
      !pathPoints.every((p, i) => {
        if (i === 0) return true;
        const q = pathPoints[i - 1]!;
        return (
          (p.x === q.x || p.y === q.y) && segmentClearOfAll(p.x, p.y, q.x, q.y, nodes, spatial)
        );
      })
    )
      routed = [];
    // Record used segments so subsequent edges prefer separate parallel channels.
    for (let i = 0; i < routed.length - 1; i++) {
      const a = routed[i]!;
      const b = routed[i + 1]!;
      const k = segHashKey(a.x, a.y, b.x, b.y);
      usedEdges.set(k, (usedEdges.get(k) ?? 0) + 1);
    }

    results.push({ id: edge.id, points: routed });
  }

  nudgeParallelSegments(results, nodes, spatial, segmentSpacing);
  return results;
}

function exitsSide(ep: ResolvedEndpoint, next: Point): boolean {
  const dx = next.x - ep.anchor.x,
    dy = next.y - ep.anchor.y;
  return ep.side === "east"
    ? dy === 0 && dx > 0
    : ep.side === "west"
      ? dy === 0 && dx < 0
      : ep.side === "north"
        ? dx === 0 && dy < 0
        : dx === 0 && dy > 0;
}

// An unobstructed Manhattan connection between stubs needs no visibility grid.
// Try the elbows and middle channels; if all are occupied keep the normal A* search.
function shortChannel(
  s: ResolvedEndpoint,
  t: ResolvedEndpoint,
  clear: (a: Point, b: Point) => boolean,
  used: ReadonlyMap<number, number>,
): Point[] | null {
  const a = s.stub,
    b = t.stub,
    x = (a.x + b.x) / 2,
    y = (a.y + b.y) / 2;
  let best: Point[] | null = null;
  for (const corners of [
    [{ x: b.x, y: a.y }],
    [{ x: a.x, y: b.y }],
    [
      { x, y: a.y },
      { x, y: b.y },
    ],
    [
      { x: a.x, y },
      { x: b.x, y },
    ],
  ]) {
    const pts = simplifyOrthogonal([s.anchor, a, ...corners, b, t.anchor]);
    if (
      pts.length < 2 ||
      (best && pts.length >= best.length) ||
      !exitsSide(s, pts[1]!) ||
      !exitsSide(t, pts[pts.length - 2]!)
    )
      continue;
    if (
      pts.slice(1).every((p, i) => {
        const q = pts[i]!;
        return (
          clear(q, p) && !(i > 0 && i + 2 < pts.length && used.has(segHashKey(q.x, q.y, p.x, p.y)))
        );
      })
    )
      best = pts;
  }
  return best;
}

// Slide only the two terminal runs. Interior bends keep their old coordinates.
// Reject a repair that reverses a terminal run, hits an obstacle or takes a huge detour.
function repairRoute(
  old: readonly Point[],
  s: ResolvedEndpoint,
  t: ResolvedEndpoint,
  clear: (a: Point, b: Point) => boolean,
  margin: number,
): Point[] | null {
  if (old.length < 3) return null;
  const pts = old.map((p) => ({ ...p }));
  const horizontal = (e: ResolvedEndpoint) => e.side === "east" || e.side === "west";
  const fits = (a: Point, b: Point, e: ResolvedEndpoint) => {
    const dx = b.x - a.x,
      dy = b.y - a.y;
    return horizontal(e)
      ? dy === 0 && (e.side === "east" ? dx : -dx) > 0
      : dx === 0 && (e.side === "south" ? dy : -dy) > 0;
  };
  const last = pts.length - 1;
  if (!fits(old[0]!, old[1]!, s) || !fits(old[last]!, old[last - 1]!, t)) return null;
  pts[0] = { ...s.anchor };
  pts[last] = { ...t.anchor };
  if (horizontal(s)) pts[1]!.y = s.anchor.y;
  else pts[1]!.x = s.anchor.x;
  if (horizontal(t)) pts[last - 1]!.y = t.anchor.y;
  else pts[last - 1]!.x = t.anchor.x;
  if (!fits(s.anchor, pts[1]!, s) || !fits(t.anchor, pts[last - 1]!, t)) return null;
  let length = 0;
  for (let i = 1; i <= last; i++) {
    const a = pts[i - 1]!,
      b = pts[i]!;
    if (!clear(a, b)) return null;
    length += Math.abs(b.x - a.x) + Math.abs(b.y - a.y);
  }
  if (
    length >
    2.5 * (Math.abs(s.anchor.x - t.anchor.x) + Math.abs(s.anchor.y - t.anchor.y)) + 4 * margin
  )
    return null;
  return simplifyOrthogonal(pts);
}

function resolveEndpoint(
  node: FixedNodeBox,
  other: FixedNodeBox,
  port: Point | undefined,
  preferredSide: PortSide | undefined,
  margin: number,
): ResolvedEndpoint {
  const cx = node.x + node.width * 0.5;
  const cy = node.y + node.height * 0.5;
  const ocx = other.x + other.width * 0.5;
  const ocy = other.y + other.height * 0.5;

  let side: Cardinal;
  if (preferredSide && preferredSide !== "auto") {
    side = preferredSide;
  } else if (port) {
    const dN = Math.abs(port.y - node.y);
    const dS = Math.abs(port.y - (node.y + node.height));
    const dW = Math.abs(port.x - node.x);
    const dE = Math.abs(port.x - (node.x + node.width));
    const minD = Math.min(dN, dS, dW, dE);
    side = minD === dN ? "north" : minD === dS ? "south" : minD === dW ? "west" : "east";
  } else {
    const dx = ocx - cx;
    const dy = ocy - cy;
    if (Math.abs(dx) >= Math.abs(dy)) {
      side = dx >= 0 ? "east" : "west";
    } else {
      side = dy >= 0 ? "south" : "north";
    }
  }

  let anchor: Point;
  if (port) {
    anchor = { x: port.x, y: port.y };
  } else {
    switch (side) {
      case "north":
        anchor = { x: cx, y: node.y };
        break;
      case "south":
        anchor = { x: cx, y: node.y + node.height };
        break;
      case "west":
        anchor = { x: node.x, y: cy };
        break;
      case "east":
        anchor = { x: node.x + node.width, y: cy };
        break;
    }
  }

  let stub: Point;
  switch (side) {
    case "north":
      stub = { x: anchor.x, y: Math.min(anchor.y,node.y) - margin };
      break;
    case "south":
      stub = { x: anchor.x, y: Math.max(anchor.y,node.y+node.height) + margin };
      break;
    case "west":
      stub = { x: Math.min(anchor.x,node.x) - margin, y: anchor.y };
      break;
    case "east":
      stub = { x: Math.max(anchor.x,node.x+node.width) + margin, y: anchor.y };
      break;
  }

  return { anchor, stub, side };
}

function dedupeSorted(values: number[]): number[] {
  values.sort((a, b) => a - b);
  const out: number[] = [];
  for (const v of values) {
    if (out.length === 0 || v !== out[out.length - 1]) {
      out.push(v);
    }
  }
  return out;
}

function nearestIndex(sorted: readonly number[], value: number): number {
  let lo = 0;
  let hi = sorted.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (sorted[mid]! < value) lo = mid + 1;
    else hi = mid;
  }
  if (lo > 0 && Math.abs(sorted[lo - 1]! - value) < Math.abs(sorted[lo]! - value)) {
    return lo - 1;
  }
  return lo;
}

function segmentIntersectsBox(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  box: FixedNodeBox,
): boolean {
  const pad = 0;
  const bx0 = box.x + pad;
  const bx1 = box.x + box.width - pad;
  const by0 = box.y + pad;
  const by1 = box.y + box.height - pad;
  if (bx0 >= bx1 || by0 >= by1) return false;

  if (y1 === y2) {
    // Horizontal segment
    const lo = Math.min(x1, x2);
    const hi = Math.max(x1, x2);
    return y1 > by0 && y1 < by1 && hi > bx0 && lo < bx1;
  }
  // Vertical segment
  const lo = Math.min(y1, y2);
  const hi = Math.max(y1, y2);
  return x1 > bx0 && x1 < bx1 && hi > by0 && lo < by1;
}

interface FixedNodeSpatialIndex {
  byX: Int32Array;
  maxRight: Float64Array;
}

function buildNodeSpatialIndex(nodes: readonly FixedNodeBox[]): FixedNodeSpatialIndex {
  const n = nodes.length;
  const order = Array.from({ length: n }, (_, i) => i);
  order.sort((a, b) => nodes[a]!.x - nodes[b]!.x);
  const byX = new Int32Array(n);
  const maxRight = new Float64Array(n);
  let runMax = Number.NEGATIVE_INFINITY;
  for (let i = 0; i < n; i++) {
    const idx = order[i]!;
    byX[i] = idx;
    const right = nodes[idx]!.x + nodes[idx]!.width;
    if (right > runMax) runMax = right;
    maxRight[i] = runMax;
  }
  return { byX, maxRight };
}

function segmentClearOfAll(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  nodes: readonly FixedNodeBox[],
  spatial: FixedNodeSpatialIndex,
): boolean {
  const qx0 = Math.min(x1, x2) - 0.5;
  const qx1 = Math.max(x1, x2) + 0.5;
  let lo = 0;
  let hi = spatial.byX.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (nodes[spatial.byX[mid]!]!.x < qx1) lo = mid + 1;
    else hi = mid;
  }
  for (let i = lo - 1; i >= 0; i--) {
    if (spatial.maxRight[i]! <= qx0) break;
    const box = nodes[spatial.byX[i]!]!;
    if (box.x + box.width > qx0 && segmentIntersectsBox(x1, y1, x2, y2, box)) {
      return false;
    }
  }
  return true;
}

function segHashKey(x1: number, y1: number, x2: number, y2: number): number {
  let ax = Math.round(x1 * 2);
  let ay = Math.round(y1 * 2);
  let bx = Math.round(x2 * 2);
  let by = Math.round(y2 * 2);
  if (ax > bx || (ax === bx && ay > by)) {
    const tx = ax;
    ax = bx;
    bx = tx;
    const ty = ay;
    ay = by;
    by = ty;
  }
  const h1 =
    (Math.imul(ax, 73856093) ^
      Math.imul(ay, 19349663) ^
      Math.imul(bx, 83492791) ^
      Math.imul(by, 2971215073)) >>>
    0;
  const h2 =
    (Math.imul(ax, 2654435761) ^
      Math.imul(ay, 2246822519) ^
      Math.imul(bx, 3266489917) ^
      Math.imul(by, 668265263)) &
    0xfffff;
  return h2 * 4294967296 + h1;
}

function lowerBound(arr: readonly number[], target: number): number {
  let lo = 0;
  let hi = arr.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (arr[mid]! < target) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

function upperBound(arr: readonly number[], target: number): number {
  let lo = 0;
  let hi = arr.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (arr[mid]! <= target) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

interface HeapItem {
  state: number;
  f: number;
}

class MinHeap {
  readonly #items: HeapItem[] = [];

  get size(): number {
    return this.#items.length;
  }

  push(item: HeapItem): void {
    const arr = this.#items;
    arr.push(item);
    let i = arr.length - 1;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (arr[p]!.f <= arr[i]!.f) break;
      const tmp = arr[p]!;
      arr[p] = arr[i]!;
      arr[i] = tmp;
      i = p;
    }
  }

  pop(): HeapItem | undefined {
    const arr = this.#items;
    if (arr.length === 0) return undefined;
    const top = arr[0]!;
    const last = arr.pop()!;
    if (arr.length > 0) {
      arr[0] = last;
      let i = 0;
      const n = arr.length;
      while (true) {
        const l = i * 2 + 1;
        const r = l + 1;
        let s = i;
        if (l < n && arr[l]!.f < arr[s]!.f) s = l;
        if (r < n && arr[r]!.f < arr[s]!.f) s = r;
        if (s === i) break;
        const tmp = arr[i]!;
        arr[i] = arr[s]!;
        arr[s] = tmp;
        i = s;
      }
    }
    return top;
  }
}

function astarOrthogonal(
  xs: readonly number[],
  ys: readonly number[],
  start: Point,
  goal: Point,
  startSide: Cardinal,
  endSide: Cardinal,
  nodes: readonly FixedNodeBox[],
  usedEdges: ReadonlyMap<number, number>,
  bendPenalty: number,
  overlapPenalty: number,
): Point[] | null {
  const nx = xs.length;
  const ny = ys.length;
  if (nx === 0 || ny === 0) return null;

  // Pre-rasterize obstacle boxes onto visibility grid edges for O(1) neighbor checks.
  const hStride = Math.max(1, nx - 1);
  const horizBlocked = new Uint8Array(ny * hStride);
  const vertBlocked = new Uint8Array(Math.max(1, ny - 1) * nx);
  const pad = 0;
  for (let b = 0; b < nodes.length; b++) {
    const box = nodes[b]!;
    const bx0 = box.x + pad;
    const bx1 = box.x + box.width - pad;
    const by0 = box.y + pad;
    const by1 = box.y + box.height - pad;
    if (bx0 >= bx1 || by0 >= by1) continue;

    if (nx > 1) {
      const iyLo = upperBound(ys, by0);
      const iyHi = lowerBound(ys, by1);
      const ixStart = Math.max(0, upperBound(xs, bx0) - 1);
      const ixEnd = Math.min(nx - 1, lowerBound(xs, bx1));
      for (let iy = iyLo; iy < iyHi; iy++) {
        const rowOff = iy * hStride;
        for (let ix = ixStart; ix < ixEnd; ix++) {
          horizBlocked[rowOff + ix] = 1;
        }
      }
    }
    if (ny > 1) {
      const ixLo = upperBound(xs, bx0);
      const ixHi = lowerBound(xs, bx1);
      const iyStart = Math.max(0, upperBound(ys, by0) - 1);
      const iyEnd = Math.min(ny - 1, lowerBound(ys, by1));
      for (let iy = iyStart; iy < iyEnd; iy++) {
        const rowOff = iy * nx;
        for (let ix = ixLo; ix < ixHi; ix++) {
          vertBlocked[rowOff + ix] = 1;
        }
      }
    }
  }

  const sx = nearestIndex(xs, start.x);
  const sy = nearestIndex(ys, start.y);
  const gx = nearestIndex(xs, goal.x);
  const gy = nearestIndex(ys, goal.y);

  // State index: ((iy * nx + ix) * 3) + dir, where dir: 0 = horizontal, 1 = vertical, 2 = start
  const totalStates = nx * ny * 3;
  const gScore = new Float64Array(totalStates);
  gScore.fill(Number.POSITIVE_INFINITY);
  const cameFrom = new Int32Array(totalStates);
  cameFrom.fill(-1);
  const closed = new Uint8Array(totalStates);

  const encode = (ix: number, iy: number, dir: number) => (iy * nx + ix) * 3 + dir;
  const startState = encode(sx, sy, 2);
  gScore[startState] = 0;

  const heap = new MinHeap();
  const h0 = Math.abs(xs[gx]! - xs[sx]!) + Math.abs(ys[gy]! - ys[sy]!);
  heap.push({ state: startState, f: h0 });

  const dirs: readonly [number, number, number][] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 1],
    [0, -1, 1],
  ];

  // Directions use the same order as dirs (E, W, S, N). At a protruding
  // handle the node rectangle alone cannot prevent an immediate U-turn.
  const sideDir = { east: 0, west: 1, south: 2, north: 3 };
  const forbiddenStart = sideDir[startSide] ^ 1,
    forbiddenEntry = sideDir[endSide];
  let goalState = -1;

  while (heap.size > 0) {
    const cur = heap.pop()!;
    const st = cur.state;
    if (closed[st]) continue;
    closed[st] = 1;

    const cell = Math.floor(st / 3);
    const dir = st - cell * 3;
    const iy = Math.floor(cell / nx);
    const ix = cell - iy * nx;

    if (ix === gx && iy === gy) {
      goalState = st;
      break;
    }

    const curG = gScore[st]!;
    const x1 = xs[ix]!;
    const y1 = ys[iy]!;

    for (let d = 0; d < 4; d++) {
      const [dx, dy, nextDir] = dirs[d]!;
      const nix = ix + dx;
      const niy = iy + dy;
      if (nix < 0 || nix >= nx || niy < 0 || niy >= ny) continue;
      if (
        (st === startState && d === forbiddenStart) ||
        (nix === gx && niy === gy && d === forbiddenEntry)
      )
        continue;

      const blocked =
        dx !== 0
          ? horizBlocked[iy * hStride + (dx > 0 ? ix : nix)]
          : vertBlocked[(dy > 0 ? iy : niy) * nx + ix];
      if (blocked) continue;

      const x2 = xs[nix]!;
      const y2 = ys[niy]!;

      const stepDist = Math.abs(x2 - x1) + Math.abs(y2 - y1);
      const turnCost = dir !== 2 && dir !== nextDir ? bendPenalty : 0;
      const reuseHits = usedEdges.get(segHashKey(x1, y1, x2, y2)) ?? 0;
      const tentativeG = curG + stepDist + turnCost + reuseHits * overlapPenalty;

      const nextState = encode(nix, niy, nextDir);
      if (tentativeG < gScore[nextState]!) {
        gScore[nextState] = tentativeG;
        cameFrom[nextState] = st;
        const h = Math.abs(xs[gx]! - x2) + Math.abs(ys[gy]! - y2);
        heap.push({ state: nextState, f: tentativeG + h });
      }
    }
  }

  if (goalState === -1) return null;

  const rev: Point[] = [];
  let cur = goalState;
  while (cur !== -1) {
    const cell = Math.floor(cur / 3);
    const iy = Math.floor(cell / nx);
    const ix = cell - iy * nx;
    rev.push({ x: xs[ix]!, y: ys[iy]! });
    cur = cameFrom[cur]!;
  }
  rev.reverse();
  return rev;
}

/**
 * Remove duplicate and collinear intermediate vertices from an orthogonal polyline.
 */
function simplifyOrthogonal(points: readonly Point[]): Point[] {
  const deduped: Point[] = [];
  for (const p of points) {
    const prev = deduped[deduped.length - 1];
    if (!prev || prev.x !== p.x || prev.y !== p.y) {
      deduped.push({ x: p.x, y: p.y });
    }
  }
  if (deduped.length <= 2) return deduped;

  const out: Point[] = [deduped[0]!];
  for (let i = 1; i < deduped.length - 1; i++) {
    const a = out[out.length - 1]!;
    const b = deduped[i]!;
    const c = deduped[i + 1]!;
    const collinearX = a.x === b.x && b.x === c.x;
    const collinearY = a.y === b.y && b.y === c.y;
    if (!collinearX && !collinearY) {
      out.push(b);
    }
  }
  out.push(deduped[deduped.length - 1]!);
  return out;
}

/**
 * Separate coincident interior orthogonal segments across multiple routes so parallel
 * bus wires remain visually distinct without colliding with obstacles.
 */
function nudgeParallelSegments(
  routes: FixedEdgeRoute[],
  nodes: readonly FixedNodeBox[],
  spatial: FixedNodeSpatialIndex,
  spacing: number,
): void {
  interface InternalSeg {
    routeIdx: number;
    segIdx: number;
    horiz: boolean;
    coord: number;
    lo: number;
    hi: number;
  }

  const segs: InternalSeg[] = [];
  for (let r = 0; r < routes.length; r++) {
    const pts = routes[r]!.points;
    // Only nudge interior segments (index 1 .. pts.length - 3) so port anchors stay fixed.
    for (let i = 1; i < pts.length - 2; i++) {
      const a = pts[i]!;
      const b = pts[i + 1]!;
      if (Math.abs(a.y - b.y) <= EPS) {
        segs.push({
          routeIdx: r,
          segIdx: i,
          horiz: true,
          coord: a.y,
          lo: Math.min(a.x, b.x),
          hi: Math.max(a.x, b.x),
        });
      } else if (Math.abs(a.x - b.x) <= EPS) {
        segs.push({
          routeIdx: r,
          segIdx: i,
          horiz: false,
          coord: a.x,
          lo: Math.min(a.y, b.y),
          hi: Math.max(a.y, b.y),
        });
      }
    }
  }

  const visited = new Uint8Array(segs.length);
  for (let i = 0; i < segs.length; i++) {
    if (visited[i]) continue;
    const seed = segs[i]!;
    const cluster: InternalSeg[] = [seed];
    visited[i] = 1;

    for (let j = i + 1; j < segs.length; j++) {
      if (visited[j]) continue;
      const cand = segs[j]!;
      if (
        cand.horiz === seed.horiz &&
        Math.abs(cand.coord - seed.coord) <= 1.0 &&
        cand.hi > seed.lo + 1.0 &&
        seed.hi > cand.lo + 1.0
      ) {
        cluster.push(cand);
        visited[j] = 1;
      }
    }

    if (cluster.length <= 1) continue;

    cluster.sort((a, b) => a.lo - b.lo || a.routeIdx - b.routeIdx);
    const half = (cluster.length - 1) * 0.5;
    for (let k = 0; k < cluster.length; k++) {
      const seg = cluster[k]!;
      const offset = (k - half) * spacing;
      if (Math.abs(offset) < 0.25) continue;

      const pts = routes[seg.routeIdx]!.points;
      const p1 = pts[seg.segIdx]!;
      const p2 = pts[seg.segIdx + 1]!;
      const nx1 = seg.horiz ? p1.x : p1.x + offset;
      const ny1 = seg.horiz ? p1.y + offset : p1.y;
      const nx2 = seg.horiz ? p2.x : p2.x + offset;
      const ny2 = seg.horiz ? p2.y + offset : p2.y;

      const prev = pts[seg.segIdx - 1]!;
      const next = pts[seg.segIdx + 2]!;
      // Nudging an interior run must not flip the endpoint normal.
      const maintainsRun = (a: Point, b: Point, x: number, y: number) =>
        (b.x - a.x) * (x - a.x) + (b.y - a.y) * (y - a.y) > 0;
      if (
        (seg.segIdx !== 1 || maintainsRun(prev, p1, nx1, ny1)) &&
        (seg.segIdx + 2 !== pts.length - 1 || maintainsRun(next, p2, nx2, ny2)) &&
        (prev.x === nx1 || prev.y === ny1) &&
        (next.x === nx2 || next.y === ny2) &&
        segmentClearOfAll(prev.x, prev.y, nx1, ny1, nodes, spatial) &&
        segmentClearOfAll(nx1, ny1, nx2, ny2, nodes, spatial) &&
        segmentClearOfAll(nx2, ny2, next.x, next.y, nodes, spatial)
      ) {
        p1.x = nx1;
        p1.y = ny1;
        p2.x = nx2;
        p2.y = ny2;
      }
    }
  }
}
