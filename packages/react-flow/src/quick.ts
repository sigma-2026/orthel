import {
  clipEdgeToShape,
  edgeMidpoint,
  initOrthel,
  pointsToSvgPath,
  routeFixedNodes,
  toPreviousLayout,
  type FixedEdgeRequest,
  type FixedNodeBox,
  type FixedRouterOptions,
  type LayoutRunner,
  type NodeBox,
  type NodeShape,
  type OrthelEngine,
  type Point,
  type WasmSource,
} from "orthel";
import { applyFlowResult, buildFlowGraph, toOrthelOptions } from "./adapter.js";
import { StableIdRegistry } from "./id-registry.js";
import { FlowLayoutSession } from "./session.js";
import type {
  FlowEdgeLike,
  FlowEdgeOrthelData,
  FlowLayoutOptions,
  FlowLayoutOutput,
  FlowNodeLike,
} from "./types.js";

/**
 * One-call drop-in layout function for React Flow / Vue Flow (`dagre` replacement).
 *
 * - Pass a `FlowLayoutSession` to automatically preserve Mental-Map stability across edits.
 * - Pass a stateless `OrthelEngine` / `LayoutRunner` for pure one-shot layout.
 * - Accepts native directions (`"right" | "down" | "left" | "up"`) as well as
 *   classic `dagre` `rankdir` aliases (`"LR" | "TB" | "RL" | "BT"`).
 */
export function layoutReactFlow<N extends FlowNodeLike, E extends FlowEdgeLike>(
  runnerOrSession: LayoutRunner | FlowLayoutSession,
  flowNodes: readonly N[],
  flowEdges: readonly E[],
  options: FlowLayoutOptions = {},
): FlowLayoutOutput<N, E> {
  if (runnerOrSession instanceof FlowLayoutSession) {
    return runnerOrSession.layout(flowNodes, flowEdges, options);
  }
  const idRegistry = new StableIdRegistry();
  const translation = buildFlowGraph(flowNodes, flowEdges, idRegistry, undefined, options);
  const result = runnerOrSession.layout(translation.graph, toOrthelOptions(options));
  const snapshot = toPreviousLayout(result);
  const { nodes, edges } = applyFlowResult(flowNodes, flowEdges, result, translation, options);
  return { nodes, edges, result, snapshot };
}

export interface ReactFlowLayouter {
  /** Lay out React Flow / Vue Flow nodes & edges with automatic Mental-Map tracking. */
  layout<N extends FlowNodeLike, E extends FlowEdgeLike>(
    nodes: readonly N[],
    edges: readonly E[],
    options?: FlowLayoutOptions,
  ): FlowLayoutOutput<N, E>;
  /** Clear stored Mental-Map history (e.g., when switching documents). */
  reset(): void;
  /** Clear both Mental-Map history and tracked string-to-numeric ID mappings. */
  resetAll(): void;
  /** Underlying instantiated `OrthelEngine`. */
  readonly engine: OrthelEngine;
  /** Underlying stateful `FlowLayoutSession`. */
  readonly session: FlowLayoutSession;
}

/**
 * One-line async factory for React Flow / Vue Flow: instantiates `orthel.wasm`
 * and returns a ready-to-use layouter with automatic Mental-Map tracking.
 *
 * @example
 * ```ts
 * import orthelWasmUrl from "orthel/wasm?url";
 * import { createReactFlowLayout } from "@orthel/react-flow";
 *
 * const orthel = await createReactFlowLayout(fetch(orthelWasmUrl), { direction: "LR" });
 * const { nodes, edges } = orthel.layout(rfNodes, rfEdges);
 * ```
 */
export async function createReactFlowLayout(
  wasmSource: WasmSource,
  defaultOptions: FlowLayoutOptions = {},
): Promise<ReactFlowLayouter> {
  const engine = await initOrthel(wasmSource);
  const session = new FlowLayoutSession(engine, defaultOptions);
  return {
    layout: (nodes, edges, options) => session.layout(nodes, edges, options),
    reset: () => session.reset(),
    resetAll: () => session.resetAll(),
    engine,
    session,
  };
}

export interface OrthelEdgeRenderInfo {
  path: string;
  labelX: number;
  labelY: number;
  points: Point[];
  wasReversed: boolean;
}

export interface OrthelEdgePathOptions {
  /** Rounded corner radius when re-rendering clipped polylines. Default: `8`. */
  cornerRadius?: number;
  /** Optional target node shape (`"diamond" | "ellipse" | "pill"`) for exact contour clipping. */
  targetShape?: NodeShape;
  /** Target node bounding box required when `targetShape` is set. */
  targetBox?: NodeBox;
  /** Optional source node shape (`"diamond" | "ellipse" | "pill"`) for exact contour clipping. */
  sourceShape?: NodeShape;
  /** Source node bounding box required when `sourceShape` is set. */
  sourceBox?: NodeBox;
}

