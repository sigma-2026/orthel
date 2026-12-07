# Clean-Room Specification — M2: Fast Bilayer Crossing Minimization & Port Constraints

## Permitted Academic References
- Barth, W., Jünger, M., & Mutzel, P. (2004). *Simple and Efficient Bilayer Cross Counting*. Journal of Graph Algorithms and Applications, 8(2), 179–194.
- Sugiyama, K., Tagawa, S., & Toda, M. (1981). Barycenter heuristic & adjacent transposition.
- Misue, K., Eades, P., Lai, W., & Sugiyama, K. (1995). Mental-Map prior-order preservation.

## 1. O(|E| log |V|) Bilayer Cross Counting
- For adjacent layers `(L_i, L_{i+1})`:
  - Sort all segments `(pos(u), pos(v))` ascending by `(pos(u), pos(v))`.
  - Maintain a Binary Indexed Tree (Fenwick tree) over `pos(v)` in `0..|L_{i+1}|`.
  - For each segment in sorted order, add the number of previously inserted endpoints strictly greater than `pos(v)` (`inserted_so_far - bit.prefix_sum(pos(v))`), then increment `bit[pos(v)]`.
  - Total complexity per adjacent pair: `O(|E_i| log |L_{i+1}|)` instead of `O(|E_i|^2)`.

## 2. Crossing Minimization Sweeps + Adjacent Transpose
- Seed initial layer order deterministically from `MentalMapIndex` (real nodes) and incident endpoints (dummy nodes).
- Run alternating forward/backward barycenter sweeps blending neighbor barycenters (with port-order fractional bias) and Mental-Map prior order using `options.stability_weight`.
- When `stability_weight < 0.9`, apply a bounded adjacent-exchange transpose pass: swap adjacent nodes `(a, b)` in a layer iff the local crossing count strictly decreases and the swap does not invert two Mental-Map-pinned nodes under high stability.
- Track the best layer ordering observed across all sweeps (`best_crossings`), returning the strictly best ordering.

## 3. Full Four-Mode Port Constraints
- `PortConstraint::Free`: Assign each `PortSide::Auto` port to the natural boundary side facing its incident edges' majority target/source direction (East/West for horizontal flow, South/North for vertical flow), and order ports along each side by connected neighbor secondary coordinate.
- `PortConstraint::FixedSide`: Preserve the port's resolved side; optimize slot ordering along that side using the mean secondary coordinate of connected neighbors.
- `PortConstraint::FixedOrder`: Preserve both side and explicit `(port.order, port.id)` ordering.
- `PortConstraint::FixedPosition`: Preserve exact `(node.x + port.offset_x, node.y + port.offset_y)`.
