import {
  edgeMidpoint,
  pointsToSvgPath,
  routeFixedNodes,
  type FixedEdgeRequest,
  type FixedNodeBox,
  type FixedRouterOptions,
  type Point,
  type PortSide,
} from "orthel";
import type {
  FlowNodeLike,
  FlowEdgeLike,
  FlowHandlePosition,
  FlowEdgeOrthelData,
} from "./types.js";

/** Node-local bounds from React Flow's measured handle geometry. */
export interface MeasuredHandle {
  x: number;
  y: number;
  width: number;
  height: number;
  position: FlowHandlePosition;
}
export interface RouteReactFlowEdgesOptions extends FixedRouterOptions {
  defaultNodeWidth?: number;
  defaultNodeHeight?: number;
  cornerRadius?: number;
  nodeOrigin?: readonly [number, number];
  getHandleBounds?: (
    nodeId: string,
    role: "source" | "target",
    handleId: string | null,
  ) => MeasuredHandle | undefined;
}

const sides: Record<FlowHandlePosition, PortSide> = {
  top: "north",
  bottom: "south",
  left: "west",
  right: "east",
};

function endpoint(
  node: FlowNodeLike,
  box: FixedNodeBox,
  role: "source" | "target",
  id: string | null,
  options: RouteReactFlowEdgesOptions,
): { side?: PortSide; port?: Point } {
  const h =
    node.handles?.find(
      (handle) => (handle.id ?? null) === id && handle.type === role,
    ) ??
    node.handles?.find((handle) => (handle.id ?? null) === id && !handle.type);
  const measured =
    options.getHandleBounds?.(node.id, role, id) ??
    (h?.position && h.x !== undefined && h.y !== undefined
      ? {
          x: h.x,
          y: h.y,
          position: h.position,
          width: h.width ?? 0,
          height: h.height ?? 0,
        }
      : undefined);
  if (measured) {
    const { x, y, width, height, position } = measured;
    return {
      side: sides[position],
      port: {
        x:
          box.x +
          x +
          width * (position === "left" ? 0 : position === "right" ? 1 : 0.5),
        y:
          box.y +
          y +
          height * (position === "top" ? 0 : position === "bottom" ? 1 : 0.5),
      },
    };
  }
  const fallback =
    sides[
      (role === "source"
        ? node.sourcePosition
        : node.targetPosition) as FlowHandlePosition
    ];
  const side = h?.side === "auto" ? fallback : (h?.side ?? fallback);
  if (!h) return side ? { side } : {};
  if (!side)
    return h.offsetX !== undefined && h.offsetY !== undefined
      ? { port: { x: box.x + h.offsetX, y: box.y + h.offsetY } }
      : {};
  const vertical = side === "west" || side === "east";
  const peers = (node.handles ?? [])
    .filter((other) => (other.side ?? fallback) === side)
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  const slot = (Math.max(0, peers.indexOf(h)) + 1) / (peers.length + 1);
  const extent = vertical ? box.height : box.width;
  const offset = vertical ? h.offsetY : h.offsetX;
  const along = Math.min(
    extent,
    Math.max(
      0,
      offset === undefined
        ? extent * slot
        : node.portConstraint === "fixedRatio"
          ? extent * offset
          : offset,
    ),
  );
  return {
    side,
    port: {
      x: box.x + (vertical ? (side === "west" ? 0 : box.width) : along),
      y: box.y + (vertical ? along : side === "north" ? 0 : box.height),
    },
  };
}

function intersects(points: readonly Point[], b: FixedNodeBox): boolean {
  return points.some((q, i) => {
    if (!i) return false;
    const p = points[i - 1]!;
    return (
      Math.min(p.x, q.x) < b.x + b.width &&
      Math.max(p.x, q.x) > b.x &&
      Math.min(p.y, q.y) < b.y + b.height &&
      Math.max(p.y, q.y) > b.y
    );
  });
}

interface CachedEdge {
  key: string;
  input: FlowEdgeLike;
  output: FlowEdgeLike;
  geometry: FlowEdgeOrthelData;
}

/** One session per canvas. Inputs and returned geometry follow React's immutable data model. */
export class FlowRoutingSession {
  #boxes = new Map<string, FixedNodeBox>();
  #edges = new Map<string, CachedEdge>();
  #settings = "";
  reset(): void {
    this.#edges.clear();
    this.#boxes.clear();
    this.#settings = "";
  }

  route<N extends FlowNodeLike, E extends FlowEdgeLike>(
    nodes: readonly N[],
    edges: readonly E[],
    options: RouteReactFlowEdgesOptions = {},
  ): E[] {
    return this.#update(nodes, edges, options, false);
  }

  /** Adopt a just-computed scene so the first drag/append can reuse its existing routes. */
  seed<N extends FlowNodeLike, E extends FlowEdgeLike>(
    nodes: readonly N[],
    edges: readonly E[],
    options: RouteReactFlowEdgesOptions = {},
  ): void {
    this.reset();
    this.#update(nodes, edges, options, true);
  }

