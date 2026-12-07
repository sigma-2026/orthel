# Clean-Room Specification — M4: Left-Edge Orthogonal Channel Routing

## Permitted Academic References
- Sander, G. (2004). *Orthogonal Edge Routing for Layered Graphs*.
- Hashimoto, A., & Stevens, J. (1971). *Wire Routing by Optimizing Channel Assignment within Large Apertures* (Left-Edge interval-graph track packing).

## 1. Per-Channel Interval Track Assignment
- Between every consecutive pair of layers `(l, l + 1)`, every segment `(a -> b)` crossing the channel defines a secondary-axis interval `[min(s_a, s_b), max(s_a, s_b)]`.
- Apply greedy **Left-Edge** interval packing:
  - Sort non-degenerate segments in channel `l` by `(interval_start, interval_end, segment_id)`.
  - Assign each segment to the lowest track `t >= 0` whose last occupied end coordinate is strictly less than `interval_start` (with margin `EPS`).
  - Place track `t` symmetrically centered inside the channel gap between layer `l`'s trailing edge and layer `l + 1`'s leading edge, spaced by `min(options.edge_spacing, available_gap / (track_count + 1))`.
- Result: Non-overlapping parallel vertical/horizontal channel segments share tracks compactly, while overlapping intervals are guaranteed distinct tracks with zero coincident overlap.

## 2. Multi-Layer Long-Edge Corridor Routing
- For any edge with `edge_chains[e]` = `[d_1, ..., d_k]`:
  - Walk the full chain `[source_anchor, d_1, ..., d_k, target_anchor]` (reversed cleanly if `we.reversed` so polyline always runs from original `source` to original `target`).
  - Route each consecutive hop through its assigned inter-layer channel track coordinate, passing directly through each dummy waypoint's `(primary_center, secondary)` corridor (which Brandes–Köpf already separated from all real nodes in that layer!).
  - Simplify consecutive duplicate and collinear points while guaranteeing every segment is strictly 90-degree horizontal or vertical.

## 3. Multi-Self-Loop & Feedback Routing
- Multiple self-loops attached to the same node receive sequential loop slot indices `0, 1, 2, ...` with distinct outer margins `margin_0 + slot * options.edge_spacing` so nested self-loops never coincide.
- Reversed feedback edges route cleanly from their original source to original target via the same channel + dummy-corridor infrastructure with `was_reversed = true`.
