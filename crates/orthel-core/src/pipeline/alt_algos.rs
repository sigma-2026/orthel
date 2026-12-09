//! Compact clean-room alternative layout algorithms sharing `orthel`'s core model,
//! port placement, nested groups, obstacle-avoiding orthogonal routing, and Mental-Map:
//! - [`layout_tree`]: Linear-time tidy orthogonal tree/forest layout (Reingold–Tilford / Buchheim 2002)
//! - [`layout_force`]: Damped Fruchterman–Reingold (1991) force-directed layout with Mental-Map
//!   warm-start, 2D spatial hash grid repulsion, and 2D overlap removal.

use alloc::vec;
use alloc::vec::Vec;

use crate::error::OrthelError;
use crate::geom::math::{abs_f32, sqrt_f32};
use crate::geom::AxisFrame;
use crate::index::sort::sort_usize_by;
use crate::index::{Csr, MentalMapIndex};
use crate::model::{
    validate, Graph, LayoutMetrics, LayoutOptions, LayoutResult, NodePlacement, Point,
    PortPlacement,
};

use super::placement::{groups, ports};
use super::routing::geometry::{self, NodeSpatialIndex};

#[inline]
fn floor_i32(x: f32) -> i32 {
    let clamped = x.clamp(-1_000_000.0, 1_000_000.0);
    let ix = clamped as i32;
    if (ix as f32) > clamped {
        ix - 1
    } else {
        ix
    }
}

#[inline]
const fn hash_cell(cx: i32, cy: i32, mask: usize) -> usize {
    let h = cx.wrapping_mul(73_856_093) ^ cy.wrapping_mul(19_349_663);
    (h as usize) & mask
}

/// Merge two singly-linked variable-width contour chains (`cur` and `cand`) in `O(min(len1, len2))`
/// time with zero heap allocations, returning `(surviving_head, surviving_len, surviving_bias, shift)`.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn merge_contour_chains(
    c_l: &mut [f32],
    c_r: &mut [f32],
    c_next: &[usize],
    cur: usize,
    cur_len: usize,
    cur_bias: f32,
    cand: usize,
    cand_len: usize,
    cand_bias: f32,
    gap: f32,
) -> (usize, usize, f32, f32) {
    let overlap = cur_len.min(cand_len);
    let mut shift = f32::NEG_INFINITY;
    let mut p1 = cur;
    let mut p2 = cand;
    for _ in 0..overlap {
        let rv = c_r[p1] + cur_bias;
        let lv = c_l[p2] + cand_bias;
        shift = shift.max(rv + gap - lv);
        p1 = c_next[p1];
        p2 = c_next[p2];
    }
    if !shift.is_finite() {
        shift = gap;
    }

    let eff_cand_bias = cand_bias + shift;
    let (dst, dst_len, dst_bias, src, src_bias) = if cand_len <= cur_len {
        (cur, cur_len, cur_bias, cand, eff_cand_bias)
    } else {
        (cand, cand_len, eff_cand_bias, cur, cur_bias)
    };
    p1 = dst;
    p2 = src;
    for _ in 0..overlap {
        let sl = c_l[p2] + src_bias;
        if sl < c_l[p1] + dst_bias {
            c_l[p1] = sl - dst_bias;
        }
        let sr = c_r[p2] + src_bias;
        if sr > c_r[p1] + dst_bias {
            c_r[p1] = sr - dst_bias;
        }
        p1 = c_next[p1];
        p2 = c_next[p2];
    }

    (dst, dst_len, dst_bias, shift)
}

