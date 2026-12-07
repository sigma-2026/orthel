import type {
  AsyncLayoutRunner,
  GroupBounds,
  LayoutRunner,
  OrthelEdge,
  OrthelGraph,
  OrthelGroup,
  OrthelNode,
  OrthelOptions,
  OrthelPort,
  OrthelResult,
  Point,
} from "orthel";
import {
  mapElkOptions,
  mapElkPortConstraint,
  mapElkPortSide,
  parseNumericOption,
} from "./options.js";
import type { ElkCompatEdge, ElkCompatNode } from "./types.js";

export interface ElkTranslation {
  graph: OrthelGraph;
  options: OrthelOptions;
  /** Maps leaf node `id` -> index in `graph.nodes`. */
  nodeIndexById: Map<string, number>;
  /** Maps compound container node `id` -> assigned `groupId`. */
  groupIdByContainerId: Map<string, number>;
  portIndexById: Map<string, { nodeIndex: number; portIndex: number }>;
  /** All collected edges across root and compound containers. */
  allRawEdges: ElkCompatEdge[];
  /** Maps index in `graph.edges` -> index in `allRawEdges`. */
  edgeOriginalIndices: number[];
  /** Maps raw edge index -> `{ srcGroupId?, tgtGroupId? }` when endpoint references a compound container. */
  edgeContainerEndpoints: Map<number, { srcGroupId?: number; tgtGroupId?: number }>;
}

/** Clip the start or end point of an orthogonal polyline onto the outer border of `box`. */
function clipPolylineToBoxBorder(pts: Point[], isStart: boolean, box: GroupBounds): Point[] {
  if (pts.length < 2) return pts;
  const out = pts.map((p) => ({ ...p }));
  const inside = (p: Point) =>
    p.x >= box.x - 0.5 &&
    p.x <= box.x + box.width + 0.5 &&
    p.y >= box.y - 0.5 &&
    p.y <= box.y + box.height + 0.5;

  const ordered = isStart ? out : [...out].reverse();
  let cutIdx = 0;
  while (cutIdx + 1 < ordered.length && inside(ordered[cutIdx]!)) {
    if (!inside(ordered[cutIdx + 1]!)) break;
    cutIdx++;
  }
  const a = ordered[cutIdx]!;
  const b = ordered[Math.min(cutIdx + 1, ordered.length - 1)]!;
  let clipped: Point;
  if (Math.abs(a.y - b.y) < 1e-2) {
    const x = b.x >= a.x ? box.x + box.width : box.x;
    clipped = { x, y: Math.min(Math.max(a.y, box.y), box.y + box.height) };
  } else {
    const y = b.y >= a.y ? box.y + box.height : box.y;
    clipped = { x: Math.min(Math.max(a.x, box.x), box.x + box.width), y };
  }
  const trimmed = [clipped, ...ordered.slice(cutIdx + 1)];
  return isStart ? trimmed : trimmed.reverse();
}

/**
 * Pure translation from an ELK-shaped root graph JSON (including 1-level compound
 * group containers with nested `children`) into a flat `OrthelGraph` plus index tables.
 */
