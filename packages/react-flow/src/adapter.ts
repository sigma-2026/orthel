import {
  edgeMidpoint,
  pointsToSvgPath,
  type Direction,
  type GroupBounds,
  type OrthelEdge,
  type OrthelGraph,
  type OrthelGroup,
  type OrthelNode,
  type OrthelOptions,
  type OrthelPort,
  type OrthelResult,
  type Point,
  type PortSide,
  type PreviousLayout,
} from "orthel";
import type { StableIdRegistry } from "./id-registry.js";
import type {
  FlowDirection,
  FlowEdgeLike,
  FlowEdgeOrthelData,
  FlowHandlePosition,
  FlowLayoutOptions,
  FlowNodeLike,
} from "./types.js";

const DEFAULT_NODE_WIDTH = 180;
const DEFAULT_NODE_HEIGHT = 64;
const DEFAULT_CORNER_RADIUS = 8;

/**
 * Normalize native orthel directions and classic `dagre` `rankdir` aliases
 * (`"LR" | "TB" | "RL" | "BT"`) into a canonical `Direction`.
 */
export function normalizeFlowDirection(direction?: FlowDirection): Direction {
  switch (direction) {
    case "TB":
    case "down":
      return "down";
    case "RL":
    case "left":
      return "left";
    case "BT":
    case "up":
      return "up";
    case "LR":
    case "right":
    default:
      return "right";
  }
}

/** Convert `FlowLayoutOptions` into canonical `OrthelOptions` for `OrthelEngine`. */
export function toOrthelOptions(options: FlowLayoutOptions = {}): OrthelOptions {
  const {
    direction,
    nodeOrigin: _origin,
    defaultNodeWidth: _dw,
    defaultNodeHeight: _dh,
    edgeCornerRadius: _cr,
    assignHandlePositions: _ahp,
    ...rest
  } = options;
  return {
    ...rest,
    ...(direction !== undefined ? { direction: normalizeFlowDirection(direction) } : {}),
  };
}

export function handlePositionsForDirection(direction: Direction): {
  sourcePosition: FlowHandlePosition;
  targetPosition: FlowHandlePosition;
} {
  if (direction === "down") return { sourcePosition: "bottom", targetPosition: "top" };
  if (direction === "up") return { sourcePosition: "top", targetPosition: "bottom" };
  if (direction === "left") return { sourcePosition: "left", targetPosition: "right" };
  return { sourcePosition: "right", targetPosition: "left" };
}

export interface FlowGraphTranslation {
  graph: OrthelGraph;
  /** Maps index in `flowNodes` -> index in `graph.nodes` (`undefined` for parent group containers). */
  flowToOrthelNodeIndex: Array<number | undefined>;
  /** Maps parent container `node.id` -> assigned `groupId` when container exists in `flowNodes`. */
  parentGroupIds: Map<string, number>;
  /** Maps index in `graph.edges` -> original index in `flowEdges`. */
  edgeOriginalIndices: number[];
  /** Maps original edge index -> `{ srcGroupId?, tgtGroupId? }` for container-endpoint edges. */
  edgeContainerEndpoints: Map<number, { srcGroupId?: number; tgtGroupId?: number }>;
}

function clipPolylineToGroupBorder(pts: Point[], isStart: boolean, box: GroupBounds): Point[] {
  if (pts.length < 2) return pts;
  const out = pts.map((p) => ({ ...p }));
  const inside = (p: Point) =>
    p.x >= box.x - 0.5 &&
    p.x <= box.x + box.width + 0.5 &&
    p.y >= box.y - 0.5 &&
    p.y <= box.y + box.height + 0.5;
  const ordered = isStart ? out : [...out].reverse();
  if (!inside(ordered[0]!)) return pts;
  let cutIdx = 0;
  while (cutIdx + 1 < ordered.length && inside(ordered[cutIdx + 1]!)) {
    cutIdx++;
  }
  // Entire polyline lies inside `box`: keep original orthogonal route untouched.
  if (cutIdx + 1 >= ordered.length) return pts;
  const a = ordered[cutIdx]!;
  const b = ordered[cutIdx + 1]!;
  let clipped: Point;
  if (Math.abs(a.y - b.y) < 1e-2) {
    const x = b.x >= a.x ? box.x + box.width : box.x;
    clipped = { x, y: a.y };
  } else if (Math.abs(a.x - b.x) < 1e-2) {
    const y = b.y >= a.y ? box.y + box.height : box.y;
    clipped = { x: a.x, y };
  } else {
    return pts;
  }
  const trimmed = [clipped, ...ordered.slice(cutIdx + 1)];
  return isStart ? trimmed : trimmed.reverse();
}

