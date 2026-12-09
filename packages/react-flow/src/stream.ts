import type { Point } from "orthel";
import {
  handlePositionsForDirection,
  normalizeFlowDirection,
} from "./adapter.js";
import { FlowRoutingSession, type RouteReactFlowEdgesOptions } from "./drag.js";
import type { FlowNodeLike, FlowEdgeLike, FlowLayoutOptions } from "./types.js";

type Patch = { op: string; path: string; from?: string; value?: unknown };
export type FlowStateEvent =
  | { type: "STATE_SNAPSHOT"; snapshot?: unknown }
  | { type: "STATE_DELTA"; delta: readonly Patch[] };
export interface FlowScene<N, E> {
  nodes: N[];
  edges: E[];
}
export interface FlowStreamOptions<
  N extends FlowNodeLike,
  E extends FlowEdgeLike,
> {
  /** Latest committed canvas state, AFTER the app has applied the snapshot or JSON Patch. */
  read: () => FlowScene<N, E>;
  layout: (nodes: N[], edges: E[]) => FlowScene<N, E>;
  publish: (scene: FlowScene<N, E>, mode: "full" | "append") => void;
  schedule?: (callback: () => void) => void;
  /** True only for application fields known not to affect measured geometry. */
  nonGeometricPath?: (path: string) => boolean;
  options?: FlowLayoutOptions & RouteReactFlowEdgesOptions;
}

/** Place only new vertices; old successors provide deadlines for branches that rejoin the flow. */
function appendBranch<N extends FlowNodeLike, E extends FlowEdgeLike>(
  scene: FlowScene<N, E>,
  known: Set<string>,
  options: FlowLayoutOptions,
): N[] | null {
  const pending = scene.nodes.filter((n) => !known.has(n.id));
  if (
    pending.length + known.size !== scene.nodes.length ||
    scene.nodes.some((n) => n.parentId)
  )
    return null;
  const byId = new Map(scene.nodes.map((n) => [n.id, n]));
  if (
    byId.size !== scene.nodes.length ||
    [...known].some((id) => !byId.has(id))
  )
    return null;
  const parents = new Map<string, string[]>(),
    children = new Map<string, string[]>(),
    degree = new Map<string, number>();
  for (const { source, target } of scene.edges) {
    if (!byId.has(source) || !byId.has(target)) return null;
    const cs = children.get(source) ?? [];
    cs.push(target);
    children.set(source, cs);
    if (!known.has(target)) {
      const ps = parents.get(target) ?? [];
      ps.push(source);
      parents.set(target, ps);
    }
    degree.set(target, (degree.get(target) ?? 0) + 1);
  }
  // Include the pinned subgraph: a newly added edge may close a cycle through old nodes.
  const ordered = scene.nodes.filter((n) => !degree.get(n.id));
  for (let i = 0; i < ordered.length; i++)
    for (const id of children.get(ordered[i]!.id) ?? []) {
      const left = degree.get(id)! - 1;
      degree.set(id, left);
      if (!left) ordered.push(byId.get(id)!);
    }
  if (ordered.length !== scene.nodes.length) return null;
  const queue = ordered.filter((n) => !known.has(n.id));
  const direction = normalizeFlowDirection(options.direction);
  const horizontal = direction === "left" || direction === "right";
  const reverse = direction === "left" || direction === "up";
  const width = (n: N) =>
    n.measured?.width ?? n.width ?? options.defaultNodeWidth ?? 180;
  const height = (n: N) =>
    n.measured?.height ?? n.height ?? options.defaultNodeHeight ?? 64;
  const ox = (n: N) =>
    (n.origin?.[0] ?? options.nodeOrigin?.[0] ?? 0) * width(n);
  const oy = (n: N) =>
    (n.origin?.[1] ?? options.nodeOrigin?.[1] ?? 0) * height(n);
  const secondary = (n: N) =>
    horizontal ? n.position.y - oy(n) : n.position.x - ox(n);
  const sizeS = (n: N) => (horizontal ? height(n) : width(n));
  const sizeP = (n: N) => (horizontal ? width(n) : height(n));
  const primary = (n: N) =>
    (horizontal ? n.position.x - ox(n) : n.position.y - oy(n)) *
      (reverse ? -1 : 1) -
    (reverse ? sizeP(n) : 0);
  const placed = scene.nodes.filter((n) => known.has(n.id));
  // Preserve previously published polylines by keeping new boxes outside their channels.
  const channels: { start: number; end: number; low: number; high: number }[] =
    [];
  const edgeGap = Math.max(1, options.edgeSpacing ?? 8);
  for (const edge of scene.edges) {
    if (!known.has(edge.source) || !known.has(edge.target)) continue;
    const points = edge.data?.orthelPoints as Point[] | undefined;
    if (!Array.isArray(points)) continue;
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1]!,
        b = points[i]!;
      const x = (horizontal ? a.x : a.y) * (reverse ? -1 : 1),
        y = (horizontal ? b.x : b.y) * (reverse ? -1 : 1);
      const u = horizontal ? a.y : a.x,
        v = horizontal ? b.y : b.x;
      channels.push({
        start: Math.min(x, y),
        end: Math.max(x, y),
        low: Math.min(u, v),
        high: Math.max(u, v),
      });
    }
  }
  const layerGap = options.layerSpacing ?? 64;
  const deadline = new Map<string, number>();
  for (let i = queue.length - 1; i >= 0; i--) {
    const n = queue[i]!;
    let bound = Infinity;
    for (const id of children.get(n.id) ?? []) {
      const limit = known.has(id) ? primary(byId.get(id)!) : deadline.get(id)!;
      bound = Math.min(bound, limit - layerGap - sizeP(n));
    }
    deadline.set(n.id, bound);
  }
  const gap = options.nodeSpacing ?? 32;
  for (let i = 0; i < queue.length; i++) {
    const n = queue[i]!,
      ps = parents.get(n.id) ?? [];
    let p = -Infinity,
      sum = 0;
    for (const id of ps) {
      const parent = byId.get(id)!;
      p = Math.max(p, primary(parent) + sizeP(parent) + layerGap);
      sum += secondary(parent) + sizeS(parent) / 2;
    }
    let s = ps.length
      ? sum / ps.length - sizeS(n) / 2
      : (options.padding ?? 24);
    const latest = deadline.get(n.id)!;
    if (!ps.length) {
      p = Number.isFinite(latest) ? latest : (options.padding ?? 24);
      const target = (children.get(n.id) ?? []).find((id) => known.has(id));
      if (target) {
        const anchor = byId.get(target)!;
        s = secondary(anchor) + (sizeS(anchor) - sizeS(n)) / 2;
      }
    }
    // With a tight existing join there may be no forward-only slot. Keep the
    // upstream spacing and use the nearest clear side lane for the return edge.
    // Forbidden intervals are starts that would overlap an occupied rectangle.
    // The nearest free position lies at either end of their merged interval.
    const forbidden = placed
      .filter(
        (b) =>
          primary(b) < p + sizeP(n) + gap && primary(b) + sizeP(b) + gap > p,
      )
      .map(
        (b) =>
          [
            secondary(b) - sizeS(n) - gap,
            secondary(b) + sizeS(b) + gap,
          ] as const,
      );
    for (const c of channels)
      if (c.start < p + sizeP(n) + edgeGap && c.end + edgeGap > p)
        forbidden.push([c.low - sizeS(n) - edgeGap, c.high + edgeGap]);
    forbidden.sort((a, b) => a[0] - b[0]);
    let lo = Infinity,
      hi = -Infinity;
    for (const [from, to] of forbidden) {
      if (from >= hi) {
        if (lo < s && s < hi) break;
        lo = from;
        hi = to;
      } else hi = Math.max(hi, to);
    }
    if (lo < s && s < hi) s = s - lo < hi - s ? lo : hi;
    const world = reverse ? -p - sizeP(n) : p;
    const positioned = {
      ...n,
      ...(options.assignHandlePositions !== false &&
        handlePositionsForDirection(direction)),
      position: {
        x: (horizontal ? world : s) + ox(n),
        y: (horizontal ? s : world) + oy(n),
      },
    };
    byId.set(n.id, positioned);
    placed.push(positioned);
  }
  return scene.nodes.map((n) => byId.get(n.id)!);
}

