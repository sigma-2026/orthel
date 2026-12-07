# Clean-Room Specification — M3: Brandes–Köpf Balanced Coordinate Assignment

## Permitted Academic References
- Brandes, U., & Köpf, B. (2001). *Fast and Simple Horizontal Coordinate Assignment*. Graph Drawing (GD 2001), LNCS 2265, 31–44.
- Misue, K., Eades, P., Lai, W., & Sugiyama, K. (1995). Mental-Map stability damping.

## 1. Problem Statement
Given an `OrderedGraph` (with real nodes `0..N` and dummy waypoints `N..M`) and `AxisFrame` for `options.direction`, compute non-overlapping primary and secondary coordinates for all `M` vertices such that:
1. Long edges (dummy chains) are straightened as much as possible.
2. Nodes are balanced relative to their upper and lower neighbors (eliminating leftward/upward skew).
3. Adjacent vertices in every layer maintain at least `node_spacing` (for real nodes) or `edge_spacing` (for dummy corridors).

## 2. Algorithm (Brandes–Köpf 2001)
1. **Type-1 Conflict Marking**: Mark any non-inner segment `(u, v)` that crosses an inner segment `(d_a, d_b)` (where both `d_a, d_b >= N`), so vertical/horizontal alignment prioritizes straight inner segments over non-inner segments.
2. **Four Directional Passes** (`(up, left)`, `(up, right)`, `(down, left)`, `(down, right)`):
   - **Vertical Alignment**: For each vertex `v`, consider its upper (or lower) median neighbor(s). Align `v` to a non-conflicting median neighbor whose predecessor index advances monotonically, linking vertices into aligned blocks (`root[v]`, `align[v]`).
   - **Horizontal Compaction**: Group aligned blocks into classes (`sink[root]`, `shift[sink]`) and compute minimum non-overlapping secondary coordinates `x[v]` respecting exact vertex secondary extents (`node.height` or `node.width` for real nodes, `0.0` for dummy waypoints) plus spacing (`node_spacing` between real-real/real-dummy, `edge_spacing` between dummy-dummy).
3. **Balanced Median Combination**:
   - Shift all four layouts to align with the narrowest layout's extremal coordinate.
   - For every vertex `v`, sort the four candidate coordinates `[c0, c1, c2, c3]` and take the average of the middle two: `(c1 + c2) * 0.5`.
4. **Mental-Map Anchor Damping & Non-Overlap Enforcement**:
   - When `stability_weight > 0` and `MentalMapIndex` has prior coordinates, blend each matched real node gently toward its prior secondary coordinate, then execute a single forward/backward linear separation pass per layer to guarantee zero overlaps under all weights.
5. **World Projection**:
   - Project canonical `(primary, secondary)` coordinates via `AxisFrame` into world `(x, y)` for real `NodePlacement`s and dummy waypoint `Point`s.
