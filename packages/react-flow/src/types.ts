import type {
  Direction,
  LabelPlacement,
  OrthelOptions,
  OrthelResult,
  Point,
  PortConstraint,
  PortSide,
  PreviousLayout,
} from "orthel";

/**
 * Flow direction accepting both native orthel names (`"right" | "down" | "left" | "up"`)
 * and classic `dagre` `rankdir` aliases (`"LR" | "TB" | "RL" | "BT"`) for drop-in migration.
 */
export type FlowDirection = Direction | "LR" | "TB" | "RL" | "BT";

/** Matches React Flow / Vue Flow `Position` enum string values. */
export type FlowHandlePosition = "left" | "right" | "top" | "bottom";

export interface FlowHandleLike {
  id?: string | null;
  /** Native React Flow handle geometry, when supplied on a node (e.g. SSR). */
  type?: "source" | "target";
  position?: FlowHandlePosition;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  side?: PortSide;
  order?: number;
  offsetX?: number;
  offsetY?: number;
}

export interface FlowNodeLike {
  id: string;
  position: { x: number; y: number };
  width?: number | null;
  height?: number | null;
  style?: object;
  measured?: { width?: number; height?: number };
  parentId?: string;
  origin?: readonly [number, number];
  sourcePosition?: FlowHandlePosition | string;
  targetPosition?: FlowHandlePosition | string;
  /** Optional explicit handles mapped directly to `OrthelPort`s. */
  handles?: readonly FlowHandleLike[];
  /** Optional port arrangement constraint for this node's handles. */
  portConstraint?: PortConstraint;
}

export interface FlowEdgeLike {
  id: string;
  source: string;
  target: string;
  sourceHandle?: string | null;
  targetHandle?: string | null;
  /** Optional edge label width for obstacle-avoiding placement in `orthel-core`. */
  labelWidth?: number;
  /** Optional edge label height for obstacle-avoiding placement in `orthel-core`. */
  labelHeight?: number;
  /** Optional edge label placement preference (`"center" | "head" | "tail"`). */
  labelPlacement?: LabelPlacement;
  data?: Record<string, unknown>;
}

export interface FlowLayoutOptions extends Omit<OrthelOptions, "direction"> {
  /** Primary flow direction (accepts `"right"|"down"|"left"|"up"` or dagre `"LR"|"TB"|"RL"|"BT"`). */
  direction?: FlowDirection;
  /** Fallback node width when neither `measured.width` nor `width` is set. Default: 180. */
  defaultNodeWidth?: number;
  /** React Flow canvas default origin, overridden by node.origin. */
  nodeOrigin?: readonly [number, number];
  /** Fallback node height when neither `measured.height` nor `height` is set. Default: 64. */
  defaultNodeHeight?: number;
  /** Corner radius used when generating `edge.data.orthelPath`. Default: 8. */
  edgeCornerRadius?: number;
  /**
   * Automatically set `sourcePosition` and `targetPosition` on laid-out leaf nodes
   * to match the active flow direction (same convention as React Flow's dagre example).
   * Default: `true`.
   */
  assignHandlePositions?: boolean;
}

export interface FlowEdgeOrthelData {
  orthelPoints: Point[];
  orthelPath: string;
  orthelLabelPos: Point;
  orthelWasReversed: boolean;
}

export interface FlowLayoutOutput<N extends FlowNodeLike, E extends FlowEdgeLike> {
  nodes: N[];
  edges: Array<E & { data: Record<string, unknown> & FlowEdgeOrthelData }>;
  result: OrthelResult;
  /** Snapshot captured from this pass for low-churn Mental-Map updates. */
  snapshot: PreviousLayout;
}
