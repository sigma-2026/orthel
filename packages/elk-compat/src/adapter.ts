import {
  extractJunctionPoints,
  type AsyncLayoutRunner,
  type GroupBounds,
  type LayoutRunner,
  type OrthelEdge,
  type OrthelGraph,
  type OrthelGroup,
  type OrthelNode,
  type OrthelOptions,
  type OrthelPort,
  type OrthelResult,
  type Point,
} from "orthel";
import {
  collectUnsupportedElkOptions,
  mapElkLabelPlacement,
  mapElkOptions,
  mapElkPortConstraint,
  mapElkPortSide,
  parseElkMinSize,
  parseElkPaddingDetails,
  parseNumericOption,
} from "./options.js";
import type { ElkCompatEdge, ElkCompatNode, ElkCompatSection } from "./types.js";

export interface HyperedgeBinding {
  junctionNodeIndex: number;
  branchEdgeIndices: number[];
}

export interface ElkTranslation {
  graph: OrthelGraph;
  options: OrthelOptions;
  /** Non-fatal warnings for ELK options ignored during translation. */
  warnings: string[];
  /** Maps leaf node `id` -> index in `graph.nodes`. */
  nodeIndexById: Map<string, number>;
  /** Maps compound container node `id` -> assigned `groupId`. */
  groupIdByContainerId: Map<string, number>;
  portIndexById: Map<string, { nodeIndex: number; portIndex: number }>;
  /** All collected edges across root and compound containers. */
  allRawEdges: ElkCompatEdge[];
  /** Maps index in `graph.edges` -> index in `allRawEdges`. */
  edgeOriginalIndices: number[];
  /** Maps index in `graph.edges` -> `{ srcGroupId?, tgtGroupId? }` when endpoint references a compound container. */
  edgeContainerEndpoints: Map<number, { srcGroupId?: number; tgtGroupId?: number }>;
  /** Maps raw hyperedge index -> synthesized `0x0` junction node + branch indices in `graph.edges`. */
  hyperedges: Map<number, HyperedgeBinding>;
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

function pointOnPolyline(pt: Point, poly: readonly Point[]): boolean {
  const EPS = 0.75;
  for (let i = 0; i < poly.length - 1; i++) {
    const a = poly[i]!;
    const b = poly[i + 1]!;
    if (
      Math.abs(a.y - b.y) <= EPS &&
      Math.abs(pt.y - a.y) <= EPS &&
      pt.x >= Math.min(a.x, b.x) - EPS &&
      pt.x <= Math.max(a.x, b.x) + EPS
    ) {
      return true;
    }
    if (
      Math.abs(a.x - b.x) <= EPS &&
      Math.abs(pt.x - a.x) <= EPS &&
      pt.y >= Math.min(a.y, b.y) - EPS &&
      pt.y <= Math.max(a.y, b.y) + EPS
    ) {
      return true;
    }
  }
  return false;
}

/** Expand leaf node dimensions to respect `elk.nodeSize.minimum`, `node.labels`, and `port.labels`. */
function computeEffectiveLeafSize(
  child: ElkCompatNode,
  rootMinSize?: { width: number; height: number },
): { width: number; height: number } {
  let width = child.width ?? 120;
  let height = child.height ?? 48;

  const minSize =
    parseElkMinSize(child.layoutOptions?.["elk.nodeSize.minimum"]) ??
    parseElkMinSize(child.layoutOptions?.["nodeSize.minimum"]) ??
    rootMinSize;
  if (minSize) {
    if (minSize.width > width) width = minSize.width;
    if (minSize.height > height) height = minSize.height;
  }

  if (child.labels && child.labels.length > 0) {
    let maxLabelW = 0;
    let sumLabelH = 0;
    for (const lbl of child.labels) {
      const lw = lbl.width ?? (lbl.text ? lbl.text.length * 7 : 0);
      const lh = lbl.height ?? (lbl.text ? 16 : 0);
      if (lw > maxLabelW) maxLabelW = lw;
      sumLabelH += lh;
    }
    if (maxLabelW > 0) width = Math.max(width, maxLabelW + 16);
    if (sumLabelH > 0) height = Math.max(height, sumLabelH + 12);
  }

  if (child.ports && child.ports.length > 0) {
    let northSouthW = 0;
    let eastWestH = 0;
    for (const p of child.ports) {
      if (!p.labels || p.labels.length === 0) continue;
      const side = mapElkPortSide(p.layoutOptions?.["elk.port.side"]);
      let pw = 0;
      let ph = 0;
      for (const lbl of p.labels) {
        pw = Math.max(pw, lbl.width ?? 0);
        ph += lbl.height ?? 0;
      }
      if (side === "north" || side === "south") {
        northSouthW += pw + 8;
      } else {
        eastWestH += ph + 6;
      }
    }
    if (northSouthW > width) width = northSouthW;
    if (eastWestH > height) height = eastWestH;
  }

  return { width, height };
}

/**
 * Pure translation from an ELK-shaped root graph JSON (including multi-level compound
 * group containers with nested `children`, hyperedges, asymmetric padding, and labels)
 * into a flat `OrthelGraph` plus index tables.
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

  const options = mapElkOptions(root.layoutOptions);
  const warnings = collectUnsupportedElkOptions(root.layoutOptions, `root(${root.id})`);
  const rootMinSize =
    parseElkMinSize(root.layoutOptions?.["elk.nodeSize.minimum"]) ??
    parseElkMinSize(root.layoutOptions?.["nodeSize.minimum"]);

  const leavesByContainerId = new Map<string, number[]>();
  const containerPads: Array<{ uniform: number; top?: number }> = [];

  const registerLeaf = (child: ElkCompatNode, groupId?: number): number => {
    const nodeIndex = nodes.length;
    nodeIndexById.set(child.id, nodeIndex);
    const { width, height } = computeEffectiveLeafSize(child, rootMinSize);
    nodes.push({
      id: nodeIndex,
      width,
      height,
      ...(groupId !== undefined ? { groupId } : {}),
      portConstraint: mapElkPortConstraint(child.layoutOptions?.["elk.portConstraints"]),
    });

    if (child.ports) {
      // ELK spec: `elk.port.index` increases clockwise around the node perimeter
      // (NORTH: left->right, EAST: top->bottom, SOUTH: right->left, WEST: bottom->top).
      // Orthel native `order` increases along screen axes (left->right, top->bottom),
      // so SOUTH and WEST indices are reversed within each side.
      const rawPorts = child.ports.map((cp, p) => ({
        cp,
        side: mapElkPortSide(cp.layoutOptions?.["elk.port.side"]),
        rawOrder: parseNumericOption(cp.layoutOptions, "elk.port.index") ?? p,
      }));
      const maxByReversedSide = new Map<"south" | "west", number>();
      for (const item of rawPorts) {
        if (item.side === "south" || item.side === "west") {
          const cur = maxByReversedSide.get(item.side);
          if (cur === undefined || item.rawOrder > cur) {
            maxByReversedSide.set(item.side, item.rawOrder);
          }
        }
      }
      for (const { cp, side, rawOrder } of rawPorts) {
        const order =
          side === "south" || side === "west"
            ? Math.max(0, (maxByReversedSide.get(side) ?? rawOrder) - rawOrder)
            : rawOrder;
        const portIndex = ports.length;
        portIndexById.set(cp.id, { nodeIndex, portIndex });
        ports.push({
          id: portIndex,
          nodeIndex,
          side,
          order,
          offsetX: cp.x ?? 0,
          offsetY: cp.y ?? 0,
        });
      }
    }
    return nodeIndex;
  };

  const visitChildren = (
    children: readonly ElkCompatNode[],
    parentGroup?: number,
  ): number[] => {
    const collectedLeaves: number[] = [];
    for (const child of children) {
      if (child.children && child.children.length > 0) {
        const gid = nextGroupId++;
        groupIdByContainerId.set(child.id, gid);
        groups.push({
          id: gid,
          ...(parentGroup !== undefined ? { parentGroup } : {}),
        });
        const containerPad = parseElkPaddingDetails(
          child.layoutOptions?.["elk.padding"] ?? child.layoutOptions?.["padding"],
        );
        if (containerPad !== undefined) {
          containerPads.push(containerPad);
        }
        const nestedLeaves = visitChildren(child.children, gid);
        if (nestedLeaves.length > 0) {
          leavesByContainerId.set(child.id, nestedLeaves);
          collectedLeaves.push(...nestedLeaves);
        }
        if (child.edges) {
          allRawEdges.push(...child.edges);
        }
      } else {
        const idx = registerLeaf(child, parentGroup);
        collectedLeaves.push(idx);
      }
    }
    return collectedLeaves;
  };

  visitChildren(root.children ?? []);

  if (containerPads.length > 0) {
    let maxUniform = containerPads[0]!.uniform;
    let maxTop = containerPads[0]!.top;
    let differs = false;
    for (let i = 1; i < containerPads.length; i++) {
      const p = containerPads[i]!;
      if (Math.abs(p.uniform - containerPads[0]!.uniform) > 1e-3) differs = true;
      if (p.uniform > maxUniform) maxUniform = p.uniform;
      if (p.top !== undefined) {
        if (containerPads[0]!.top !== undefined && Math.abs(p.top - containerPads[0]!.top) > 1e-3) {
          differs = true;
        }
        if (maxTop === undefined || p.top > maxTop) maxTop = p.top;
      }
    }
    if (options.groupPadding === undefined) {
      options.groupPadding = maxUniform;
    }
    if (maxTop !== undefined && options.groupPaddingTop === undefined) {
      options.groupPaddingTop = maxTop;
    }
    if (differs) {
      warnings.push(
        `@orthel/elk-compat: multiple containers specify different elk.padding values; using maximum uniform=${maxUniform}${maxTop !== undefined ? `, top=${maxTop}` : ""}`,
      );
    }
  }

  if (root.edges) {
    allRawEdges.push(...root.edges);
  }

  const resolveLeafOnly = (epId: string): number | undefined =>
    portIndexById.get(epId)?.nodeIndex ?? nodeIndexById.get(epId);

  const entryLeafByContainerId = new Map<string, number>();
  const exitLeafByContainerId = new Map<string, number>();
  for (const [cid, leaves] of leavesByContainerId) {
    if (leaves.length === 0) continue;
    const leafSet = new Set(leaves);
    const hasIntraIn = new Set<number>();
    const hasIntraOut = new Set<number>();
    for (const rawEdge of allRawEdges) {
      for (const sId of rawEdge.sources) {
        const sIdx = resolveLeafOnly(sId);
        if (sIdx === undefined || !leafSet.has(sIdx)) continue;
        for (const tId of rawEdge.targets) {
          const tIdx = resolveLeafOnly(tId);
          if (tIdx !== undefined && tIdx !== sIdx && leafSet.has(tIdx)) {
            hasIntraOut.add(sIdx);
            hasIntraIn.add(tIdx);
          }
        }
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
  const hyperedges = new Map<number, HyperedgeBinding>();

  const resolveEndpoint = (
    epId: string,
    role: "source" | "target",
  ): { nodeIndex: number; portIndex?: number; groupId?: number } | undefined => {
    const port = portIndexById.get(epId);
    const groupId = groupIdByContainerId.get(epId);
    const containerLeaf =
      role === "source" ? exitLeafByContainerId.get(epId) : entryLeafByContainerId.get(epId);
    const nodeIndex = port?.nodeIndex ?? nodeIndexById.get(epId) ?? containerLeaf;
    if (nodeIndex === undefined) return undefined;
    return {
      nodeIndex,
      ...(port ? { portIndex: port.portIndex } : {}),
      ...(groupId !== undefined ? { groupId } : {}),
    };
  };

  for (let i = 0; i < allRawEdges.length; i++) {
    const edge = allRawEdges[i]!;
    if (edge.labels && edge.labels.length > 1) {
      warnings.push(
        `@orthel/elk-compat: edge '${edge.id}' has ${edge.labels.length} labels; only the first label is placed`,
      );
    }
    const firstLabel = edge.labels?.[0];
    const labelWidth = firstLabel?.width;
    const labelHeight = firstLabel?.height;
    const labelPlacement = mapElkLabelPlacement(
      firstLabel?.layoutOptions?.["elk.edgeLabels.placement"] ??
        firstLabel?.layoutOptions?.["edgeLabels.placement"] ??
        edge.layoutOptions?.["elk.edgeLabels.placement"],
    );
    const labelFields = {
      ...(labelWidth && labelHeight ? { labelWidth, labelHeight } : {}),
      ...(labelPlacement !== "center" ? { labelPlacement } : {}),
    };

    const resolvedSources = edge.sources
      .map((id) => resolveEndpoint(id, "source"))
      .filter((x): x is NonNullable<typeof x> => x !== undefined);
    const resolvedTargets = edge.targets
      .map((id) => resolveEndpoint(id, "target"))
      .filter((x): x is NonNullable<typeof x> => x !== undefined);

    if (resolvedSources.length === 0 || resolvedTargets.length === 0) continue;

    // Hyperedge (`sources.length > 1 || targets.length > 1`): synthesize a 0x0 virtual junction node.
    if (resolvedSources.length > 1 || resolvedTargets.length > 1) {
      const allEpNodes = [
        ...resolvedSources.map((s) => nodes[s.nodeIndex]!),
        ...resolvedTargets.map((t) => nodes[t.nodeIndex]!),
      ];
      const firstGid = allEpNodes[0]?.groupId;
      const sharedGroupId =
        firstGid !== undefined && allEpNodes.every((n) => n.groupId === firstGid)
          ? firstGid
          : undefined;

      const junctionNodeIndex = nodes.length;
      nodes.push({
        id: junctionNodeIndex,
        width: 0,
        height: 0,
        ...(sharedGroupId !== undefined ? { groupId: sharedGroupId } : {}),
        portConstraint: "free",
      });

      const branchEdgeIndices: number[] = [];
      for (const src of resolvedSources) {
        const edgeIdx = edges.length;
        if (src.groupId !== undefined) {
          edgeContainerEndpoints.set(edgeIdx, { srcGroupId: src.groupId });
        }
        edges.push({
          id: edgeIdx,
          sourceNode: src.nodeIndex,
          ...(src.portIndex !== undefined ? { sourcePort: src.portIndex } : {}),
          targetNode: junctionNodeIndex,
        });
        edgeOriginalIndices.push(i);
        branchEdgeIndices.push(edgeIdx);
      }

      for (let tIdx = 0; tIdx < resolvedTargets.length; tIdx++) {
        const tgt = resolvedTargets[tIdx]!;
        const edgeIdx = edges.length;
        if (tgt.groupId !== undefined) {
          edgeContainerEndpoints.set(edgeIdx, { tgtGroupId: tgt.groupId });
        }
        edges.push({
          id: edgeIdx,
          sourceNode: junctionNodeIndex,
          targetNode: tgt.nodeIndex,
          ...(tgt.portIndex !== undefined ? { targetPort: tgt.portIndex } : {}),
          ...(tIdx === 0 ? labelFields : {}),
        });
        edgeOriginalIndices.push(i);
        branchEdgeIndices.push(edgeIdx);
      }

      hyperedges.set(i, { junctionNodeIndex, branchEdgeIndices });
      continue;
    }

    const src = resolvedSources[0]!;
    const tgt = resolvedTargets[0]!;
    const edgeIdx = edges.length;
    if (src.groupId !== undefined || tgt.groupId !== undefined) {
      edgeContainerEndpoints.set(edgeIdx, {
        ...(src.groupId !== undefined ? { srcGroupId: src.groupId } : {}),
        ...(tgt.groupId !== undefined ? { tgtGroupId: tgt.groupId } : {}),
      });
    }

    edges.push({
      id: edgeIdx,
      sourceNode: src.nodeIndex,
      ...(src.portIndex !== undefined ? { sourcePort: src.portIndex } : {}),
      targetNode: tgt.nodeIndex,
      ...(tgt.portIndex !== undefined ? { targetPort: tgt.portIndex } : {}),
      ...labelFields,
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
    options,
    warnings,
    nodeIndexById,
    groupIdByContainerId,
    portIndexById,
    allRawEdges,
    edgeOriginalIndices,
    edgeContainerEndpoints,
    hyperedges,
  };
}

/**
 * Project an `OrthelResult` back onto the original ELK root graph shape,
 * including compound group container bounding boxes, relative child coordinates,
 * hyperedge sections, and junction points.
 */
export function applyElkResult(
  root: ElkCompatNode,
  result: OrthelResult,
  translation: ElkTranslation,
): ElkCompatNode {
  const groupBoundsById = new Map(result.groups.map((g) => [g.groupId, g]));

  // Collect all Orthel edge indices corresponding to each raw ElkCompatEdge.
  const rawIdxByEdgeRef = new Map<ElkCompatEdge, number>();
  for (let i = 0; i < translation.allRawEdges.length; i++) {
    rawIdxByEdgeRef.set(translation.allRawEdges[i]!, i);
  }
  const orthelIndicesByRawIdx = new Map<number, number[]>();
  for (let i = 0; i < translation.edgeOriginalIndices.length; i++) {
    const rawIdx = translation.edgeOriginalIndices[i]!;
    let list = orthelIndicesByRawIdx.get(rawIdx);
    if (!list) {
      list = [];
      orthelIndicesByRawIdx.set(rawIdx, list);
    }
    list.push(i);
  }

  // Precompute co-sourced / co-targeted trunk junction points for regular edges.
  const junctionsByOrthelIdx = new Map<number, Point[]>();
  const bundleByKey = new Map<string, number[]>();
  for (let i = 0; i < translation.graph.edges.length; i++) {
    const rawIdx = translation.edgeOriginalIndices[i]!;
    if (translation.hyperedges.has(rawIdx)) continue;
    const e = translation.graph.edges[i]!;
    const sk = `s:${e.sourceNode}:${e.sourcePort ?? -1}`;
    const tk = `t:${e.targetNode}:${e.targetPort ?? -1}`;
    for (const k of [sk, tk]) {
      let arr = bundleByKey.get(k);
      if (!arr) {
        arr = [];
        bundleByKey.set(k, arr);
      }
      arr.push(i);
    }
  }
  for (const indices of bundleByKey.values()) {
    if (indices.length < 2) continue;
    const routes = indices
      .map((idx) => result.edges[idx])
      .filter((r): r is NonNullable<typeof r> => r !== undefined);
    const jpts = extractJunctionPoints(routes);
    if (jpts.length === 0) continue;
    for (const idx of indices) {
      const route = result.edges[idx];
      if (!route) continue;
      for (const jp of jpts) {
        if (pointOnPolyline(jp, route.points)) {
          let list = junctionsByOrthelIdx.get(idx);
          if (!list) {
            list = [];
            junctionsByOrthelIdx.set(idx, list);
          }
          if (!list.some((p) => Math.abs(p.x - jp.x) < 0.5 && Math.abs(p.y - jp.y) < 0.5)) {
            list.push(jp);
          }
        }
      }
    }
  }

  const clipWorldPts = (orthelIdx: number, pts: readonly Point[]): Point[] => {
    let worldPts: Point[] = pts.map((p) => ({ ...p }));
    const containerEp = translation.edgeContainerEndpoints.get(orthelIdx);
    if (containerEp?.srcGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.srcGroupId);
      if (box) worldPts = clipPolylineToBoxBorder(worldPts, true, box);
    }
    if (containerEp?.tgtGroupId !== undefined) {
      const box = groupBoundsById.get(containerEp.tgtGroupId);
      if (box) worldPts = clipPolylineToBoxBorder(worldPts, false, box);
    }
    return worldPts;
  };

