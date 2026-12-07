import type {
  OrthelOptions,
  OrthelResult,
  Point,
  PortConstraint,
  PortSide,
  PreviousLayout,
} from "orthel";

export interface FlowHandleLike {
  id: string;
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
  style?: Record<string, unknown>;
  measured?: { width?: number; height?: number };
  parentId?: string;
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
  data?: Record<string, unknown>;
}

export interface FlowLayoutOptions extends OrthelOptions {
  /** Fallback node width when neither `measured.width` nor `width` is set. Default: 180. */
  defaultNodeWidth?: number;
  /** Fallback node height when neither `measured.height` nor `height` is set. Default: 64. */
  defaultNodeHeight?: number;
  /** Corner radius used when generating `edge.data.orthelPath`. Default: 8. */
  edgeCornerRadius?: number;
}

export interface FlowEdgeOrthelData {
  orthelPoints: Point[];
  orthelPath: string;
  orthelLabelPos: Point;
}

export interface FlowLayoutOutput<N extends FlowNodeLike, E extends FlowEdgeLike> {
  nodes: N[];
  edges: Array<E & { data: Record<string, unknown> & FlowEdgeOrthelData }>;
  result: OrthelResult;
  /** Snapshot captured from this pass for low-churn Mental-Map updates. */
  snapshot: PreviousLayout;
}
