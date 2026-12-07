import {
  edgeMidpoint,
  pointsToSvgPath,
  type OrthelEdge,
  type OrthelGraph,
  type OrthelGroup,
  type OrthelNode,
  type OrthelPort,
  type OrthelResult,
  type Point,
  type PortSide,
  type PreviousLayout,
} from "orthel";
import type { StableIdRegistry } from "./id-registry.js";
import type {
  FlowEdgeLike,
  FlowEdgeOrthelData,
  FlowLayoutOptions,
  FlowNodeLike,
} from "./types.js";

const DEFAULT_NODE_WIDTH = 180;
const DEFAULT_NODE_HEIGHT = 64;
const DEFAULT_CORNER_RADIUS = 8;

export interface FlowGraphTranslation {
  graph: OrthelGraph;
  /** Maps index in `flowNodes` -> index in `graph.nodes` (`undefined` for parent group containers). */
  flowToOrthelNodeIndex: Array<number | undefined>;
  /** Maps parent container `node.id` -> assigned `groupId` when container exists in `flowNodes`. */
  parentGroupIds: Map<string, number>;
  /** Maps index in `graph.edges` -> original index in `flowEdges`. */
  edgeOriginalIndices: number[];
}

function defaultHandleSide(
  role: "source" | "target",
  direction: FlowLayoutOptions["direction"] = "right",
): PortSide {
  if (direction === "down") return role === "source" ? "south" : "north";
  if (direction === "up") return role === "source" ? "north" : "south";
  if (direction === "left") return role === "source" ? "west" : "east";
  return role === "source" ? "east" : "west";
}

/**
 * Pure translation from React Flow / Vue Flow nodes & edges (including sub-flow parent
 * containers, `handles`, `sourceHandle`, and `targetHandle`) into an `OrthelGraph`.
 */
export function buildFlowGraph<N extends FlowNodeLike, E extends FlowEdgeLike>(
  flowNodes: readonly N[],
  flowEdges: readonly E[],
  idRegistry: StableIdRegistry,
  previousLayout?: PreviousLayout,
  options: FlowLayoutOptions = {},
): FlowGraphTranslation {
  const defaultWidth = options.defaultNodeWidth ?? DEFAULT_NODE_WIDTH;
  const defaultHeight = options.defaultNodeHeight ?? DEFAULT_NODE_HEIGHT;

  // Detect React Flow sub-flow parent containers (nodes referenced by another node's `parentId`).
  const parentIdsInUse = new Set<string>();
  for (const fn of flowNodes) {
    if (fn.parentId) parentIdsInUse.add(fn.parentId);
  }
  const containerNodeIds = new Set<string>();
  for (const fn of flowNodes) {
    if (parentIdsInUse.has(fn.id)) containerNodeIds.add(fn.id);
  }

  const groupIdMap = new Map<string, number>();
  let nextGroup = 1;
  const getGroupId = (parentId: string): number => {
    let gid = groupIdMap.get(parentId);
    if (gid === undefined) {
      gid = nextGroup++;
      groupIdMap.set(parentId, gid);
    }
    return gid;
  };

  const indexByStrId = new Map<string, number>();
  const flowToOrthelNodeIndex: Array<number | undefined> = new Array(flowNodes.length);
  const portIndexByKey = new Map<string, number>();
  const portOrderCounterByNode = new Map<number, number>();
  const nodes: OrthelNode[] = [];
  const ports: OrthelPort[] = [];

  const registerPort = (
    nodeIndex: number,
    handleId: string,
    side: PortSide,
    order?: number,
    offsetX?: number,
    offsetY?: number,
  ): number => {
    const key = `${nodeIndex}\0${handleId}`;
    const existing = portIndexByKey.get(key);
    if (existing !== undefined) return existing;

    const autoOrder = portOrderCounterByNode.get(nodeIndex) ?? 0;
    portOrderCounterByNode.set(nodeIndex, autoOrder + 1);
    const portIndex = ports.length;
    portIndexByKey.set(key, portIndex);
    ports.push({
      id: portIndex,
      nodeIndex,
      side,
      order: order ?? autoOrder,
      ...(offsetX !== undefined ? { offsetX } : {}),
      ...(offsetY !== undefined ? { offsetY } : {}),
    });
    return portIndex;
  };

  const groups: OrthelGroup[] = [];
  for (let i = 0; i < flowNodes.length; i++) {
    const fn = flowNodes[i]!;
    if (containerNodeIds.has(fn.id)) {
      const gid = getGroupId(fn.id);
      const parentGid = fn.parentId ? getGroupId(fn.parentId) : undefined;
      groups.push({
        id: gid,
        ...(parentGid !== undefined ? { parentGroup: parentGid } : {}),
      });
      flowToOrthelNodeIndex[i] = undefined;
      continue;
    }

    const orthelIdx = nodes.length;
    indexByStrId.set(fn.id, orthelIdx);
    flowToOrthelNodeIndex[i] = orthelIdx;

    const groupId = fn.parentId ? getGroupId(fn.parentId) : undefined;
    if (fn.handles) {
      for (const h of fn.handles) {
        registerPort(orthelIdx, h.id, h.side ?? "auto", h.order, h.offsetX, h.offsetY);
      }
    }

    nodes.push({
      id: idRegistry.getOrAllocate(fn.id),
      width: fn.measured?.width ?? fn.width ?? defaultWidth,
      height: fn.measured?.height ?? fn.height ?? defaultHeight,
      ...(groupId !== undefined ? { groupId } : {}),
      ...(fn.portConstraint !== undefined ? { portConstraint: fn.portConstraint } : {}),
    });
  }

  const edges: OrthelEdge[] = [];
  const edgeOriginalIndices: number[] = [];
  for (let i = 0; i < flowEdges.length; i++) {
    const fe = flowEdges[i]!;
    const src = indexByStrId.get(fe.source);
    const tgt = indexByStrId.get(fe.target);
    if (src === undefined || tgt === undefined) continue;

    const sourcePort =
      fe.sourceHandle != null && fe.sourceHandle !== ""
        ? registerPort(src, fe.sourceHandle, defaultHandleSide("source", options.direction))
        : undefined;
    const targetPort =
      fe.targetHandle != null && fe.targetHandle !== ""
        ? registerPort(tgt, fe.targetHandle, defaultHandleSide("target", options.direction))
        : undefined;

    const labelWidth =
      fe.labelWidth ?? (typeof fe.data?.labelWidth === "number" ? fe.data.labelWidth : undefined);
    const labelHeight =
      fe.labelHeight ??
      (typeof fe.data?.labelHeight === "number" ? fe.data.labelHeight : undefined);

    edges.push({
      id: i,
      sourceNode: src,
      ...(sourcePort !== undefined ? { sourcePort } : {}),
      targetNode: tgt,
      ...(targetPort !== undefined ? { targetPort } : {}),
      ...(labelWidth && labelHeight ? { labelWidth, labelHeight } : {}),
    });
    edgeOriginalIndices.push(i);
  }

  const parentGroupIds = new Map<string, number>();
  for (const cid of containerNodeIds) {
    const gid = groupIdMap.get(cid);
    if (gid !== undefined) parentGroupIds.set(cid, gid);
  }

  const hasHierarchy = groups.some((g) => g.parentGroup !== undefined);

  return {
    graph: {
      nodes,
      ...(ports.length > 0 ? { ports } : {}),
      edges,
      ...(hasHierarchy ? { groups } : {}),
      ...(previousLayout ? { previousLayout } : {}),
    },
    flowToOrthelNodeIndex,
    parentGroupIds,
    edgeOriginalIndices,
  };
}