/// Execute tidy orthogonal tree/forest layout for `graph` using `options`.
#[inline(never)]
pub(crate) fn layout_tree(
    graph: &Graph,
    options: &LayoutOptions,
) -> Result<LayoutResult, OrthelError> {
    validate::validate(graph, options)?;
    let n = graph.nodes.len();
    if n == 0 {
        return Ok(LayoutResult::default());
    }

    let mental_map = MentalMapIndex::from_graph(graph);
    let frame = AxisFrame::new(options.direction);

    // 1. Build spanning forest via O(V + E) CSR BFS.
    let mut in_deg = vec![0_usize; n];
    let mut out_deg = vec![0_usize; n];
    for e in &graph.edges {
        let s = e.source_node as usize;
        let t = e.target_node as usize;
        if s != t {
            out_deg[s] += 1;
            in_deg[t] += 1;
        }
    }
    let (mut out_adj, mut out_cur) = Csr::allocate(&out_deg, 0_usize);
    for e in &graph.edges {
        let s = e.source_node as usize;
        let t = e.target_node as usize;
        if s != t {
            out_adj.push_at(&mut out_cur, s, t);
        }
    }

    let mut visited = vec![false; n];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut depth = vec![0_usize; n];
    let mut roots: Vec<usize> = Vec::new();
    let mut bfs_order: Vec<usize> = Vec::with_capacity(n);

    for pass in 0..2 {
        for u in 0..n {
            if visited[u] || (pass == 0 && in_deg[u] != 0) {
                continue;
            }
            visited[u] = true;
            roots.push(u);
            let mut head = bfs_order.len();
            bfs_order.push(u);
            while head < bfs_order.len() {
                let cur = bfs_order[head];
                head += 1;
                for &nxt in out_adj.row(cur) {
                    if !visited[nxt] {
                        visited[nxt] = true;
                        depth[nxt] = depth[cur] + 1;
                        children[cur].push(nxt);
                        bfs_order.push(nxt);
                    }
                }
            }
        }
    }

    for ch in &mut children {
        if ch.len() > 1 {
            sort_usize_by(ch, &mut |a, b| {
                if options.preserve_model_order {
                    return a.cmp(&b);
                }
                let oa = mental_map
                    .get(graph.nodes[a].id)
                    .map_or(u32::MAX, |p| p.order);
                let ob = mental_map
                    .get(graph.nodes[b].id)
                    .map_or(u32::MAX, |p| p.order);
                oa.cmp(&ob)
                    .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
            });
        }
    }

    // 2. Primary-axis depth extents & offsets.
    let layer_count = depth.iter().copied().max().unwrap_or(0) + 1;
    let mut depth_extent = vec![0.0_f32; layer_count];
    for (u, node) in graph.nodes.iter().enumerate() {
        depth_extent[depth[u]] = depth_extent[depth[u]].max(frame.dims(node.width, node.height).0);
    }
    let mut depth_offset = vec![0.0_f32; layer_count];
    let mut cursor_p = options.padding;
    for d in 0..layer_count {
        depth_offset[d] = cursor_p;
        cursor_p += depth_extent[d]
            + if d + 1 < layer_count {
                options.layer_spacing
            } else {
                0.0
            };
    }
    let total_primary = cursor_p + options.padding;

    let mut centers = tree_centers(
        graph,
        options,
        frame,
        &bfs_order,
        &roots,
        &mut children,
        false,
    );
    // Only unlocked forests qualify. Any extra edge (including loops and parallel
    // edges) would make sibling reordering affect non-tree routing constraints.
    if options.placement_strategy == crate::PlacementStrategy::Compact
        && !options.preserve_model_order
        && graph.previous_layout.is_none()
        && graph.ports.is_empty()
        && graph.groups.is_empty()
        && graph.nodes.iter().all(|n| n.group_id.is_none())
        && graph.edges.len() == n - roots.len()
    {
        let mut trial = children.clone();
        let candidate = tree_centers(graph, options, frame, &bfs_order, &roots, &mut trial, true);
        if candidate.2 < centers.2 {
            children = trial;
            centers = candidate;
        }
    }
    let (abs_center, shift_s, total_secondary) = centers;
    // Record actual layer order so a subsequent snapshot reproduces the chosen drawing.
    let mut rank = vec![0; n];
    let mut layer_cursor = vec![0u32; layer_count];
    let mut traversal = roots.clone();
    let mut cursor = 0;
    while cursor < traversal.len() {
        let u = traversal[cursor];
        cursor += 1;
        rank[u] = layer_cursor[depth[u]];
        layer_cursor[depth[u]] += 1;
        traversal.extend_from_slice(&children[u]);
    }

    let mut placed_nodes = Vec::with_capacity(n);
    for (u, node) in graph.nodes.iter().enumerate() {
        let d = depth[u];
        let (p_dim, s_dim) = frame.dims(node.width, node.height);
        let p_coord = depth_offset[d] + (depth_extent[d] - p_dim) * 0.5;
        let s_coord = (abs_center[u] + shift_s) - s_dim * 0.5;
        let (x, y) = frame.to_world_origin(p_coord, p_dim, s_coord, total_primary);
        placed_nodes.push(NodePlacement {
            id: node.id,
            x,
            y,
            width: node.width,
            height: node.height,
            layer: d as u32,
            order: rank[u],
        });
    }

    let (base_w, base_h) = frame.to_world_bounds(total_primary, total_secondary);
    Ok(finalize_alt_layout(
        graph,
        options,
        &mental_map,
        placed_nodes,
        base_w,
        base_h,
        layer_count as u32,
    ))
}