  const mapEdge = (edge: ElkCompatEdge, offsetX = 0, offsetY = 0): ElkCompatEdge => {
    const rawIdx = rawIdxByEdgeRef.get(edge);
    if (rawIdx === undefined) return edge;

    const hyper = translation.hyperedges.get(rawIdx);
    if (hyper) {
      const sections: ElkCompatSection[] = [];
      let labelPos: Point | undefined;
      for (let s = 0; s < hyper.branchEdgeIndices.length; s++) {
        const orthelIdx = hyper.branchEdgeIndices[s]!;
        const route = result.edges[orthelIdx];
        if (!route || route.points.length < 2) continue;
        if (!labelPos && route.labelPos) labelPos = route.labelPos;
        const pts = clipWorldPts(orthelIdx, route.points).map((p) => ({
          x: p.x - offsetX,
          y: p.y - offsetY,
        }));
        const bendPoints = pts.slice(1, -1);
        sections.push({
          id: `${edge.id}_s${s}`,
          startPoint: pts[0]!,
          endPoint: pts[pts.length - 1]!,
          ...(bendPoints.length > 0 ? { bendPoints } : {}),
        });
      }
      const jNode = result.nodes[hyper.junctionNodeIndex];
      const junctionPoints = jNode
        ? [{ x: jNode.x + jNode.width * 0.5 - offsetX, y: jNode.y + jNode.height * 0.5 - offsetY }]
        : undefined;
      const outLabels =
        edge.labels && edge.labels.length > 0 && labelPos
          ? edge.labels.map((lbl, i) =>
              i === 0 ? { ...lbl, x: labelPos!.x - offsetX, y: labelPos!.y - offsetY } : lbl,
            )
          : edge.labels;
      return {
        ...edge,
        sections,
        ...(junctionPoints ? { junctionPoints } : {}),
        ...(outLabels ? { labels: outLabels } : {}),
      };
    }

    const orthelIndices = orthelIndicesByRawIdx.get(rawIdx);
    const orthelIdx = orthelIndices?.[0];
    if (orthelIdx === undefined) return edge;
    const route = result.edges[orthelIdx];
    if (!route || route.points.length < 2) return edge;

    const pts = clipWorldPts(orthelIdx, route.points).map((p) => ({
      x: p.x - offsetX,
      y: p.y - offsetY,
    }));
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
    const rawJpts = junctionsByOrthelIdx.get(orthelIdx);
    const junctionPoints =
      rawJpts && rawJpts.length > 0
        ? rawJpts.map((jp) => ({ x: jp.x - offsetX, y: jp.y - offsetY }))
        : undefined;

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
      ...(junctionPoints ? { junctionPoints } : {}),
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
 * positioned nodes, ports, compound containers, hyperedges, and orthogonal edge sections.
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