export function fromElkGraph(root: ElkCompatNode): ElkTranslation {
  const nodeIndexById = new Map<string, number>();
  const groupIdByContainerId = new Map<string, number>();
  const portIndexById = new Map<string, { nodeIndex: number; portIndex: number }>();

  const nodes: OrthelNode[] = [];
  const ports: OrthelPort[] = [];
  const groups: OrthelGroup[] = [];
  const allRawEdges: ElkCompatEdge[] = [];
  let nextGroupId = 1;

  const firstLeafByContainerId = new Map<string, number>();

  const registerLeaf = (child: ElkCompatNode, groupId?: number): number => {
    const nodeIndex = nodes.length;
    nodeIndexById.set(child.id, nodeIndex);
    nodes.push({
      id: nodeIndex,
      width: child.width ?? 120,
      height: child.height ?? 48,
      ...(groupId !== undefined ? { groupId } : {}),
      portConstraint: mapElkPortConstraint(child.layoutOptions?.["elk.portConstraints"]),
    });

    if (child.ports) {
      for (let p = 0; p < child.ports.length; p++) {
        const cp = child.ports[p]!;
        const portIndex = ports.length;
        portIndexById.set(cp.id, { nodeIndex, portIndex });
        ports.push({
          id: portIndex,
          nodeIndex,
          side: mapElkPortSide(cp.layoutOptions?.["elk.port.side"]),
          order: parseNumericOption(cp.layoutOptions, "elk.port.index") ?? p,
          offsetX: cp.x ?? 0,
          offsetY: cp.y ?? 0,
        });
      }
    }
    return nodeIndex;
  };

  const visitChildren = (children: readonly ElkCompatNode[], parentGroup?: number): number | undefined => {
    let firstLeaf: number | undefined;
    for (const child of children) {
      if (child.children && child.children.length > 0) {
        const gid = nextGroupId++;
        groupIdByContainerId.set(child.id, gid);
        groups.push({
          id: gid,
          ...(parentGroup !== undefined ? { parentGroup } : {}),
        });
        const nestedFirst = visitChildren(child.children, gid);
        if (nestedFirst !== undefined) {
          firstLeafByContainerId.set(child.id, nestedFirst);
          if (firstLeaf === undefined) firstLeaf = nestedFirst;
        }
        if (child.edges) {
          allRawEdges.push(...child.edges);
        }
      } else {
        const idx = registerLeaf(child, parentGroup);
        if (firstLeaf === undefined) firstLeaf = idx;
      }
    }
    return firstLeaf;
  };

  visitChildren(root.children ?? []);

  if (root.edges) {
    allRawEdges.push(...root.edges);
  }

  const edges: OrthelEdge[] = [];
  const edgeOriginalIndices: number[] = [];
  const edgeContainerEndpoints = new Map<number, { srcGroupId?: number; tgtGroupId?: number }>();

  for (let i = 0; i < allRawEdges.length; i++) {
    const edge = allRawEdges[i]!;
    const srcId = edge.sources[0];
    const tgtId = edge.targets[0];
    if (!srcId || !tgtId) continue;

    const srcPort = portIndexById.get(srcId);
    const tgtPort = portIndexById.get(tgtId);
    const srcGroupId = groupIdByContainerId.get(srcId);
    const tgtGroupId = groupIdByContainerId.get(tgtId);
    const sourceNode =
      srcPort?.nodeIndex ?? nodeIndexById.get(srcId) ?? firstLeafByContainerId.get(srcId);
    const targetNode =
      tgtPort?.nodeIndex ?? nodeIndexById.get(tgtId) ?? firstLeafByContainerId.get(tgtId);
    if (sourceNode === undefined || targetNode === undefined) continue;

    if (srcGroupId !== undefined || tgtGroupId !== undefined) {
      edgeContainerEndpoints.set(i, {
        ...(srcGroupId !== undefined ? { srcGroupId } : {}),
        ...(tgtGroupId !== undefined ? { tgtGroupId } : {}),
      });
    }

    const firstLabel = edge.labels?.[0];
    const labelWidth = firstLabel?.width;
    const labelHeight = firstLabel?.height;

    edges.push({
      id: i,
      sourceNode,
      ...(srcPort ? { sourcePort: srcPort.portIndex } : {}),
      targetNode,
      ...(tgtPort ? { targetPort: tgtPort.portIndex } : {}),
      ...(labelWidth && labelHeight ? { labelWidth, labelHeight } : {}),
    });
    edgeOriginalIndices.push(i);
  }

  const hasHierarchy = groups.some((g) => g.parentGroup !== undefined);

  return {
    graph: {
      nodes,
      ports,
      edges,
      ...(hasHierarchy ? { groups } : {}),
    },
    options: mapElkOptions(root.layoutOptions),
    nodeIndexById,
    groupIdByContainerId,
    portIndexById,
    allRawEdges,
    edgeOriginalIndices,
    edgeContainerEndpoints,
  };
}

/**
 * Project an `OrthelResult` back onto the original ELK root graph shape,
 * including compound group container bounding boxes and relative child coordinates.
 */