#[inline(never)]
fn tree_centers(
    graph: &Graph,
    options: &LayoutOptions,
    frame: AxisFrame,
    bfs_order: &[usize],
    roots: &[usize],
    children: &mut [Vec<usize>],
    compact: bool,
) -> (Vec<f32>, f32, f32) {
    let n = graph.nodes.len();
    // 3. Bottom-up Reingold–Tilford / Buchheim contour merging with zero extra Vec allocs.
    let mut c_l = vec![0.0_f32; n];
    let mut c_r = vec![0.0_f32; n];
    let mut c_next = vec![usize::MAX; n];
    let mut c_len = vec![1_usize; n];
    let mut c_bias = vec![0.0_f32; n];
    let mut rel_offset = vec![0.0_f32; n];

    for &u in bfs_order.iter().rev() {
        let half_s = frame.dims(graph.nodes[u].width, graph.nodes[u].height).1 * 0.5;
        let ch = &mut children[u];
        if compact && (2..=8).contains(&ch.len()) && ch.iter().all(|&c| c_len[c] <= 32) {
            // Try one sibling swap. Read contours without changing them; only the
            // winning order is merged into the parent's contour.
            let score = |ch: &[usize]| {
                let mut right = [f32::NEG_INFINITY; 32];
                let mut leftmost = f32::INFINITY;
                let mut rightmost = f32::NEG_INFINITY;
                for (i, &c) in ch.iter().enumerate() {
                    let mut shift = if i == 0 { 0.0 } else { f32::NEG_INFINITY };
                    let mut p = c;
                    for &r in &right[..c_len[c]] {
                        shift = shift.max(r + options.node_spacing - (c_l[p] + c_bias[c]));
                        p = c_next[p];
                    }
                    p = c;
                    for r in &mut right[..c_len[c]] {
                        leftmost = leftmost.min(c_l[p] + c_bias[c] + shift);
                        *r = r.max(c_r[p] + c_bias[c] + shift);
                        rightmost = rightmost.max(*r);
                        p = c_next[p];
                    }
                }
                rightmost - leftmost
            };
            let mut best = score(ch);
            let mut swap = (0, 0);
            for i in 0..ch.len() {
                for j in i + 1..ch.len() {
                    ch.swap(i, j);
                    let w = score(ch);
                    if w < best {
                        best = w;
                        swap = (i, j);
                    }
                    ch.swap(i, j);
                }
            }
            ch.swap(swap.0, swap.1);
        }
        let ch = &ch[..];
        if ch.is_empty() {
            c_l[u] = -half_s;
            c_r[u] = half_s;
            continue;
        }

        let c0 = ch[0];
        rel_offset[c0] = 0.0;
        let mut cur = c0;
        let mut cur_len = c_len[c0];
        let mut cur_bias = c_bias[c0];

        for &c in &ch[1..] {
            let (nh, nl, nb, shift) = merge_contour_chains(
                &mut c_l,
                &mut c_r,
                &c_next,
                cur,
                cur_len,
                cur_bias,
                c,
                c_len[c],
                c_bias[c],
                options.node_spacing,
            );
            cur = nh;
            cur_len = nl;
            cur_bias = nb;
            rel_offset[c] = shift;
        }

        let mid = 0.5 * (rel_offset[c0] + rel_offset[ch[ch.len() - 1]]);
        for &c in ch {
            rel_offset[c] -= mid;
        }
        cur_bias -= mid;
        c_bias[u] = cur_bias;
        c_l[u] = -half_s - cur_bias;
        c_r[u] = half_s - cur_bias;
        c_next[u] = cur;
        c_len[u] = cur_len + 1;
    }

    // 4. Top-down secondary placement across forest roots and children.
    let mut abs_center = vec![0.0_f32; n];
    if !roots.is_empty() {
        let r0 = roots[0];
        abs_center[r0] = 0.0;
        let mut acc_head = r0;
        let mut acc_len = c_len[r0];
        let mut acc_bias = c_bias[r0];
        let root_gap = options.node_spacing * 1.5;

        for &r in &roots[1..] {
            let (nh, nl, nb, shift) = merge_contour_chains(
                &mut c_l, &mut c_r, &c_next, acc_head, acc_len, acc_bias, r, c_len[r], c_bias[r],
                root_gap,
            );
            acc_head = nh;
            acc_len = nl;
            acc_bias = nb;
            abs_center[r] = shift;
        }
    }

    for &u in bfs_order {
        let base = abs_center[u];
        for &c in &children[u] {
            abs_center[c] = base + rel_offset[c];
        }
    }

    let mut min_s = f32::INFINITY;
    let mut max_s = f32::NEG_INFINITY;
    for (u, node) in graph.nodes.iter().enumerate() {
        let half_s = frame.dims(node.width, node.height).1 * 0.5;
        min_s = min_s.min(abs_center[u] - half_s);
        max_s = max_s.max(abs_center[u] + half_s);
    }
    let shift_s = options.padding - min_s;
    let total_secondary = (max_s - min_s) + options.padding * 2.0;

    (abs_center, shift_s, total_secondary)
}