  #update<N extends FlowNodeLike, E extends FlowEdgeLike>(
    nodes: readonly N[],
    edges: readonly E[],
    options: RouteReactFlowEdgesOptions,
    seed: boolean,
  ): E[] {
    const radius = options.cornerRadius ?? 8;
    const settings = JSON.stringify([
      options.margin,
      options.bendPenalty,
      options.segmentSpacing,
      options.overlapPenalty,
      radius,
    ]);
    const byId = new Map(nodes.map((n) => [n.id, n]));
    const groups = new Set(nodes.map((n) => n.parentId));
    const boxes = new Map<string, FixedNodeBox>();
    const changed: FixedNodeBox[] = [];
    const moved = new Set<string>();
    const width = (n: N) =>
      n.measured?.width ?? n.width ?? options.defaultNodeWidth ?? 180;
    const height = (n: N) =>
      n.measured?.height ?? n.height ?? options.defaultNodeHeight ?? 64;
    const left = (n: N) =>
      n.position.x - (n.origin?.[0] ?? options.nodeOrigin?.[0] ?? 0) * width(n);
    const top = (n: N) =>
      n.position.y -
      (n.origin?.[1] ?? options.nodeOrigin?.[1] ?? 0) * height(n);
    for (const [i, n] of nodes.entries()) {
      let x = left(n),
        y = top(n);
      if (n.parentId) {
        const seen = new Set([n.id]);
        for (let p = n.parentId; p && !seen.has(p); ) {
          seen.add(p);
          const parent = byId.get(p);
          if (!parent) break;
          x += left(parent);
          y += top(parent);
          p = parent.parentId ?? "";
        }
      }
      const b = {
        id: i,
        x,
        y,
        width: width(n),
        height: height(n),
        permeable: groups.has(n.id),
      };
      boxes.set(n.id, b);
      const old = this.#boxes.get(n.id);
      if (
        !old ||
        old.x !== x ||
        old.y !== y ||
        old.width !== b.width ||
        old.height !== b.height ||
        old.permeable !== b.permeable
      ) {
        moved.add(n.id);
        if (!b.permeable) changed.push(b);
      }
    }
    const sceneChanged = moved.size > 0 || this.#boxes.size !== boxes.size;
    const requests: FixedEdgeRequest[] = [];
    const next = new Map<string, CachedEdge>();
    const keys = new Map<number, string>();
    const out = edges.slice();
    for (const [i, e] of edges.entries()) {
      const src = boxes.get(e.source),
        tgt = boxes.get(e.target);
      const start = src
        ? endpoint(
            byId.get(e.source)!,
            src,
            "source",
            e.sourceHandle ?? null,
            options,
          )
        : {};
      const end = tgt
        ? endpoint(
            byId.get(e.target)!,
            tgt,
            "target",
            e.targetHandle ?? null,
            options,
          )
        : {};
      const key = JSON.stringify([
        e.source,
        e.target,
        e.sourceHandle,
        e.targetHandle,
        start,
        end,
        !!src,
        !!tgt,
      ]);
      if (seed) {
        const d = e.data as Partial<FlowEdgeOrthelData> | undefined;
        if (
          src &&
          tgt &&
          d?.orthelPath &&
          d.orthelPoints?.length &&
          d.orthelLabelPos &&
          (!start.port ||
            (d.orthelPoints[0]?.x === start.port.x &&
              d.orthelPoints[0]?.y === start.port.y)) &&
          (!end.port ||
            (d.orthelPoints.at(-1)?.x === end.port.x &&
              d.orthelPoints.at(-1)?.y === end.port.y))
        ) {
          const geometry = {
            orthelPoints: d.orthelPoints,
            orthelPath: d.orthelPath,
            orthelLabelPos: d.orthelLabelPos,
            orthelWasReversed: !!d.orthelWasReversed,
          };
          next.set(e.id, { key, input: e, output: e, geometry });
        }
        continue;
      }
      const old = this.#edges.get(e.id);
      if (
        this.#settings === settings &&
        old?.key === key &&
        !moved.has(e.source) &&
        !moved.has(e.target) &&
        !(old.geometry.orthelPoints.length === 0 && sceneChanged) &&
        !changed.some((b) => intersects(old.geometry.orthelPoints, b))
      ) {
        const output =
          e === old.input || e === old.output
            ? (old.output as E)
            : { ...e, data: { ...e.data, ...old.geometry } };
        out[i] = output;
        next.set(e.id, { ...old, input: e, output });
        continue;
      }
      keys.set(i, key);
      if (src && tgt)
        requests.push({
          id: i,
          ...(old &&
            this.#settings === settings &&
            old.input.source === e.source &&
            old.input.target === e.target &&
            old.input.sourceHandle === e.sourceHandle &&
            old.input.targetHandle === e.targetHandle && {
              previousPoints: old.geometry.orthelPoints,
            }),
          sourceNode: src.id,
          targetNode: tgt.id,
          ...(start.side && { sourceSide: start.side }),
          ...(start.port && { sourcePort: start.port }),
          ...(end.side && { targetSide: end.side }),
          ...(end.port && { targetPort: end.port }),
        });
    }
    const routes = requests.length
      ? routeFixedNodes([...boxes.values()], requests, options)
      : [];
    const points = new Map(routes.map((r) => [r.id, r.points]));
    for (const [i, key] of keys) {
      const e = edges[i]!,
        pts = points.get(i) ?? [];
      const geometry = {
        orthelPoints: pts,
        orthelPath: pointsToSvgPath(pts, radius),
        orthelLabelPos: edgeMidpoint(pts),
        orthelWasReversed: false,
      };
      const output = { ...e, data: { ...e.data, ...geometry } };
      out[i] = output;
      next.set(e.id, { key, input: e, output, geometry });
    }
    this.#edges = next;
    this.#boxes = boxes;
    this.#settings = settings;
    return out;
  }
}

export function routeReactFlowEdges<
  N extends FlowNodeLike,
  E extends FlowEdgeLike,
>(
  nodes: readonly N[],
  edges: readonly E[],
  options: RouteReactFlowEdgesOptions = {},
): E[] {
  return new FlowRoutingSession().route(nodes, edges, options);
}