/**
 * Project an `OrthelResult` back onto immutable copies of the caller's flow nodes and edges.
 * Automatically sizes sub-flow parent containers, converts child positions into parent-relative
 * coordinates, and populates `orthelPoints`, `orthelPath`, and `orthelLabelPos` on edges.
 */
export function applyFlowResult<N extends FlowNodeLike, E extends FlowEdgeLike>(
  flowNodes: readonly N[],
  flowEdges: readonly E[],
  result: OrthelResult,
  translation: FlowGraphTranslation,
  options: FlowLayoutOptions = {},
): {
  nodes: N[];
  edges: Array<E & { data: Record<string, unknown> & FlowEdgeOrthelData }>;
} {
  const cornerRadius = options.edgeCornerRadius ?? DEFAULT_CORNER_RADIUS;
  const groupBoundsById = new Map(result.groups.map((g) => [g.groupId, g]));

  // Map container `id` -> computed world origin so children convert cleanly to parent-relative coords.
  const containerOriginById = new Map<string, { x: number; y: number }>();
  for (const [cid, gid] of translation.parentGroupIds) {
    const gb = groupBoundsById.get(gid);
    if (gb) containerOriginById.set(cid, { x: gb.x, y: gb.y });
  }

  const positionedNodes = flowNodes.map((fn, idx) => {
    const containerGid = translation.parentGroupIds.get(fn.id);
    if (containerGid !== undefined) {
      const gb = groupBoundsById.get(containerGid);
      if (!gb) return fn;
      const parentOrigin = fn.parentId ? containerOriginById.get(fn.parentId) : undefined;
      return {
        ...fn,
        position: {
          x: gb.x - (parentOrigin?.x ?? 0),
          y: gb.y - (parentOrigin?.y ?? 0),
        },
        width: gb.width,
        height: gb.height,
        style: { ...(fn.style ?? {}), width: gb.width, height: gb.height },
      };
    }

    const orthelIdx = translation.flowToOrthelNodeIndex[idx]!;
    const placed = result.nodes[orthelIdx]!;
    const parentOrigin = fn.parentId ? containerOriginById.get(fn.parentId) : undefined;
    return {
      ...fn,
      position: {
        x: placed.x - (parentOrigin?.x ?? 0),
        y: placed.y - (parentOrigin?.y ?? 0),
      },
    };
  });

  const routeByOriginalIndex = new Map<number, { points: Point[]; labelPos?: Point }>();
  for (let i = 0; i < translation.edgeOriginalIndices.length; i++) {
    const origIdx = translation.edgeOriginalIndices[i]!;
    const er = result.edges[i];
    routeByOriginalIndex.set(origIdx, {
      points: er?.points ?? [],
      ...(er?.labelPos ? { labelPos: er.labelPos } : {}),
    });
  }

  const routedEdges = flowEdges.map((fe, idx) => {
    const routed = routeByOriginalIndex.get(idx);
    const points = routed?.points ?? [];
    return {
      ...fe,
      data: {
        ...(fe.data ?? {}),
        orthelPoints: points,
        orthelPath: pointsToSvgPath(points, cornerRadius),
        orthelLabelPos: routed?.labelPos ?? edgeMidpoint(points),
      },
    };
  });

  return { nodes: positionedNodes, edges: routedEdges };
}
