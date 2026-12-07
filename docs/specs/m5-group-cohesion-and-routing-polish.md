# Clean-Room Specification — M5: Group Cohesion, Multi-Edge Fan-Out & Placement Strategy

## Permitted Academic References
- Sugiyama, K., Tagawa, S., & Toda, M. (1981). Clustered / constrained vertex ordering within layers.
- Sander, G. (2004). Orthogonal edge routing & distributed anchor attachment on node boundaries.

## 1. Group Cohesion & Bounding-Box Separation
- **In-Layer Contiguity (Stage 3)**: When any layer contains grouped nodes (`node.group_id == Some(g)`), apply a deterministic group-cohesion pass after crossing sweeps:
  - Partition vertices in the layer into contiguous clusters: each distinct `group_id` forms one cluster (preserving the internal relative order computed by crossing minimization); ungrouped real nodes and dummy vertices remain singleton clusters.
  - Score each cluster by the mean index of its members in the layer, sort clusters ascending by `(mean_index, min_member_key)`, and flatten back into the layer.
  - Result: Nodes belonging to the same `group_id` are never interleaved by nodes of another `group_id` within a layer.
- **Inter-Group Separation (Stage 4)**: When two adjacent real nodes `(a, b)` in a layer belong to different group memberships (`group_id(a) != group_id(b)`):
  - If both are grouped in different groups, add `2.0 * group_padding` extra secondary gap.
  - If exactly one is grouped, add `group_padding` extra secondary gap.
  - Result: Distinct `GroupBounds` boxes along the secondary axis never intersect.

## 2. Portless Multi-Edge Anchor Distribution (Stage 5)
- When multiple portless edges attach to the same `(node_idx, resolved_side)`:
  - Count how many portless edges attach to that side (`total`) and assign each edge a deterministic slot `slot in 0..total`.
  - Place anchor at `t = (slot + 1) / (total + 1)` along the side (matching port slot spacing) instead of stacking all portless edges at `t = 0.5`.
  - Result: Parallel portless edges fan out cleanly from distinct anchor points with zero overlapping stubs.

## 3. Placement Strategy Selection (Zero ABI Breakage)
- Add `PlacementStrategy` (`Balanced` = Brandes–Köpf 2001 default; `Compact` = centered layer-aligned) to `LayoutOptions`.
- Encode inside bit 0 (`0x01`) of the existing reserved `flags: u32` field in `OTHL` v1 (`ABI_VERSION = 1` remains 100% backwards-compatible).
