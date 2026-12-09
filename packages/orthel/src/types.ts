export type Direction = "right" | "down" | "left" | "up";

export type PortSide = "auto" | "north" | "east" | "south" | "west";

export type PortConstraint = "free" | "fixedSide" | "fixedOrder" | "fixedPosition" | "fixedRatio";

export type LabelPlacement = "center" | "head" | "tail";

export type PlacementStrategy = "balanced" | "compact";

export type LayeringStrategy = "networkSimplex" | "longestPath";

export type ResolvedLayoutAlgorithm = "layered" | "tree" | "force";

export type LayoutAlgorithm = ResolvedLayoutAlgorithm | "auto";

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
  /** Default: "fixedOrder". In portless DAGs, "free" also permits a side elbow at this node. */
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
  /** Optional preferred edge label anchor position (`"center"` | `"head"` | `"tail"`). */
  labelPlacement?: LabelPlacement;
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
  /** Optional independent top padding for group containers (e.g. header bar). `0` uses `groupPadding`. */
  groupPaddingTop?: number;
  /** Optional target `width / height` aspect ratio for 2D disconnected-component packing (`0` = 1D stack). */
  aspectRatio?: number;
  /** Preserve input node declaration order within every layer during crossing minimization. */
  preserveModelOrder?: boolean;
  /** Mental-Map stability weight in [0, 1]. Default: 0.65. */
  stabilityWeight?: number;
  crossingSweeps?: number;
  /** Placement strategy. In tree mode, "compact" also tests narrower sibling orders on unconstrained first layouts. Default: `"balanced"` (Brandes–Köpf). */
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
  groupPaddingTop: 0,
  aspectRatio: 0,
  preserveModelOrder: false,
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
 * Zero-object-allocation Structure-of-Arrays (SoA) TypedArray view of an `OTHL` v1
 * layout response. Ideal for WebGL / Canvas2D / WebGPU renderers and 1,000+ node graphs
 * where allocating thousands of `{ x, y }` JS point objects causes GC pressure.
 */
export interface OrthelResultView {
  width: number;
  height: number;
  nodeCount: number;
  portCount: number;
  edgeCount: number;
  groupCount: number;
  metrics: LayoutMetrics;
  /** Node IDs (`length === nodeCount`). */
  nodeIds: Uint32Array;
  /** Interleaved `[x, y, width, height, ...]` (`length === nodeCount * 4`). */
  nodeBoxes: Float32Array;
  /** Assigned layer index per node (`length === nodeCount`). */
  nodeLayers: Uint32Array;
  /** Assigned in-layer order per node (`length === nodeCount`). */
  nodeOrders: Uint32Array;
  /** Port IDs (`length === portCount`). */
  portIds: Uint32Array;
  /** Owning node index per port (`length === portCount`). */
  portNodeIndices: Uint32Array;
  /** Numeric `PortSide` code per port (`0=auto, 1=north, 2=east, 3=south, 4=west`). */
  portSides: Uint8Array;
  /** Interleaved `[x, y, ...]` port positions (`length === portCount * 2`). */
  portCoords: Float32Array;
  /** Edge IDs (`length === edgeCount`). */
  edgeIds: Uint32Array;
  /** Bitmask per edge (`RESP_EDGE_FLAG_REVERSED`, `RESP_EDGE_FLAG_LABEL_POS`). */
  edgeFlags: Uint32Array;
  /** Prefix-sum point offsets per edge (`length === edgeCount + 1`). Edge `i` uses points `[offsets[i]..offsets[i+1])`. */
  edgePointOffsets: Uint32Array;
  /** Interleaved `[x, y, ...]` polyline vertices across all edges (`length === totalPoints * 2`). */
  edgePoints: Float32Array;
  /** Interleaved `[x, y, ...]` label top-left positions (`NaN` when unlabeled; `length === edgeCount * 2`). */
  edgeLabelPositions: Float32Array;
  /** Group IDs (`length === groupCount`). */
  groupIds: Uint32Array;
  /** Interleaved `[x, y, width, height, ...]` group bounding boxes (`length === groupCount * 4`). */
  groupBoxes: Float32Array;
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