/**
 * Extract precomputed orthogonal SVG path & obstacle-free label coordinates from a
 * laid-out React Flow edge inside a custom `<BaseEdge />` component.
 * Optionally clips source/target endpoints to non-rectangular node contours.
 * Returns `null` if the edge has not yet been laid out by orthel.
 */
export function getOrthelEdgePath(
  edge: {
    data?: Partial<FlowEdgeOrthelData> & Record<string, unknown>;
  },
  options: OrthelEdgePathOptions = {},
): OrthelEdgeRenderInfo | null {
  let path = edge.data?.orthelPath;
  if (typeof path !== "string" || path.length === 0) {
    return null;
  }
  let points = edge.data?.orthelPoints ?? [];
  let clipped = false;
  if (options.sourceShape && options.sourceBox && points.length >= 2) {
    points = clipEdgeToShape(points, options.sourceShape, options.sourceBox, "source");
    clipped = true;
  }
  if (options.targetShape && options.targetBox && points.length >= 2) {
    points = clipEdgeToShape(points, options.targetShape, options.targetBox, "target");
    clipped = true;
  }
  if (clipped) {
    path = pointsToSvgPath(points, options.cornerRadius ?? 8);
  }
  const labelPos = edge.data?.orthelLabelPos ?? { x: 0, y: 0 };
  return {
    path,
    labelX: labelPos.x,
    labelY: labelPos.y,
    points,
    wasReversed: Boolean(edge.data?.orthelWasReversed),
  };
}

export interface RouteReactFlowEdgesOptions extends FixedRouterOptions {
  /** Fallback node width when a node lacks explicit dimensions. Default: `180`. */
  defaultNodeWidth?: number;
  /** Fallback node height when a node lacks explicit dimensions. Default: `64`. */
  defaultNodeHeight?: number;
  /** Rounded corner radius for generated `orthelPath` SVG strings. Default: `8`. */
  cornerRadius?: number;
}

/**
 * Reroute React Flow / Vue Flow edges around fixed-position nodes at 60fps during
 * interactive node dragging — without moving any nodes or triggering a full relayout.
 */
export function routeReactFlowEdges<N extends FlowNodeLike, E extends FlowEdgeLike>(
  flowNodes: readonly N[],
  flowEdges: readonly E[],
  options: RouteReactFlowEdgesOptions = {},
): E[] {
  const defaultW = options.defaultNodeWidth ?? 180;
  const defaultH = options.defaultNodeHeight ?? 64;
  const cornerRadius = options.cornerRadius ?? 8;

  const idToNum = new Map<string, number>();
  const nodeById = new Map<string, N>();
  for (const n of flowNodes) nodeById.set(n.id, n);

  const absPosCache = new Map<string, Point>();
  const getAbsPos = (node: N): Point => {
    const cached = absPosCache.get(node.id);
    if (cached) return cached;
    let x = node.position?.x ?? 0;
    let y = node.position?.y ?? 0;
    const seen = new Set<string>([node.id]);
    let curParent = node.parentId;
    while (curParent && !seen.has(curParent)) {
      seen.add(curParent);
      const p = nodeById.get(curParent);
      if (!p) break;
      x += p.position?.x ?? 0;
      y += p.position?.y ?? 0;
      curParent = p.parentId;
    }
    const pt = { x, y };
    absPosCache.set(node.id, pt);
    return pt;
  };

  const boxes: FixedNodeBox[] = flowNodes.map((n, idx) => {
    const numId = idx + 1;
    idToNum.set(n.id, numId);
    const width = n.measured?.width ?? n.width ?? defaultW;
    const height = n.measured?.height ?? n.height ?? defaultH;
    const abs = getAbsPos(n);
    return {
      id: numId,
      x: abs.x,
      y: abs.y,
      width,
      height,
    };
  });

  const requests: FixedEdgeRequest[] = [];
  const edgeIdxByReq = new Map<number, number>();
  flowEdges.forEach((e, idx) => {
    const src = idToNum.get(e.source);
    const tgt = idToNum.get(e.target);
    if (src === undefined || tgt === undefined) return;
    const reqId = idx + 1;
    edgeIdxByReq.set(reqId, idx);
    requests.push({ id: reqId, sourceNode: src, targetNode: tgt });
  });

  const routed = routeFixedNodes(boxes, requests, options);
  const routesByEdgeIdx = new Map<number, Point[]>();
  for (const r of routed) {
    const eIdx = edgeIdxByReq.get(r.id);
    if (eIdx !== undefined) routesByEdgeIdx.set(eIdx, r.points);
  }

  return flowEdges.map((edge, idx) => {
    const pts = routesByEdgeIdx.get(idx);
    if (!pts || pts.length === 0) return edge;
    return {
      ...edge,
      data: {
        ...(edge.data ?? {}),
        orthelPoints: pts,
        orthelPath: pointsToSvgPath(pts, cornerRadius),
        orthelLabelPos: edgeMidpoint(pts),
        orthelWasReversed: false,
      },
    };
  });
}
