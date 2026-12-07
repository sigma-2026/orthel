import type {
  AsyncLayoutRunner,
  LayoutRunner,
  OrthelEdge,
  OrthelGraph,
  OrthelGroup,
  OrthelNode,
  OrthelOptions,
  OrthelPort,
  OrthelResult,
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

  const registerLeaf = (child: ElkCompatNode, groupId?: number): void => {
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
  };

  const visitChildren = (children: readonly ElkCompatNode[], parentGroup?: number): void => {
    for (const child of children) {
      if (child.children && child.children.length > 0) {
        const gid = nextGroupId++;
        groupIdByContainerId.set(child.id, gid);
        groups.push({
          id: gid,
          ...(parentGroup !== undefined ? { parentGroup } : {}),
        });
        visitChildren(child.children, gid);
        if (child.edges) {
          allRawEdges.push(...child.edges);
        }
      } else {
        registerLeaf(child, parentGroup);
      }
    }
  };

  visitChildren(root.children ?? []);

  if (root.edges) {
    allRawEdges.push(...root.edges);
  }

  const edges: OrthelEdge[] = [];
  const edgeOriginalIndices: number[] = [];

  for (let i = 0; i < allRawEdges.length; i++) {
    const edge = allRawEdges[i]!;
    const srcId = edge.sources[0];
    const tgtId = edge.targets[0];
    if (!srcId || !tgtId) continue;

    const srcPort = portIndexById.get(srcId);
    const tgtPort = portIndexById.get(tgtId);
    const sourceNode = srcPort?.nodeIndex ?? nodeIndexById.get(srcId);
    const targetNode = tgtPort?.nodeIndex ?? nodeIndexById.get(tgtId);
    if (sourceNode === undefined || targetNode === undefined) continue;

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

  const routeByEdgeRef = new Map<ElkCompatEdge, (typeof result.edges)[number]>();
  for (let i = 0; i < translation.edgeOriginalIndices.length; i++) {
    const origIdx = translation.edgeOriginalIndices[i]!;
    const rawEdge = translation.allRawEdges[origIdx];
    const route = result.edges[i];
    if (rawEdge && route) {
      routeByEdgeRef.set(rawEdge, route);
    }
  }

  const mapEdge = (edge: ElkCompatEdge, offsetX = 0, offsetY = 0): ElkCompatEdge => {
    const route = routeByEdgeRef.get(edge);
    if (!route || route.points.length < 2) return edge;
    const pts = route.points.map((p) => ({ x: p.x - offsetX, y: p.y - offsetY }));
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
