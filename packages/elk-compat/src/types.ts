export interface ElkCompatLabel {
  id?: string;
  text?: string;
  width?: number;
  height?: number;
  x?: number;
  y?: number;
  layoutOptions?: Record<string, string | number>;
}

export interface ElkCompatPort {
  id: string;
  x?: number;
  y?: number;
  labels?: ElkCompatLabel[];
  layoutOptions?: Record<string, string | number>;
}

export interface ElkCompatSection {
  id: string;
  startPoint: { x: number; y: number };
  endPoint: { x: number; y: number };
  bendPoints?: Array<{ x: number; y: number }>;
}

export interface ElkCompatEdge {
  id: string;
  sources: string[];
  targets: string[];
  sections?: ElkCompatSection[];
  junctionPoints?: Array<{ x: number; y: number }>;
  labels?: ElkCompatLabel[];
  layoutOptions?: Record<string, string | number>;
}

export interface ElkCompatNode {
  id: string;
  width?: number;
  height?: number;
  x?: number;
  y?: number;
  labels?: ElkCompatLabel[];
  ports?: ElkCompatPort[];
  children?: ElkCompatNode[];
  edges?: ElkCompatEdge[];
  layoutOptions?: Record<string, string | number>;
}
