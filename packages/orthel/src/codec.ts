import { OrthelError } from "./errors.js";
import {
  DIRECTION_TO_U32,
  FLAG_ALGO_FORCE,
  FLAG_ALGO_TREE,
  FLAG_COMPACT_PLACEMENT,
  FLAG_HAS_EDGE_LABELS,
  FLAG_HAS_GROUPS,
  FLAG_LONGEST_PATH_LAYERING,
  NONE_U32,
  OTHL_MAGIC,
  OTHL_VERSION,
  PORT_CONSTRAINT_TO_U32,
  PORT_SIDE_TO_U32,
  REQ_EDGE_BYTES,
  REQ_EDGE_LABEL_BYTES,
  REQ_GROUP_BYTES,
  REQ_HEADER_BYTES,
  REQ_NODE_BYTES,
  REQ_OPTIONS_BYTES,
  REQ_PORT_BYTES,
  REQ_PREV_NODE_BYTES,
  RESP_EDGE_FLAG_LABEL_POS,
  RESP_EDGE_FLAG_REVERSED,
  RESP_EDGE_HEADER_BYTES,
  RESP_GROUP_BYTES,
  RESP_HEADER_BYTES,
  RESP_LABEL_POS_BYTES,
  RESP_NODE_BYTES,
  RESP_POINT_BYTES,
  RESP_PORT_BYTES,
  U32_TO_DIRECTION,
  U32_TO_PORT_CONSTRAINT,
  U32_TO_PORT_SIDE,
} from "./protocol.js";
import {
  DEFAULT_OPTIONS,
  type EdgeRoute,
  type GroupBounds,
  type NodePlacement,
  type OrthelEdge,
  type OrthelGraph,
  type OrthelGroup,
  type OrthelNode,
  type OrthelOptions,
  type OrthelPort,
  type OrthelResult,
  type Point,
  type PortPlacement,
  type PreviousNodePos,
} from "./types.js";

export { NONE_U32, OTHL_MAGIC, OTHL_VERSION } from "./protocol.js";

class BinaryWriter {
  readonly #buffer: ArrayBuffer;
  readonly #view: DataView;
  #offset = 0;

  constructor(byteLength: number) {
    this.#buffer = new ArrayBuffer(byteLength);
    this.#view = new DataView(this.#buffer);
  }

  u32(value: number): void {
    this.#view.setUint32(this.#offset, value >>> 0, true);
    this.#offset += 4;
  }

  f32(value: number): void {
    this.#view.setFloat32(this.#offset, value, true);
    this.#offset += 4;
  }

  toUint8Array(): Uint8Array {
    return new Uint8Array(this.#buffer);
  }
}

class BinaryReader {
  readonly #view: DataView;
  #offset = 0;