/// Execute clean-room damped Fruchterman–Reingold (1991) force-directed layout with
/// Mental-Map warm-start, 2D spatial hash grid repulsion, and 2D overlap removal.
#[inline(never)]
pub(crate) fn layout_force(
    graph: &Graph,
    options: &LayoutOptions,
) -> Result<LayoutResult, OrthelError> {
    validate::validate(graph, options)?;
    let node_count = graph.nodes.len();
    if node_count == 0 {
        return Ok(LayoutResult::default());
    }

    let mental_map = MentalMapIndex::from_graph(graph);
    let mut avg_dim = 0.0_f32;
    for node in &graph.nodes {
        avg_dim += (node.width + node.height) * 0.5;
    }
    avg_dim /= node_count as f32;
    let spring_k = (avg_dim + options.node_spacing + options.layer_spacing * 0.5).max(80.0);
    let spring_k2 = spring_k * spring_k;

    // 1. Deterministic initial layout (grid spiral or Mental-Map warm-start).
    let mut pos = vec![Point::default(); node_count];
    let cols = (sqrt_f32(node_count as f32) as usize).max(1);
    for (i, node) in graph.nodes.iter().enumerate() {
        if options.stability_weight > 0.0 {
            if let Some(prev) = mental_map.get(node.id) {
                pos[i] = Point::new(prev.x + node.width * 0.5, prev.y + node.height * 0.5);
                continue;
            }
        }
        let col = (i % cols) as f32;
        let row = (i / cols) as f32;
        pos[i] = Point::new(
            col * spring_k * 1.15 + ((row as usize % 2) as f32) * (spring_k * 0.35),
            row * spring_k * 1.15,
        );
    }

    // 2. Bounded Fruchterman–Reingold iterations using a zero-alloc-per-iter 2D spatial hash grid.
    let iters = if node_count > 400 { 20 } else { 36 };
    let mut delta = vec![Point::default(); node_count];
    let cutoff = spring_k * 3.5;
    let cutoff2 = cutoff * cutoff;
    let inv_cell = 1.0 / cutoff.max(1.0);
    let table_size = (node_count * 2).next_power_of_two().clamp(64, 4096);
    let mask = table_size - 1;
    let mut heads = vec![usize::MAX; table_size];
    let mut next_in_cell = vec![usize::MAX; node_count];
    let mut cell_x = vec![0_i32; node_count];
    let mut cell_y = vec![0_i32; node_count];
    let max_step_base = spring_k * 1.5;

    for iter in 0..iters {
        delta.fill(Point::default());
        heads.fill(usize::MAX);
        let temp = max_step_base * (1.0 - (iter as f32) / (iters as f32 + 1.0));

        for u in 0..node_count {
            let cx = floor_i32(pos[u].x * inv_cell);
            let cy = floor_i32(pos[u].y * inv_cell);
            cell_x[u] = cx;
            cell_y[u] = cy;
            let h = hash_cell(cx, cy, mask);
            next_in_cell[u] = heads[h];
            heads[h] = u;
        }

        for u in 0..node_count {
            let pu = pos[u];
            let (cx, cy) = (cell_x[u], cell_y[u]);
            for d_idx in 0..9_i32 {
                let ncx = cx + (d_idx % 3) - 1;
                let ncy = cy + (d_idx / 3) - 1;
                let mut v = heads[hash_cell(ncx, ncy, mask)];
                let mut steps = 0_usize;
                while v != usize::MAX && steps < 48 {
                    steps += 1;
                    if v > u && cell_x[v] == ncx && cell_y[v] == ncy {
                        let rx = pu.x - pos[v].x;
                        let ry = pu.y - pos[v].y;
                        let dist2 = rx * rx + ry * ry;
                        if dist2 < cutoff2 {
                            let inv = spring_k2 / dist2.max(1.0);
                            add_force_pair(&mut delta, u, v, rx * inv, ry * inv);
                        }
                    }
                    v = next_in_cell[v];
                }
            }
        }

        for edge in &graph.edges {
            let (src, tgt) = (edge.source_node as usize, edge.target_node as usize);
            if src == tgt {
                continue;
            }
            let (rx, ry) = (pos[tgt].x - pos[src].x, pos[tgt].y - pos[src].y);
            let scale = sqrt_f32((rx * rx + ry * ry).max(1.0)) / spring_k;
            add_force_pair(&mut delta, src, tgt, rx * scale, ry * scale);
        }

        if options.stability_weight > 0.0 && !mental_map.is_empty() {
            let pull = options.stability_weight * 0.35;
            for (u, node) in graph.nodes.iter().enumerate() {
                if let Some(prev) = mental_map.get(node.id) {
                    delta[u].x += (prev.x + node.width * 0.5 - pos[u].x) * pull;
                    delta[u].y += (prev.y + node.height * 0.5 - pos[u].y) * pull;
                }
            }
        }

        for u in 0..node_count {
            let d = delta[u];
            let mag = sqrt_f32(d.x * d.x + d.y * d.y);
            if mag > 1e-4 {
                let scale = mag.min(temp) / mag;
                pos[u].x += d.x * scale;
                pos[u].y += d.y * scale;
            }
        }
    }

    // 3. 2D minimum-penetration overlap removal + exact sweep-line guarantee fallback.
    let gap = options.node_spacing.max(8.0);
    let mut order: Vec<usize> = crate::index::sort::iota(node_count);
    for pass in 0..13 {
        sort_usize_by(&mut order, &mut |a, b| {
            crate::geom::math::cmp_f32(
                pos[a].x - graph.nodes[a].width * 0.5,
                pos[b].x - graph.nodes[b].width * 0.5,
            )
            .then_with(|| a.cmp(&b))
        });
        if pass < 12 {
            let mut any_moved = false;
            for i in 0..node_count {
                let u = order[i];
                let u_right = pos[u].x + graph.nodes[u].width * 0.5 + gap;
                for &v in &order[(i + 1)..] {
                    if pos[v].x - graph.nodes[v].width * 0.5 >= u_right {
                        break;
                    }
                    let (pen_x, pen_y) = pair_overlap(&pos, &graph.nodes, u, v, gap);
                    if pen_x > 0.0 && pen_y > 0.0 {
                        let (ax, bx, pen) = if pen_x <= pen_y {
                            (pos[u].x, pos[v].x, pen_x)
                        } else {
                            (pos[u].y, pos[v].y, pen_y)
                        };
                        let d = (pen * 0.5 + 0.25) * if ax <= bx { 1.0 } else { -1.0 };
                        if pen_x <= pen_y {
                            pos[u].x -= d;
                            pos[v].x += d;
                        } else {
                            pos[u].y -= d;
                            pos[v].y += d;
                        }
                        any_moved = true;
                    }
                }
            }
            if !any_moved {
                break;
            }
        } else {
            for i in 1..node_count {
                let v = order[i];
                loop {
                    let mut pushed = false;
                    for &u in &order[..i] {
                        let (pen_x, pen_y) = pair_overlap(&pos, &graph.nodes, u, v, gap);
                        if pen_x > 0.0 && pen_y > 0.0 {
                            pos[v].x = pos[u].x
                                + (graph.nodes[u].width + graph.nodes[v].width) * 0.5
                                + gap
                                + 0.25;
                            pushed = true;
                        }
                    }
                    if !pushed {
                        break;
                    }
                }
            }
        }
    }

    // 4. Normalize to `[padding ..]` origin.
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (u, node) in graph.nodes.iter().enumerate() {
        let x0 = pos[u].x - node.width * 0.5;
        let y0 = pos[u].y - node.height * 0.5;
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x0 + node.width);
        max_y = max_y.max(y0 + node.height);
    }
    let sx = options.padding - min_x;
    let sy = options.padding - min_y;

    let mut placed_nodes: Vec<NodePlacement> = Vec::with_capacity(node_count);
    for (u, node) in graph.nodes.iter().enumerate() {
        placed_nodes.push(NodePlacement {
            id: node.id,
            x: pos[u].x - node.width * 0.5 + sx,
            y: pos[u].y - node.height * 0.5 + sy,
            width: node.width,
            height: node.height,
            layer: 0,
            order: u as u32,
        });
    }

    let base_w = (max_x - min_x) + options.padding * 2.0;
    let base_h = (max_y - min_y) + options.padding * 2.0;
    Ok(finalize_alt_layout(
        graph,
        options,
        &mental_map,
        placed_nodes,
        base_w,
        base_h,
        1,
    ))
}

