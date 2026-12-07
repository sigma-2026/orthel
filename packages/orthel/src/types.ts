export type Direction = "right" | "down" | "left" | "up";

export type PortSide = "auto" | "north" | "east" | "south" | "west";

export type PortConstraint = "free" | "fixedSide" | "fixedOrder" | "fixedPosition";

export type PlacementStrategy = "balanced" | "compact";

export type LayeringStrategy = "networkSimplex" | "longestPath";

export type LayoutAlgorithm = "layered" | "tree" | "force";

export interface Point {
  x: number;
  y: number;
}

export interface OrthelNode {
  /** Stable numeric ID (map string IDs via `StableIdRegistry` or your adapter). */
  id: number;
  width: number;
  height: number;
  groupId?: number;
  portConstraint?: PortConstraint;
  layerHint?: number;
}

export interface OrthelPort {
  id: number;
  /** Index into `OrthelGraph.nodes`. */
  nodeIndex: number;
  side?: PortSide;
  order?: number;
  offsetX?: number;
  offsetY?: number;
}

export interface OrthelGroup {
  id: number;
  parentGroup?: number;
}

export interface OrthelEdge {
  id: number;
  /** Index into `OrthelGraph.nodes`. */
  sourceNode: number;
  /** Optional index into `OrthelGraph.ports`. */
  sourcePort?: number;
  /** Index into `OrthelGraph.nodes`. */
  targetNode: number;
  /** Optional index into `OrthelGraph.ports`. */
  targetPort?: number;
  /** Optional edge label width (`0` or omitted when unlabeled). */
  labelWidth?: number;
  /** Optional edge label height (`0` or omitted when unlabeled). */
  labelHeight?: number;
}

export interface PreviousNodePos {
  nodeId: number;
  x: number;
  y: number;
  layer: number;
  order: number;
}

export interface PreviousLayout {
  nodes: PreviousNodePos[];
}

export interface OrthelGraph {
  nodes: OrthelNode[];
  ports?: OrthelPort[];
  edges: OrthelEdge[];
  /** Optional compound group hierarchy descriptors for multi-level nested containers. */
  groups?: OrthelGroup[];
  previousLayout?: PreviousLayout;
}

export interface OrthelOptions {
  direction?: Direction;
  nodeSpacing?: number;
  layerSpacing?: number;
  edgeSpacing?: number;
  padding?: number;
  groupPadding?: number;
  /** Mental-Map stability weight in [0, 1]. Default: 0.65. */
  stabilityWeight?: number;
  crossingSweeps?: number;
  /** Stage 4 coordinate assignment strategy. Default: `"balanced"` (Brandes–Köpf). */
  placementStrategy?: PlacementStrategy;
  /** Stage 2 layering strategy (layered algorithm). Default: `"networkSimplex"` (Gansner et al. 1993). */
  layeringStrategy?: LayeringStrategy;
  /** High-level layout algorithm. Default: `"layered"`. */
  algorithm?: LayoutAlgorithm;
}

/** Canonical defaults matching `orthel_core::LayoutOptions::default()`. */
export const DEFAULT_OPTIONS: Required<OrthelOptions> = Object.freeze({
  direction: "right",
  nodeSpacing: 32,
  layerSpacing: 64,
  edgeSpacing: 12,
  padding: 24,
  groupPadding: 20,
  stabilityWeight: 0.65,
  crossingSweeps: 8,
  placementStrategy: "balanced",
  layeringStrategy: "networkSimplex",
  algorithm: "layered",
});

export interface NodePlacement {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
  layer: number;
  order: number;
}

export interface PortPlacement {
  id: number;
  nodeIndex: number;
  side: PortSide;
  x: number;
  y: number;
}

export interface EdgeRoute {
  id: number;
  points: Point[];
  wasReversed: boolean;
  /** Placed top-left label coordinate when the edge requested a non-zero label box. */
  labelPos?: Point;
}

export interface GroupBounds {
  groupId: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface LayoutMetrics {
  layerCount: number;
  reversedEdges: number;
  crossings: number;
  meanDisplacement: number;
}

export interface OrthelResult {
  width: number;
  height: number;
  nodes: NodePlacement[];
  ports: PortPlacement[];
  edges: EdgeRoute[];
  groups: GroupBounds[];
  metrics: LayoutMetrics;
}

/**
 * Minimal layout execution contract implemented by `OrthelEngine`.
 *
 * Adapters (`@orthel/elk-compat`, `@orthel/react-flow`) depend on this interface
 * rather than the concrete WASM class so alternative backends and test doubles
 * plug in cleanly.
 */
export interface LayoutRunner {
  layout(graph: OrthelGraph, options?: OrthelOptions): OrthelResult;
}

/**
 * Asynchronous layout execution contract implemented by `OrthelWorkerClient`
 * for zero-copy `Transferable ArrayBuffer` off-main-thread execution.
 */
export interface AsyncLayoutRunner {
  layout(graph: OrthelGraph, options?: OrthelOptions): Promise<OrthelResult>;
}