/** Frame-coalesced AG-UI invalidation for a state whose root contains nodes and edges.
 * The host owns patch application, document lifetime, and updates of measured node sizes. */
export function createFlowStream<
  N extends FlowNodeLike,
  E extends FlowEdgeLike,
>(config: FlowStreamOptions<N, E>) {
  const routes = new FlowRoutingSession();
  const schedule =
    config.schedule ?? ((cb: () => void) => requestAnimationFrame(cb));
  let known: Set<string> | undefined,
    epoch = 0,
    queued = false,
    full = false;
  function reset() {
    epoch++;
    queued = false;
    full = false;
    known = undefined;
    routes.reset();
  }
  function notify(event: FlowStateEvent) {
    if (event.type === "STATE_SNAPSHOT") reset();
    else {
      const safe = config.nonGeometricPath ?? (() => false);
      const edits = event.delta.filter(
        (p) =>
          p.op !== "test" &&
          (!safe(p.path) || (p.op === "move" && !safe(p.from ?? ""))),
      );
      if (!edits.length) return;
      if (
        !edits.every(
          (p) =>
            p.op === "add" && (p.path === "/nodes/-" || p.path === "/edges/-"),
        )
      )
        full = true;
    }
    if (queued) return;
    queued = true;
    const version = epoch;
    schedule(() => {
      if (version !== epoch) return;
      queued = false;
      const scene = config.read(),
        opts = config.options ?? {};
      const local = known && !full ? appendBranch(scene, known, opts) : null;
      full = false;
      const result = local
        ? { nodes: local, edges: routes.route(local, scene.edges, opts) }
        : config.layout(scene.nodes, scene.edges);
      if (!local) routes.seed(result.nodes, result.edges, opts);
      known = new Set(result.nodes.map((n) => n.id));
      config.publish(result, local ? "append" : "full");
    });
  }
  return { notify, reset };
}