/// Shared finalizer for alternative algorithms: places ports, nested groups,
/// strict 90-degree obstacle-avoiding orthogonal routes, and edge labels.
#[inline(never)]
fn finalize_alt_layout(
    graph: &Graph,
    options: &LayoutOptions,
    mental_map: &MentalMapIndex,
    mut placed_nodes: Vec<NodePlacement>,
    mut width: f32,
    mut height: f32,
    layer_count: u32,
) -> LayoutResult {
    let mut placed_ports: Vec<PortPlacement> =
        ports::place_ports(graph, &placed_nodes, options.direction);
    let mut placed_groups = groups::compute_group_bounds(
        graph,
        &placed_nodes,
        options.group_padding,
        options.group_padding_top,
    );

    // Negative-origin shift & final canvas expansion are handled uniformly below.

    let spatial = NodeSpatialIndex::build(&placed_nodes);
    let horizontal = options.direction.is_horizontal();
    let clearance = (options.node_spacing * 0.25)
        .min(options.edge_spacing * 0.5)
        .max(3.0);

    let mut self_loop_slots = vec![0_usize; graph.nodes.len()];
    let mut edges = Vec::with_capacity(graph.edges.len());

    for e in &graph.edges {
        let s_idx = e.source_node as usize;
        let t_idx = e.target_node as usize;
        let is_self_loop = s_idx == t_idx;
        let (s_pt, s_side, t_pt, t_side) = geometry::resolve_edge_endpoints(
            e,
            &placed_nodes,
            &placed_ports,
            options.direction,
            false,
            0.5,
            0.5,
        );

        let raw = if is_self_loop {
            let slot = self_loop_slots[s_idx];
            self_loop_slots[s_idx] += 1;
            let margin =
                options.edge_spacing.max(12.0) + (slot as f32) * options.edge_spacing.max(8.0);
            geometry::route_self_loop(&placed_nodes[s_idx], s_pt, s_side, t_pt, t_side, margin)
        } else {
            let mut pts = vec![s_pt];
            let track = if horizontal {
                (s_pt.x + t_pt.x) * 0.5
            } else {
                (s_pt.y + t_pt.y) * 0.5
            };
            geometry::append_channel_hop(&mut pts, s_pt, t_pt, track, horizontal);
            pts
        };

        edges.push(geometry::finalize_edge_route(
            e.id,
            false,
            raw,
            &placed_nodes,
            &spatial,
            s_idx,
            t_idx,
            clearance,
            placed_nodes.len() > 250 && options.algorithm == crate::model::LayoutAlgorithm::Force,
        ));
    }

    geometry::place_all_edge_labels(
        &mut edges,
        &graph.edges,
        None,
        &placed_nodes,
        &spatial,
        options.edge_spacing,
    );

    super::normalize_result_bounds(
        graph,
        options,
        &mut placed_nodes,
        &mut placed_ports,
        &mut placed_groups,
        &mut edges,
        &mut width,
        &mut height,
    );

    let mean_displacement = mental_map.mean_displacement(graph, &placed_nodes);

    LayoutResult {
        width,
        height,
        nodes: placed_nodes,
        ports: placed_ports,
        edges,
        groups: placed_groups,
        metrics: LayoutMetrics {
            layer_count,
            reversed_edges: 0,
            crossings: 0,
            mean_displacement,
        },
    }
}

#[inline(never)]
fn add_force_pair(delta: &mut [Point], u: usize, v: usize, fx: f32, fy: f32) {
    delta[u].x += fx;
    delta[u].y += fy;
    delta[v].x -= fx;
    delta[v].y -= fy;
}

#[inline(never)]
fn pair_overlap(
    pos: &[Point],
    nodes: &[crate::model::Node],
    u: usize,
    v: usize,
    gap: f32,
) -> (f32, f32) {
    let pen_x = (nodes[u].width + nodes[v].width) * 0.5 + gap - abs_f32(pos[v].x - pos[u].x);
    let pen_y = (nodes[u].height + nodes[v].height) * 0.5 + gap - abs_f32(pos[v].y - pos[u].y);
    (pen_x, pen_y)
}
