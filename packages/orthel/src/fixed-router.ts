import type { Point, PortSide } from "./types.js";

/** Fixed-position node obstacle rectangle for interactive canvas routing. */
export interface FixedNodeBox {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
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
}

/** Tuning parameters for `routeFixedNodes()`. */
export interface FixedRouterOptions {
  /** Minimum clearance around node obstacles in px. Default: `16`. */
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
  nodes: readonly FixedNodeBox[],
  edges: readonly FixedEdgeRequest[],
  options: FixedRouterOptions = {},
): FixedEdgeRoute[] {
  const margin = Math.max(4, options.margin ?? 16);
  const bendPenalty = Math.max(0, options.bendPenalty ?? 48);
  const segmentSpacing = Math.max(2, options.segmentSpacing ?? 10);
  const overlapPenalty = Math.max(0, options.overlapPenalty ?? 24);

  const nodeById = new Map<number, FixedNodeBox>();
  for (const n of nodes) nodeById.set(n.id, n);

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

  const usedEdges = new Map<string, number>();
  const results: FixedEdgeRoute[] = [];

  for (const edge of edges) {
    const src = nodeById.get(edge.sourceNode);
    const tgt = nodeById.get(edge.targetNode);
    if (!src || !tgt) {
      results.push({ id: edge.id, points: [] });
      continue;
    }

    if (src.id === tgt.id) {
      const start = resolveEndpoint(src, tgt, edge.sourcePort, edge.sourceSide ?? "east", margin);
      const loopY = src.y - margin;
      const loopX = src.x + src.width + margin;
      const topAnchor = { x: src.x + src.width * 0.5, y: src.y };
      results.push({
        id: edge.id,
        points: simplifyOrthogonal([
          start.anchor,
          { x: loopX, y: start.anchor.y },
          { x: loopX, y: loopY },
          { x: topAnchor.x, y: loopY },
          topAnchor,
        ]),
      });
      continue;
    }

    const srcEp = resolveEndpoint(src, tgt, edge.sourcePort, edge.sourceSide, margin);
    const tgtEp = resolveEndpoint(tgt, src, edge.targetPort, edge.targetSide, margin);

    // Fast path: direct straight segment between stubs if clear of all obstacles.
    let routed: Point[] | null = null;
    if (
      (Math.abs(srcEp.stub.x - tgtEp.stub.x) < EPS ||
        Math.abs(srcEp.stub.y - tgtEp.stub.y) < EPS) &&
      segmentClearOfAll(srcEp.stub.x, srcEp.stub.y, tgtEp.stub.x, tgtEp.stub.y, nodes)
    ) {
      routed = simplifyOrthogonal([srcEp.anchor, srcEp.stub, tgtEp.stub, tgtEp.anchor]);
    }

    if (!routed) {
      const xs = dedupeSorted([
        ...baseXs,
        srcEp.stub.x,
        tgtEp.stub.x,
        (srcEp.stub.x + tgtEp.stub.x) * 0.5,
      ]);
      const ys = dedupeSorted([
        ...baseYs,
        srcEp.stub.y,
        tgtEp.stub.y,
        (srcEp.stub.y + tgtEp.stub.y) * 0.5,
      ]);

      const path = astarOrthogonal(
        xs,
        ys,
        srcEp.stub,
        tgtEp.stub,
        nodes,
        usedEdges,
        bendPenalty,
        overlapPenalty,
      );

      if (path) {
        routed = simplifyOrthogonal([srcEp.anchor, ...path, tgtEp.anchor]);
      } else {
        // Fallback: orthogonal perimeter detour when nodes physically overlap.
        const detourY = Math.min(src.y, tgt.y) - margin * 2;
        routed = simplifyOrthogonal([
          srcEp.anchor,
          srcEp.stub,
          { x: srcEp.stub.x, y: detourY },
          { x: tgtEp.stub.x, y: detourY },
          tgtEp.stub,
          tgtEp.anchor,
        ]);
      }
    }

    // Record used segments so subsequent edges prefer separate parallel channels.
    for (let i = 0; i < routed.length - 1; i++) {
      const k = segKey(routed[i]!, routed[i + 1]!);
      usedEdges.set(k, (usedEdges.get(k) ?? 0) + 1);
    }

    results.push({ id: edge.id, points: routed });
  }

  nudgeParallelSegments(results, nodes, segmentSpacing);
  return results;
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
      stub = { x: anchor.x, y: node.y - margin };
      break;
    case "south":
      stub = { x: anchor.x, y: node.y + node.height + margin };
      break;
    case "west":
      stub = { x: node.x - margin, y: anchor.y };
      break;
    case "east":
      stub = { x: node.x + node.width + margin, y: anchor.y };
      break;
  }

  return { anchor, stub, side };
}

function dedupeSorted(values: number[]): number[] {
  values.sort((a, b) => a - b);
  const out: number[] = [];
  for (const v of values) {
    if (out.length === 0 || Math.abs(v - out[out.length - 1]!) > 0.5) {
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
  const pad = 0.5;
  const bx0 = box.x + pad;
  const bx1 = box.x + box.width - pad;
  const by0 = box.y + pad;
  const by1 = box.y + box.height - pad;
  if (bx0 >= bx1 || by0 >= by1) return false;

  if (Math.abs(y1 - y2) <= EPS) {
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

function segmentClearOfAll(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  nodes: readonly FixedNodeBox[],
): boolean {
  for (let i = 0; i < nodes.length; i++) {
    if (segmentIntersectsBox(x1, y1, x2, y2, nodes[i]!)) return false;
  }
  return true;
}

function segKey(a: Point, b: Point): string {
  const ax = Math.round(a.x * 2);
  const ay = Math.round(a.y * 2);
  const bx = Math.round(b.x * 2);
  const by = Math.round(b.y * 2);
  return ax < bx || (ax === bx && ay <= by)
    ? `${ax},${ay}:${bx},${by}`
    : `${bx},${by}:${ax},${ay}`;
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
  nodes: readonly FixedNodeBox[],
  usedEdges: ReadonlyMap<string, number>,
  bendPenalty: number,
  overlapPenalty: number,
): Point[] | null {
  const nx = xs.length;
  const ny = ys.length;
  if (nx === 0 || ny === 0) return null;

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

      const x2 = xs[nix]!;
      const y2 = ys[niy]!;
      if (!segmentClearOfAll(x1, y1, x2, y2, nodes)) continue;

      const stepDist = Math.abs(x2 - x1) + Math.abs(y2 - y1);
      const turnCost = dir !== 2 && dir !== nextDir ? bendPenalty : 0;
      const reuseHits = usedEdges.get(segKey({ x: x1, y: y1 }, { x: x2, y: y2 })) ?? 0;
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
    if (!prev || Math.abs(prev.x - p.x) > EPS || Math.abs(prev.y - p.y) > EPS) {
      deduped.push({ x: p.x, y: p.y });
    }
  }
  if (deduped.length <= 2) return deduped;

  const out: Point[] = [deduped[0]!];
  for (let i = 1; i < deduped.length - 1; i++) {
    const a = out[out.length - 1]!;
    const b = deduped[i]!;
    const c = deduped[i + 1]!;
    const collinearX = Math.abs(a.x - b.x) <= EPS && Math.abs(b.x - c.x) <= EPS;
    const collinearY = Math.abs(a.y - b.y) <= EPS && Math.abs(b.y - c.y) <= EPS;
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

      if (segmentClearOfAll(nx1, ny1, nx2, ny2, nodes)) {
        p1.x = nx1;
        p1.y = ny1;
        p2.x = nx2;
        p2.y = ny2;
      }
    }
  }
}