function defaultHandleSide(role: "source" | "target", direction: Direction = "right"): PortSide {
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
  const direction = normalizeFlowDirection(options.direction);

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
    handleId: string | null,
    side: PortSide,
    order?: number,
    offsetX?: number,
    offsetY?: number,
    role?: "source" | "target",
  ): number => {
    const key = JSON.stringify([nodeIndex, handleId, role ?? null]);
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
        const sides = { left: "west", right: "east", top: "north", bottom: "south" } as const;
        const side = h.side ?? (h.position && sides[h.position]) ?? "auto";
        const x = h.offsetX ?? (h.x !== undefined ? h.x + (h.width ?? 0) * (side === "west" ? 0 : side === "east" ? 1 : 0.5) : undefined);
        const y = h.offsetY ?? (h.y !== undefined ? h.y + (h.height ?? 0) * (side === "north" ? 0 : side === "south" ? 1 : 0.5) : undefined);
        registerPort(orthelIdx, h.id ?? null, side, h.order, x, y, h.type);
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

  // Map each container node ID -> entry/exit descendant leaf Orthel index for container-endpoint edges.
  const parentOfContainer = new Map<string, string>();
  for (const fn of flowNodes) {
    if (containerNodeIds.has(fn.id) && fn.parentId) {
      parentOfContainer.set(fn.id, fn.parentId);
    }
  }
  const leavesByContainerId = new Map<string, number[]>();
  for (let i = 0; i < flowNodes.length; i++) {
    const orthelIdx = flowToOrthelNodeIndex[i];
    if (orthelIdx === undefined) continue;
    let cur = flowNodes[i]!.parentId;
    const visited = new Set<string>();
    while (cur && !visited.has(cur)) {
      visited.add(cur);
      let list = leavesByContainerId.get(cur);
      if (!list) {
        list = [];
        leavesByContainerId.set(cur, list);
      }
      list.push(orthelIdx);
      cur = parentOfContainer.get(cur);
    }
  }
  const entryLeafByContainerId = new Map<string, number>();
  const exitLeafByContainerId = new Map<string, number>();
  for (const [cid, leaves] of leavesByContainerId) {
    if (leaves.length === 0) continue;
    const leafSet = new Set(leaves);
    const hasIntraIn = new Set<number>();
    const hasIntraOut = new Set<number>();
    for (const fe of flowEdges) {
      const sIdx = indexByStrId.get(fe.source);
      const tIdx = indexByStrId.get(fe.target);
      if (sIdx !== undefined && tIdx !== undefined && sIdx !== tIdx && leafSet.has(sIdx) && leafSet.has(tIdx)) {
        hasIntraOut.add(sIdx);
        hasIntraIn.add(tIdx);
      }
    }
    const entryLeaf = leaves.find((idx) => !hasIntraIn.has(idx)) ?? leaves[0]!;
    let exitLeaf = leaves[leaves.length - 1]!;
    for (let k = leaves.length - 1; k >= 0; k--) {
      if (!hasIntraOut.has(leaves[k]!)) {
        exitLeaf = leaves[k]!;
        break;
      }
    }
    entryLeafByContainerId.set(cid, entryLeaf);
    exitLeafByContainerId.set(cid, exitLeaf);
  }

  const edges: OrthelEdge[] = [];
  const edgeOriginalIndices: number[] = [];
  const edgeContainerEndpoints = new Map<number, { srcGroupId?: number; tgtGroupId?: number }>();
  for (let i = 0; i < flowEdges.length; i++) {
    const fe = flowEdges[i]!;
    const srcGroupId = containerNodeIds.has(fe.source) ? groupIdMap.get(fe.source) : undefined;
    const tgtGroupId = containerNodeIds.has(fe.target) ? groupIdMap.get(fe.target) : undefined;
    const src = indexByStrId.get(fe.source) ?? exitLeafByContainerId.get(fe.source);
    const tgt = indexByStrId.get(fe.target) ?? entryLeafByContainerId.get(fe.target);
    if (src === undefined || tgt === undefined) continue;

    if (srcGroupId !== undefined || tgtGroupId !== undefined) {
      edgeContainerEndpoints.set(i, {
        ...(srcGroupId !== undefined ? { srcGroupId } : {}),
        ...(tgtGroupId !== undefined ? { tgtGroupId } : {}),
      });
    }

    const edgePort = (
      idx: number,
      role: "source" | "target",
      handle: string | null | undefined,
    ) => {
      const id = handle || null;
      const defined =
        portIndexByKey.get(JSON.stringify([idx, id, role])) ??
        portIndexByKey.get(JSON.stringify([idx, id, null]));
      if (defined !== undefined || id === null) return defined;
      return registerPort(
        idx,
        id,
        defaultHandleSide(role, direction),
        undefined,
        undefined,
        undefined,
        role,
      );
    };
    const sourcePort =
      srcGroupId === undefined ? edgePort(src, "source", fe.sourceHandle) : undefined;
    const targetPort =
      tgtGroupId === undefined ? edgePort(tgt, "target", fe.targetHandle) : undefined;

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
      ...(fe.labelPlacement !== undefined ? { labelPlacement: fe.labelPlacement } : {}),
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
    edgeContainerEndpoints,
  };
}

