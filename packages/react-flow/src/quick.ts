import {
  clipEdgeToShape,
  initOrthel,
  pointsToSvgPath,
  toPreviousLayout,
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

function isWasmSource(value: unknown): value is WasmSource {
  return (
    value instanceof WebAssembly.Module ||
    value instanceof Response ||
    value instanceof Promise ||
    ArrayBuffer.isView(value) ||
    value instanceof ArrayBuffer
  );
}

/**
 * One-line async factory for React Flow / Vue Flow: instantiates `orthel.wasm`
 * (automatically resolving the bundled WASM when `wasmSource` is omitted) and
 * returns a ready-to-use layouter with automatic Mental-Map tracking.
 *
 * @example
 * ```ts
 * import { createReactFlowLayout } from "@orthel/react-flow";
 *
 * const orthel = await createReactFlowLayout({ direction: "LR" });
 * const { nodes, edges } = orthel.layout(rfNodes, rfEdges);
 * ```
 */
export async function createReactFlowLayout(
  defaultOptions?: FlowLayoutOptions,
): Promise<ReactFlowLayouter>;
export async function createReactFlowLayout(
  wasmSource: WasmSource,
  defaultOptions?: FlowLayoutOptions,
): Promise<ReactFlowLayouter>;
export async function createReactFlowLayout(
  sourceOrOptions?: WasmSource | FlowLayoutOptions,
  maybeOptions: FlowLayoutOptions = {},
): Promise<ReactFlowLayouter> {
  const hasSource = sourceOrOptions !== undefined && isWasmSource(sourceOrOptions);
  const wasmSource = hasSource ? sourceOrOptions : undefined;
  const defaultOptions = hasSource
    ? maybeOptions
    : ((sourceOrOptions as FlowLayoutOptions | undefined) ?? {});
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
