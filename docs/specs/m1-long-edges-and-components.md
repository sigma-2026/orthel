# Clean-Room Specification — M1: Proper Layering (Dummy Nodes) & Connected Components

## Permitted Academic References
- Sugiyama, K., Tagawa, S., & Toda, M. (1981). *Methods for Visual Understanding of Hierarchical System Structures*. IEEE Trans. SMC, 11(2), 109–125.

## 1. Connected Component Decomposition
- Treat every edge `(u, v)` as undirected; also link nodes sharing the same `group_id` so lightweight groups stay co-located inside one component.
- Partition `V` into connected components `C_0, C_1, ..., C_{k-1}` ordered deterministically by each component's minimum `Node::id`.
- When `k == 1`, execute the 5-stage pipeline directly with zero remapping overhead.
- When `k > 1`, project each component into an independent local `Graph`, run the identical 5-stage pipeline, pack component bounding boxes cleanly along the secondary axis separated by `options.node_spacing`, and remap node/port/edge/group coordinates back to original input order.

## 2. Proper Layering via Dummy Vertices
- Input: `AcyclicGraph` with `N = |V|` real nodes and oriented acyclic edges.
- Step 2.1: Compute topological longest-path layers `L[u]` via Kahn's algorithm, respecting `node.layer_hint` and optional Mental-Map seed for isolated nodes. Normalize `min(L) = 0`.
- Step 2.2: Compact source nodes without `layer_hint` forward toward `min(L[succ]) - 1` when doing so shortens total edge span without violating `L[u] < L[v]` (reduces unnecessary dummy chains).
- Step 2.3: For every non-self-loop edge `e = (u -> v)` with span `s = L[v] - L[u] > 1`:
  - Allocate `s - 1` virtual vertices `d_1, ..., d_{s-1}` with indices `>= N` placed in layers `L[u] + 1, ..., L[v] - 1`.
  - Replace `e` in the proper segment graph with `s` adjacent-layer `SegmentEdge`s: `(u, d_1), (d_1, d_2), ..., (d_{s-1}, v)`.
  - Mark any segment whose endpoints are both `>= N` as `is_inner_segment = true`.
  - Record `edge_chains[e.original_index] = [d_1, ..., d_{s-1}]`.

## 3. Invariants
- Every `SegmentEdge (a -> b)` satisfies `layer_of_node[b] == layer_of_node[a] + 1`.
- Every dummy vertex has in-degree `1` and out-degree `1`.
- Real node count `N` and original output ordering remain unchanged.