  constructor(bytes: Uint8Array) {
    this.#view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }

  ensureBytes(count: number): void {
    if (count < 0 || this.#offset + count > this.#view.byteLength) {
      throw new OrthelError(
        "TRUNCATED_BUFFER",
        `orthel: unexpected end of OTHL response (need ${count} bytes at offset ${this.#offset})`,
      );
    }
  }

  u32(): number {
    this.ensureBytes(4);
    const v = this.#view.getUint32(this.#offset, true);
    this.#offset += 4;
    return v;
  }

  f32(): number {
    this.ensureBytes(4);
    const v = this.#view.getFloat32(this.#offset, true);
    this.#offset += 4;
    return v;
  }
}

/**
 * Encode an `OrthelGraph` + `OrthelOptions` into the flat little-endian `OTHL` v1
 * binary buffer consumed by `orthel-wasm`. Zero JSON serialization overhead.
 */
export function encodeRequest(graph: OrthelGraph, options: OrthelOptions = {}): Uint8Array {
  const ports = graph.ports ?? [];
  const prevNodes = graph.previousLayout?.nodes ?? [];
  const groups = graph.groups ?? [];
  const hasGroups = groups.length > 0;
  const hasEdgeLabels = graph.edges.some((e) => (e.labelWidth ?? 0) > 0 || (e.labelHeight ?? 0) > 0);

  const byteLength =
    REQ_HEADER_BYTES +
    REQ_OPTIONS_BYTES +
    graph.nodes.length * REQ_NODE_BYTES +
    ports.length * REQ_PORT_BYTES +
    graph.edges.length * REQ_EDGE_BYTES +
    prevNodes.length * REQ_PREV_NODE_BYTES +
    (hasGroups ? 4 + groups.length * REQ_GROUP_BYTES : 0) +
    (hasEdgeLabels ? graph.edges.length * REQ_EDGE_LABEL_BYTES : 0);

  const w = new BinaryWriter(byteLength);

  // Header (24 bytes)
  w.u32(OTHL_MAGIC);
  w.u32(OTHL_VERSION);
  w.u32(graph.nodes.length);
  w.u32(ports.length);
  w.u32(graph.edges.length);
  w.u32(prevNodes.length);

  // Options (36 bytes)
  w.u32(DIRECTION_TO_U32[options.direction ?? DEFAULT_OPTIONS.direction]);
  w.f32(options.nodeSpacing ?? DEFAULT_OPTIONS.nodeSpacing);
  w.f32(options.layerSpacing ?? DEFAULT_OPTIONS.layerSpacing);
  w.f32(options.edgeSpacing ?? DEFAULT_OPTIONS.edgeSpacing);
  w.f32(options.padding ?? DEFAULT_OPTIONS.padding);
  w.f32(options.groupPadding ?? DEFAULT_OPTIONS.groupPadding);
  w.f32(options.stabilityWeight ?? DEFAULT_OPTIONS.stabilityWeight);
  w.u32(options.crossingSweeps ?? DEFAULT_OPTIONS.crossingSweeps);
  let flags =
    (options.placementStrategy ?? DEFAULT_OPTIONS.placementStrategy) === "compact"
      ? FLAG_COMPACT_PLACEMENT
      : 0;
  if ((options.layeringStrategy ?? DEFAULT_OPTIONS.layeringStrategy) === "longestPath") {
    flags |= FLAG_LONGEST_PATH_LAYERING;
  }
  const algo = options.algorithm ?? DEFAULT_OPTIONS.algorithm;
  if (algo === "tree") flags |= FLAG_ALGO_TREE;
  else if (algo === "force") flags |= FLAG_ALGO_FORCE;
  if (hasGroups) flags |= FLAG_HAS_GROUPS;
  if (hasEdgeLabels) flags |= FLAG_HAS_EDGE_LABELS;
  w.u32(flags);

  // Nodes (24 bytes each)
  for (const node of graph.nodes) {
    w.u32(node.id);
    w.f32(node.width);
    w.f32(node.height);
    w.u32(node.groupId ?? NONE_U32);
    w.u32(PORT_CONSTRAINT_TO_U32[node.portConstraint ?? "fixedOrder"]);
    w.u32(node.layerHint ?? NONE_U32);
  }

  // Ports (24 bytes each)
  for (const port of ports) {
    w.u32(port.id);
    w.u32(port.nodeIndex);
    w.u32(PORT_SIDE_TO_U32[port.side ?? "auto"]);
    w.u32(port.order ?? 0);
    w.f32(port.offsetX ?? 0);
    w.f32(port.offsetY ?? 0);
  }

  // Edges (20 bytes each)
  for (const edge of graph.edges) {
    w.u32(edge.id);
    w.u32(edge.sourceNode);
    w.u32(edge.sourcePort ?? NONE_U32);
    w.u32(edge.targetNode);
    w.u32(edge.targetPort ?? NONE_U32);
  }

  // PreviousLayout hints (20 bytes each)
  for (const prev of prevNodes) {
    w.u32(prev.nodeId);
    w.f32(prev.x);
    w.f32(prev.y);
    w.u32(prev.layer);
    w.u32(prev.order);
  }

  // Optional compound group hierarchy section (FLAG_HAS_GROUPS)
  if (hasGroups) {
    w.u32(groups.length);
    for (const g of groups) {
      w.u32(g.id);
      w.u32(g.parentGroup ?? NONE_U32);
    }
  }

  // Optional edge label dimensions section (FLAG_HAS_EDGE_LABELS)
  if (hasEdgeLabels) {
    for (const edge of graph.edges) {
      w.f32(edge.labelWidth ?? 0);
      w.f32(edge.labelHeight ?? 0);
    }
  }

  return w.toUint8Array();
}

/**
 * Decode an `OTHL` v1 binary request buffer back into `{ graph, options }`.
 * Useful for worker diagnostics, caching keys, and cross-language ABI tests.
 */
export function decodeRequest(bytes: Uint8Array): {
  graph: OrthelGraph;
  options: Required<OrthelOptions>;
} {
  const r = new BinaryReader(bytes);
  r.ensureBytes(REQ_HEADER_BYTES + REQ_OPTIONS_BYTES);

  const magic = r.u32();
  if (magic !== OTHL_MAGIC) {
    throw new OrthelError(
      "ABI_DECODE_ERROR",
      `orthel: invalid OTHL request magic 0x${magic.toString(16)}`,
    );
  }
  const version = r.u32();
  if (version !== OTHL_VERSION) {
    throw new OrthelError("ABI_MISMATCH", `orthel: unsupported OTHL ABI version ${version}`);
  }

  const nodeCount = r.u32();
  const portCount = r.u32();
  const edgeCount = r.u32();
  const prevCount = r.u32();

  const dirCode = r.u32();
  const direction = U32_TO_DIRECTION[dirCode];
  if (!direction) {
    throw new OrthelError("ABI_DECODE_ERROR", `orthel: invalid direction code ${dirCode}`);
  }
  const nodeSpacing = r.f32();
  const layerSpacing = r.f32();
  const edgeSpacing = r.f32();
  const padding = r.f32();
  const groupPadding = r.f32();
  const stabilityWeight = r.f32();
  const crossingSweeps = r.u32();
  const flags = r.u32();

  const options: Required<OrthelOptions> = {
    direction,
    nodeSpacing,
    layerSpacing,
    edgeSpacing,
    padding,
    groupPadding,
    stabilityWeight,
    crossingSweeps,
    placementStrategy: (flags & FLAG_COMPACT_PLACEMENT) !== 0 ? "compact" : "balanced",
    layeringStrategy: (flags & FLAG_LONGEST_PATH_LAYERING) !== 0 ? "longestPath" : "networkSimplex",
    algorithm:
      (flags & FLAG_ALGO_TREE) !== 0
        ? "tree"
        : (flags & FLAG_ALGO_FORCE) !== 0
          ? "force"
          : "layered",
  };

  r.ensureBytes(nodeCount * REQ_NODE_BYTES);
  const nodes: OrthelNode[] = new Array(nodeCount);
  for (let i = 0; i < nodeCount; i++) {
    const id = r.u32();
    const width = r.f32();
    const height = r.f32();
    const groupRaw = r.u32();
    const pcCode = r.u32();
    const layerRaw = r.u32();
    nodes[i] = {
      id,
      width,
      height,
      ...(groupRaw !== NONE_U32 ? { groupId: groupRaw } : {}),
      portConstraint: U32_TO_PORT_CONSTRAINT[pcCode] ?? "fixedOrder",
      ...(layerRaw !== NONE_U32 ? { layerHint: layerRaw } : {}),
    };
  }

  r.ensureBytes(portCount * REQ_PORT_BYTES);
  const ports: OrthelPort[] = new Array(portCount);
  for (let i = 0; i < portCount; i++) {
    const id = r.u32();
    const nodeIndex = r.u32();
    const sideCode = r.u32();
    const order = r.u32();
    const offsetX = r.f32();
    const offsetY = r.f32();
    ports[i] = {
      id,
      nodeIndex,
      side: U32_TO_PORT_SIDE[sideCode] ?? "auto",
      order,
      offsetX,
      offsetY,
    };
  }

  r.ensureBytes(edgeCount * REQ_EDGE_BYTES);
  const edges: OrthelEdge[] = new Array(edgeCount);
  for (let i = 0; i < edgeCount; i++) {
    const id = r.u32();
    const sourceNode = r.u32();
    const spRaw = r.u32();
    const targetNode = r.u32();
    const tpRaw = r.u32();
    edges[i] = {
      id,
      sourceNode,
      ...(spRaw !== NONE_U32 ? { sourcePort: spRaw } : {}),
      targetNode,
      ...(tpRaw !== NONE_U32 ? { targetPort: tpRaw } : {}),
    };
  }

  let previousLayout: OrthelGraph["previousLayout"];
  if (prevCount > 0) {
    r.ensureBytes(prevCount * REQ_PREV_NODE_BYTES);
    const prevNodes: PreviousNodePos[] = new Array(prevCount);
    for (let i = 0; i < prevCount; i++) {
      prevNodes[i] = {
        nodeId: r.u32(),
        x: r.f32(),
        y: r.f32(),
        layer: r.u32(),
        order: r.u32(),
      };
    }
    previousLayout = { nodes: prevNodes };
  }

  let groups: OrthelGroup[] | undefined;
  if ((flags & FLAG_HAS_GROUPS) !== 0) {
    const groupCount = r.u32();
    r.ensureBytes(groupCount * REQ_GROUP_BYTES);
    groups = new Array(groupCount);
    for (let i = 0; i < groupCount; i++) {
      const id = r.u32();
      const parentRaw = r.u32();
      groups[i] = {
        id,
        ...(parentRaw !== NONE_U32 ? { parentGroup: parentRaw } : {}),
      };
    }
  }

  if ((flags & FLAG_HAS_EDGE_LABELS) !== 0) {
    r.ensureBytes(edgeCount * REQ_EDGE_LABEL_BYTES);
    for (let i = 0; i < edgeCount; i++) {
      const lw = r.f32();
      const lh = r.f32();
      if (lw > 0 || lh > 0) {
        edges[i]!.labelWidth = lw;
        edges[i]!.labelHeight = lh;
      }
    }
  }

  return {
    graph: {
      nodes,
      ...(ports.length > 0 ? { ports } : {}),
      edges,
      ...(groups && groups.length > 0 ? { groups } : {}),
      ...(previousLayout ? { previousLayout } : {}),
    },
    options,
  };
}

/**
 * Decode an `OTHL` v1 binary response produced by `orthel-wasm` into `OrthelResult`.
 */
export function decodeResponse(bytes: Uint8Array): OrthelResult {
  const r = new BinaryReader(bytes);
  r.ensureBytes(RESP_HEADER_BYTES);

  const magic = r.u32();
  if (magic !== OTHL_MAGIC) {
    throw new OrthelError(
      "INVALID_RESPONSE",
      `orthel: invalid OTHL magic 0x${magic.toString(16)}`,
    );
  }
  const version = r.u32();
  if (version !== OTHL_VERSION) {
    throw new OrthelError("ABI_MISMATCH", `orthel: unsupported OTHL ABI version ${version}`);
  }

  const width = r.f32();
  const height = r.f32();
  const nodeCount = r.u32();
  const portCount = r.u32();
  const edgeCount = r.u32();
  const groupCount = r.u32();

  const metrics = {
    layerCount: r.u32(),
    reversedEdges: r.u32(),
    crossings: r.u32(),
    meanDisplacement: r.f32(),
  };

  r.ensureBytes(nodeCount * RESP_NODE_BYTES);
  const nodes: NodePlacement[] = new Array(nodeCount);
  for (let i = 0; i < nodeCount; i++) {
    nodes[i] = {
      id: r.u32(),
      x: r.f32(),
      y: r.f32(),
      width: r.f32(),
      height: r.f32(),
      layer: r.u32(),
      order: r.u32(),
    };
  }

  r.ensureBytes(portCount * RESP_PORT_BYTES);
  const ports: PortPlacement[] = new Array(portCount);
  for (let i = 0; i < portCount; i++) {
    const id = r.u32();
    const nodeIndex = r.u32();
    const sideCode = r.u32();
    ports[i] = {
      id,
      nodeIndex,
      side: U32_TO_PORT_SIDE[sideCode] ?? "auto",
      x: r.f32(),
      y: r.f32(),
    };
  }

  r.ensureBytes(edgeCount * RESP_EDGE_HEADER_BYTES);
  const edges: EdgeRoute[] = new Array(edgeCount);
  for (let i = 0; i < edgeCount; i++) {
    const id = r.u32();
    const edgeFlags = r.u32();
    const wasReversed = (edgeFlags & RESP_EDGE_FLAG_REVERSED) !== 0;
    const hasLabelPos = (edgeFlags & RESP_EDGE_FLAG_LABEL_POS) !== 0;
    const ptCount = r.u32();
    r.ensureBytes(ptCount * RESP_POINT_BYTES);
    const points: Point[] = new Array(ptCount);
    for (let p = 0; p < ptCount; p++) {
      points[p] = { x: r.f32(), y: r.f32() };
    }
    let labelPos: Point | undefined;
    if (hasLabelPos) {
      r.ensureBytes(RESP_LABEL_POS_BYTES);
      labelPos = { x: r.f32(), y: r.f32() };
    }
    edges[i] = {
      id,
      points,
      wasReversed,
      ...(labelPos ? { labelPos } : {}),
    };
  }

  r.ensureBytes(groupCount * RESP_GROUP_BYTES);
  const groups: GroupBounds[] = new Array(groupCount);
  for (let i = 0; i < groupCount; i++) {
    groups[i] = {
      groupId: r.u32(),
      x: r.f32(),
      y: r.f32(),
      width: r.f32(),
      height: r.f32(),
    };
  }

  return { width, height, nodes, ports, edges, groups, metrics };
}