export function applyElkResult(
  root: ElkCompatNode,
  result: OrthelResult,
  translation: ElkTranslation,
): ElkCompatNode {
  const groupBoundsById = new Map(result.groups.map((g) => [g.groupId, g]));

  const routeByEdgeRef = new Map<
    ElkCompatEdge,
    { route: (typeof result.edges)[number]; origIdx: number }
  >();
  for (let i = 0; i < translation.edgeOriginalIndices.length; i++) {
    const origIdx = translation.edgeOriginalIndices[i]!;
    const rawEdge = translation.allRawEdges[origIdx];
    const route = result.edges[i];
    if (rawEdge && route) {
      routeByEdgeRef.set(rawEdge, { route, origIdx });
    }
  }

  const mapEdge = (edge: ElkCompatEdge, offsetX = 0, offsetY = 0): ElkCompatEdge => {
    const entry = routeByEdgeRef.get(edge);
    if (!entry || entry.route.points.length < 2) return edge;
    const { route, origIdx } = entry;
    let worldPts = route.points;
    const containerEp = translation.edgeContainerEndpoints.get(origIdx);
    if (containerEp?.srcGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.srcGroupId);
      if (box) worldPts = clipPolylineToBoxBorder(worldPts, true, box);
    }
    if (containerEp?.tgtGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.tgtGroupId);
      if (box) worldPts = clipPolylineToBoxBorder(worldPts, false, box);
    }
    const pts = worldPts.map((p) => ({ x: p.x - offsetX, y: p.y - offsetY }));
    const startPoint = pts[0]!;
    const endPoint = pts[pts.length - 1]!;
    const bendPoints = pts.slice(1, -1);
    const outLabels =
      edge.labels && edge.labels.length > 0 && route.labelPos
        ? edge.labels.map((lbl, i) =>
            i === 0
              ? {
                  ...lbl,
                  x: route.labelPos!.x - offsetX,
                  y: route.labelPos!.y - offsetY,
                }
              : lbl,
          )
        : edge.labels;
    return {
      ...edge,
      sections: [
        {
          id: `${edge.id}_s0`,
          startPoint,
          endPoint,
          ...(bendPoints.length > 0 ? { bendPoints } : {}),
        },
      ],
      ...(outLabels ? { labels: outLabels } : {}),
    };
  };

  const mapLeaf = (leaf: ElkCompatNode, offsetX = 0, offsetY = 0): ElkCompatNode => {
    const nodeIdx = translation.nodeIndexById.get(leaf.id);
    if (nodeIdx === undefined) return leaf;
    const placed = result.nodes[nodeIdx]!;
    const outPorts = leaf.ports?.map((cp) => {
      const ref = translation.portIndexById.get(cp.id);
      if (!ref) return cp;
      const pp = result.ports[ref.portIndex]!;
      return { ...cp, x: pp.x - placed.x, y: pp.y - placed.y };
    });
    return {
      ...leaf,
      x: placed.x - offsetX,
      y: placed.y - offsetY,
      width: placed.width,
      height: placed.height,
      ...(outPorts ? { ports: outPorts } : {}),
    };
  };

  const mapNode = (node: ElkCompatNode, offsetX = 0, offsetY = 0): ElkCompatNode => {
    const gid = translation.groupIdByContainerId.get(node.id);
    if (gid !== undefined && node.children && node.children.length > 0) {
      const gb = groupBoundsById.get(gid);
      const gx = gb?.x ?? 0;
      const gy = gb?.y ?? 0;
      return {
        ...node,
        x: gx - offsetX,
        y: gy - offsetY,
        width: gb?.width ?? node.width ?? 0,
        height: gb?.height ?? node.height ?? 0,
        children: node.children.map((nested) => mapNode(nested, gx, gy)),
        ...(node.edges ? { edges: node.edges.map((e) => mapEdge(e, gx, gy)) } : {}),
      };
    }
    return mapLeaf(node, offsetX, offsetY);
  };

  const outChildren: ElkCompatNode[] = (root.children ?? []).map((child) => mapNode(child));

  const outEdges = (root.edges ?? []).map((edge) => mapEdge(edge));

  return {
    ...root,
    width: result.width,
    height: result.height,
    children: outChildren,
    edges: outEdges,
  };
}

/**
 * Drop-in synchronous layout helper accepting an ELK-shaped root graph JSON and returning
 * positioned nodes, ports, compound containers, and orthogonal edge sections.
 */
export function layoutElkCompat(runner: LayoutRunner, root: ElkCompatNode): ElkCompatNode {
  const translation = fromElkGraph(root);
  const result = runner.layout(translation.graph, translation.options);
  return applyElkResult(root, result, translation);
}

/**
 * Drop-in async `new ElkCompat(runner).layout(graph)` facade matching `elkjs` ergonomics
 * while accepting either a synchronous [`LayoutRunner`] or worker [`AsyncLayoutRunner`].
 */
export class ElkCompat {
  readonly #runner: LayoutRunner | AsyncLayoutRunner;

  constructor(runner: LayoutRunner | AsyncLayoutRunner) {
    this.#runner = runner;
  }

  async layout(root: ElkCompatNode): Promise<ElkCompatNode> {
    const translation = fromElkGraph(root);
    const result = await this.#runner.layout(translation.graph, translation.options);
    return applyElkResult(root, result, translation);
  }
}
