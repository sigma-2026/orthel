import type { OrthelGraph, ResolvedLayoutAlgorithm } from "./types.js";

/**
 * Structural topology metrics used by `selectAutoAlgorithm()`.
 */
export interface GraphTopologySummary {
  nodeCount: number;
  edgeCount: number;
  nonSelfEdgeCount: number;
  componentCount: number;
  maxInDegree: number;
  /** Fraction of nodes belonging to or reachable only through directed cycles (via Kahn peeling). */
  cyclicNodeRatio: number;
  isTreeOrForest: boolean;
  hasStructuredConstraints: boolean;
  recommended: ResolvedLayoutAlgorithm;
}

/**
 * Analyze a graph's topology in $O(V + E)$ time and recommend the best Orthel
 * layout algorithm (`"layered"` | `"tree"` | `"force"`).
 *
 * Inspired by empirical graph-structure-to-algorithm selection studies (GD 2026):
 * - Graphs with groups, explicit ports, edge labels, or layer hints always use `"layered"`.
 * - Pure directed trees and forests (`maxInDegree <= 1`, acyclic, no parallel edges) use `"tree"`.
 * - Dense cyclic meshes (`cyclicNodeRatio >= 0.5` & `edges/nodes >= 1.4`, or very dense cyclic
 *   graphs) use `"force"` to avoid excessive feedback-arc reversals.
 * - General DAGs, workflows, and sparse cyclic graphs default to `"layered"`.
 */
export function analyzeGraphTopology(graph: OrthelGraph): GraphTopologySummary {
  const n = graph.nodes.length;
  const rawEdges = graph.edges.length;
  const hasGroups =
    (graph.groups?.length ?? 0) > 0 || graph.nodes.some((node) => node.groupId !== undefined);
  const hasPorts = (graph.ports?.length ?? 0) > 0;
  const hasLayerHints = graph.nodes.some((node) => node.layerHint !== undefined);
  const hasEdgeLabels = graph.edges.some(
    (edge) => (edge.labelWidth ?? 0) > 0 || (edge.labelHeight ?? 0) > 0,
  );
  const hasStructuredConstraints = hasGroups || hasPorts || hasLayerHints || hasEdgeLabels;

  if (n === 0) {
    return {
      nodeCount: 0,
      edgeCount: rawEdges,
      nonSelfEdgeCount: 0,
      componentCount: 0,
      maxInDegree: 0,
      cyclicNodeRatio: 0,
      isTreeOrForest: false,
      hasStructuredConstraints,
      recommended: "layered",
    };
  }

  const inDeg = new Int32Array(n);
  const adj: number[][] = Array.from({ length: n }, () => []);
  const parent = new Int32Array(n);
  for (let i = 0; i < n; i++) parent[i] = i;

  const find = (x: number): number => {
    let r = x;
    while (parent[r] !== r) r = parent[r]!;
    let cur = x;
    while (parent[cur] !== r) {
      const next = parent[cur]!;
      parent[cur] = r;
      cur = next;
    }
    return r;
  };

  let nonSelfEdgeCount = 0;
  let hasParallelOrBidirectional = false;
  const undirectedSeen = new Set<number>();

  for (const e of graph.edges) {
    const u = e.sourceNode;
    const v = e.targetNode;
    if (u < 0 || u >= n || v < 0 || v >= n || u === v) continue;
    nonSelfEdgeCount++;
    inDeg[v] = (inDeg[v] ?? 0) + 1;
    adj[u]!.push(v);

    const a = u < v ? u : v;
    const b = u < v ? v : u;
    const pairKey = a * n + b;
    if (undirectedSeen.has(pairKey)) {
      hasParallelOrBidirectional = true;
    } else {
      undirectedSeen.add(pairKey);
    }

    const ru = find(u);
    const rv = find(v);
    if (ru !== rv) parent[ru] = rv;
  }

  let componentCount = 0;
  let maxInDegree = 0;
  for (let i = 0; i < n; i++) {
    if (parent[i] === i) componentCount++;
    if (inDeg[i]! > maxInDegree) maxInDegree = inDeg[i]!;
  }

  // Kahn's topological peeling to measure directed cycle participation.
  const remIn = new Int32Array(inDeg);
  const queue = new Int32Array(n);
  let head = 0;
  let tail = 0;
  for (let i = 0; i < n; i++) {
    if (remIn[i] === 0) queue[tail++] = i;
  }
  let peeled = 0;
  while (head < tail) {
    const u = queue[head++]!;
    peeled++;
    const nbrs = adj[u]!;
    for (let k = 0; k < nbrs.length; k++) {
      const v = nbrs[k]!;
      const nextDeg = remIn[v]! - 1;
      remIn[v] = nextDeg;
      if (nextDeg === 0) queue[tail++] = v;
    }
  }

  const cyclicNodes = n - peeled;
  const cyclicNodeRatio = cyclicNodes / n;
  const isTreeOrForest =
    n >= 3 &&
    nonSelfEdgeCount > 0 &&
    !hasParallelOrBidirectional &&
    cyclicNodes === 0 &&
    maxInDegree <= 1 &&
    nonSelfEdgeCount === n - componentCount;

  let recommended: ResolvedLayoutAlgorithm = "layered";
  if (!hasStructuredConstraints) {
    if (isTreeOrForest) {
      recommended = "tree";
    } else if (
      n >= 6 &&
      ((cyclicNodeRatio >= 0.5 && nonSelfEdgeCount >= n * 1.4) ||
        (cyclicNodeRatio >= 0.35 && nonSelfEdgeCount >= n * 2.5))
    ) {
      recommended = "force";
    }
  }

  return {
    nodeCount: n,
    edgeCount: rawEdges,
    nonSelfEdgeCount,
    componentCount,
    maxInDegree,
    cyclicNodeRatio,
    isTreeOrForest,
    hasStructuredConstraints,
    recommended,
  };
}

/**
 * Automatically select the optimal Orthel layout algorithm (`"layered"` | `"tree"` | `"force"`)
 * for a given `OrthelGraph` based on its topological structure.
 */
export function selectAutoAlgorithm(graph: OrthelGraph): ResolvedLayoutAlgorithm {
  return analyzeGraphTopology(graph).recommended;
}