/**
 * Project an `OrthelResult` back onto immutable copies of the caller's flow nodes and edges.
 * Automatically sizes sub-flow parent containers, converts child positions into parent-relative
 * coordinates, assigns `sourcePosition`/`targetPosition` to match flow direction, and populates
 * `orthelPoints`, `orthelPath`, `orthelLabelPos`, and `orthelWasReversed` on edges.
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
  const assignHandles = options.assignHandlePositions !== false;
  const handlePositions = handlePositionsForDirection(normalizeFlowDirection(options.direction));
  const groupBoundsById = new Map(result.groups.map((g) => [g.groupId, g]));

  // Map container `id` -> computed world origin so children convert cleanly to parent-relative coords.
  const containerOriginById = new Map<string, { x: number; y: number }>();
  for (const [cid, gid] of translation.parentGroupIds) {
    const gb = groupBoundsById.get(gid);
    if (gb) containerOriginById.set(cid, { x: gb.x, y: gb.y });
  }

  const positionedNodes = flowNodes.map((fn, idx) => {
    const [ox, oy] = fn.origin ?? options.nodeOrigin ?? [0, 0];
    const containerGid = translation.parentGroupIds.get(fn.id);
    if (containerGid !== undefined) {
      const gb = groupBoundsById.get(containerGid);
      if (!gb) return fn;
      const parentOrigin = fn.parentId ? containerOriginById.get(fn.parentId) : undefined;
      return {
        ...fn,
        position: {
          x: gb.x + ox * gb.width - (parentOrigin?.x ?? 0),
          y: gb.y + oy * gb.height - (parentOrigin?.y ?? 0),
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
      ...(assignHandles ? handlePositions : {}),
      position: {
        x: placed.x + ox * placed.width - (parentOrigin?.x ?? 0),
        y: placed.y + oy * placed.height - (parentOrigin?.y ?? 0),
      },
    };
  });

  const routeByOriginalIndex = new Map<
    number,
    { points: Point[]; labelPos?: Point; wasReversed: boolean }
  >();
  for (let i = 0; i < translation.edgeOriginalIndices.length; i++) {
    const origIdx = translation.edgeOriginalIndices[i]!;
    const er = result.edges[i];
    let pts = er?.points ?? [];
    const containerEp = translation.edgeContainerEndpoints.get(origIdx);
    if (containerEp?.srcGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.srcGroupId);
      if (box) pts = clipPolylineToGroupBorder(pts, true, box);
    }
    if (containerEp?.tgtGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.tgtGroupId);
      if (box) pts = clipPolylineToGroupBorder(pts, false, box);
    }
    routeByOriginalIndex.set(origIdx, {
      points: pts,
      ...(er?.labelPos ? { labelPos: er.labelPos } : {}),
      wasReversed: Boolean(er?.wasReversed),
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
        orthelWasReversed: routed?.wasReversed ?? false,
      },
    };
  });

  return { nodes: positionedNodes, edges: routedEdges };
}
