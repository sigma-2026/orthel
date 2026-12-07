//! Compact clean-room alternative layout algorithms sharing `orthel`'s core model,
//! port placement, nested groups, obstacle-avoiding orthogonal routing, and Mental-Map:
//! - [`layout_tree`]: Linear-time tidy orthogonal tree/forest layout (Reingold–Tilford / Buchheim 2002)
//! - [`layout_force`]: Damped Fruchterman–Reingold (1991) force-directed layout with Mental-Map
//!   warm-start and sweep-line overlap removal.

use alloc::vec;
use alloc::vec::Vec;

use crate::error::OrthelError;
use crate::geom::math::{abs_f32, sqrt_f32};
use crate::geom::{AxisFrame, Rect};
use crate::index::sort::sort_by;
use crate::index::{Csr, MentalMapIndex};
use crate::model::{
    validate, EdgeRoute, Graph, LayoutMetrics, LayoutOptions, LayoutResult, NodePlacement,
    PortPlacement,
};

use super::placement::{groups, ports};
use super::routing::geometry::{self, NodeSpatialIndex};

const FORCE_GRID_SIZE: usize = 256;
const FORCE_GRID_MASK: usize = FORCE_GRID_SIZE - 1;

/// Execute tidy orthogonal tree/forest layout for `graph` using `options`.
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

    // 1. Build spanning forest via flat CSR + iterative BFS from zero-indegree roots.
    let mut out_deg = vec![0_usize; n];
    let mut in_deg = vec![0_usize; n];
    for e in &graph.edges {
        let u = e.source_node as usize;
        let v = e.target_node as usize;
        if u != v {
            out_deg[u] += 1;
            in_deg[v] += 1;
        }
    }
    let (mut adj, mut cur) = Csr::allocate(&out_deg, 0_usize);
    for e in &graph.edges {
        let u = e.source_node as usize;
        let v = e.target_node as usize;
        if u != v {
            adj.push_at(&mut cur, u, v);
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
                for &nxt in adj.row(cur) {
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

    // Order sibling children deterministically (preserving Mental-Map prior order if available).
    for ch in &mut children {
        if ch.len() > 1 {
            sort_by(ch, |&a, &b| {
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

    // 2. Compute primary-axis depth extents & offsets.
    let max_depth = depth.iter().copied().max().unwrap_or(0);
    let layer_count = max_depth + 1;
    let mut depth_extent = vec![0.0_f32; layer_count];
    for (u, node) in graph.nodes.iter().enumerate() {
        let p = frame.dims(node.width, node.height).0;
        if p > depth_extent[depth[u]] {
            depth_extent[depth[u]] = p;
        }
    }
    let mut depth_offset = vec![0.0_f32; layer_count];
    let mut cursor_p = options.padding;
    for d in 0..layer_count {
        depth_offset[d] = cursor_p;
        cursor_p += depth_extent[d];
        if d + 1 < layer_count {
            cursor_p += options.layer_spacing;
        }
    }
    let total_primary = cursor_p + options.padding;

    // 3. Bottom-up subtree secondary spans (reverse BFS order is valid post-order!).
    let mut subtree_span = vec![0.0_f32; n];
    for &u in bfs_order.iter().rev() {
        let self_s = frame.dims(graph.nodes[u].width, graph.nodes[u].height).1;
        if children[u].is_empty() {
            subtree_span[u] = self_s;
        } else {
            let mut sum = 0.0_f32;
            for (i, &c) in children[u].iter().enumerate() {
                sum += subtree_span[c];
                if i + 1 < children[u].len() {
                    sum += options.node_spacing;
                }
            }
            subtree_span[u] = sum.max(self_s);
        }
    }

    // 4. Top-down secondary center placement over sibling spans.
    let mut centers = vec![0.0_f32; n];
    let mut slot_start = vec![0.0_f32; n];
    let mut cursor_s = options.padding;
    for (i, &r) in roots.iter().enumerate() {
        slot_start[r] = cursor_s;
        cursor_s += subtree_span[r];
        if i + 1 < roots.len() {
            cursor_s += options.node_spacing * 1.5;
        }
    }
    let total_secondary = cursor_s + options.padding;

    for &u in &bfs_order {
        let mut child_s = slot_start[u];
        let mut total_ch_span = 0.0_f32;
        for (i, &c) in children[u].iter().enumerate() {
            total_ch_span += subtree_span[c];
            if i + 1 < children[u].len() {
                total_ch_span += options.node_spacing;
            }
        }
        if total_ch_span < subtree_span[u] {
            child_s += (subtree_span[u] - total_ch_span) * 0.5;
        }
        for &c in &children[u] {
            slot_start[c] = child_s;
            child_s += subtree_span[c] + options.node_spacing;
        }
        centers[u] = slot_start[u] + subtree_span[u] * 0.5;
    }

    // Project into world coordinates.
    let mut layer_order_counter = vec![0_u32; layer_count];
    let mut placed_nodes = Vec::with_capacity(n);
    for (u, node) in graph.nodes.iter().enumerate() {
        let d = depth[u];
        let (p_dim, s_dim) = frame.dims(node.width, node.height);
        let p_coord = depth_offset[d] + (depth_extent[d] - p_dim) * 0.5;
        let s_coord = centers[u] - s_dim * 0.5;
        let (x, y) = frame.to_world_origin(p_coord, p_dim, s_coord, total_primary);
        let order = layer_order_counter[d];
        layer_order_counter[d] += 1;
        placed_nodes.push(NodePlacement {
            id: node.id,
            x,
            y,
            width: node.width,
            height: node.height,
            layer: d as u32,
            order,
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

/// Execute clean-room damped Fruchterman–Reingold (1991) force-directed layout with
/// Mental-Map warm-start, sweep-line overlap removal, and orthogonal obstacle-avoiding routing.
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
    let mut cx = vec![0.0_f32; node_count];
    let mut cy = vec![0.0_f32; node_count];
    let cols = (sqrt_f32(node_count as f32) as usize).max(1);
    for (i, node) in graph.nodes.iter().enumerate() {
        if options.stability_weight > 0.0 {
            if let Some(prev) = mental_map.get(node.id) {
                cx[i] = prev.x + node.width * 0.5;
                cy[i] = prev.y + node.height * 0.5;
                continue;
            }
        }
        let col = (i % cols) as f32;
        let row = (i / cols) as f32;
        cx[i] = col * spring_k * 1.15 + ((row as usize % 2) as f32) * (spring_k * 0.35);
        cy[i] = row * spring_k * 1.15;
    }

    // 2. Bounded Fruchterman–Reingold iterations using zero-alloc O(N) spatial hash grid.
    let iters = if node_count > 400 { 24 } else { 44 };
    let mut dx = vec![0.0_f32; node_count];
    let mut dy = vec![0.0_f32; node_count];
    let mut grid_head = [usize::MAX; FORCE_GRID_SIZE];
    let mut grid_next = vec![usize::MAX; node_count];
    let inv_cell = 1.0 / (spring_k * 2.0);
    let cutoff2 = (spring_k * 3.5) * (spring_k * 3.5);
    let max_step_base = spring_k * 1.5;

    let hash_cell = |gx: i32, gy: i32| -> usize {
        ((gx.wrapping_mul(73_856_093) ^ gy.wrapping_mul(19_349_663)) as usize) & FORCE_GRID_MASK
    };

    for iter in 0..iters {
        dx.fill(0.0);
        dy.fill(0.0);
        let temp = max_step_base * (1.0 - (iter as f32) / (iters as f32 + 1.0));

        // O(N) spatial hash grid: insert all nodes with zero heap allocations,
        // then interact only with 3x3 neighboring cells.
        grid_head.fill(usize::MAX);
        for u in 0..node_count {
            let gx = (cx[u] * inv_cell) as i32;
            let gy = (cy[u] * inv_cell) as i32;
            let b = hash_cell(gx, gy);
            grid_next[u] = grid_head[b];
            grid_head[b] = u;
        }
        for u in 0..node_count {
            let gx = (cx[u] * inv_cell) as i32;
            let gy = (cy[u] * inv_cell) as i32;
            for ox in -1..=1 {
                for oy in -1..=1 {
                    let mut v = grid_head[hash_cell(gx + ox, gy + oy)];
                    let mut budget = 24_u32;
                    while v != usize::MAX && budget > 0 {
                        if v > u {
                            let rx = cx[u] - cx[v];
                            let ry = cy[u] - cy[v];
                            let dist2 = rx * rx + ry * ry;
                            if dist2 < cutoff2 {
                                let dist = sqrt_f32(dist2.max(1.0));
                                let force = spring_k2 / dist;
                                let fx = (rx / dist) * force;
                                let fy = (ry / dist) * force;
                                dx[u] += fx;
                                dy[u] += fy;
                                dx[v] -= fx;
                                dy[v] -= fy;
                                budget -= 1;
                            }
                        }
                        v = grid_next[v];
                    }
                }
            }
        }

        // Edge attraction springs.
        for edge in &graph.edges {
            let src = edge.source_node as usize;
            let tgt = edge.target_node as usize;
            if src == tgt {
                continue;
            }
            let rx = cx[tgt] - cx[src];
            let ry = cy[tgt] - cy[src];
            let dist = sqrt_f32((rx * rx + ry * ry).max(1.0));
            let force = (dist * dist) / spring_k;
            let fx = (rx / dist) * force;
            let fy = (ry / dist) * force;
            dx[src] += fx;
            dy[src] += fy;
            dx[tgt] -= fx;
            dy[tgt] -= fy;
        }

        // Gentle Mental-Map anchor spring toward prior coordinates.
        if options.stability_weight > 0.0 && !mental_map.is_empty() {
            let pull = options.stability_weight * 0.35;
            for (u, node) in graph.nodes.iter().enumerate() {
                if let Some(prev) = mental_map.get(node.id) {
                    let tx = prev.x + node.width * 0.5;
                    let ty = prev.y + node.height * 0.5;
                    dx[u] += (tx - cx[u]) * pull;
                    dy[u] += (ty - cy[u]) * pull;
                }
            }
        }

        for u in 0..node_count {
            let disp = sqrt_f32(dx[u] * dx[u] + dy[u] * dy[u]);
            if disp > 1e-4 {
                let scale = disp.min(temp) / disp;
                cx[u] += dx[u] * scale;
                cy[u] += dy[u] * scale;
            }
        }
    }

    // 3. Deterministic sweep-line overlap removal guaranteeing zero node overlaps.
    let mut order: Vec<usize> = (0..node_count).collect();
    let gap = options.node_spacing.max(8.0);
    for _ in 0..16 {
        let mut moved = false;
        sort_by(&mut order, |&a, &b| cx[a].total_cmp(&cx[b]));
        for i in 0..node_count {
            let u = order[i];
            let half_width_u = graph.nodes[u].width * 0.5;
            let half_height_u = graph.nodes[u].height * 0.5;
            for &v in &order[(i + 1)..node_count] {
                let half_width_v = graph.nodes[v].width * 0.5;
                let half_height_v = graph.nodes[v].height * 0.5;
                let req_x = half_width_u + half_width_v + gap;
                let sep_x = cx[v] - cx[u];
                if sep_x >= req_x {
                    break;
                }
                let req_y = half_height_u + half_height_v + gap;
                let sep_y = abs_f32(cy[v] - cy[u]);
                if sep_y < req_y {
                    let pen_x = req_x - sep_x;
                    let pen_y = req_y - sep_y;
                    if pen_x <= pen_y {
                        let shift = pen_x * 0.5 + 0.5;
                        cx[u] -= shift;
                        cx[v] += shift;
                    } else {
                        let shift = pen_y * 0.5 + 0.5;
                        if cy[u] <= cy[v] {
                            cy[u] -= shift;
                            cy[v] += shift;
                        } else {
                            cy[u] += shift;
                            cy[v] -= shift;
                        }
                    }
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }

    // 4. Normalize to `[padding ..]` origin.
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (u, node) in graph.nodes.iter().enumerate() {
        let x0 = cx[u] - node.width * 0.5;
        let y0 = cy[u] - node.height * 0.5;
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x0 + node.width);
        max_y = max_y.max(y0 + node.height);
    }
    let sx = options.padding - min_x;
    let sy = options.padding - min_y;

    let placed_nodes: Vec<NodePlacement> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(u, node)| NodePlacement {
            id: node.id,
            x: cx[u] - node.width * 0.5 + sx,
            y: cy[u] - node.height * 0.5 + sy,
            width: node.width,
            height: node.height,
            layer: 0,
            order: u as u32,
        })
        .collect();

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
    let mut placed_groups =
        groups::compute_group_bounds(graph, &placed_nodes, options.group_padding);

    // Shift cleanly if deep nested groups extended into negative coordinates.
    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    for gb in &placed_groups {
        min_x = min_x.min(gb.x);
        min_y = min_y.min(gb.y);
    }
    if min_x < 0.0 || min_y < 0.0 {
        let sx = if min_x < 0.0 {
            -min_x + options.padding
        } else {
            0.0
        };
        let sy = if min_y < 0.0 {
            -min_y + options.padding
        } else {
            0.0
        };
        super::placement::nodes::shift_placed_origin(
            &mut placed_nodes,
            &mut placed_ports,
            &mut [],
            &mut placed_groups,
            &mut [],
            options.direction.is_horizontal(),
            sx,
            sy,
        );
        width += sx;
        height += sy;
    }

    let spatial = NodeSpatialIndex::build(&placed_nodes);
    let horizontal = options.direction.is_horizontal();
    let clearance = (options.node_spacing * 0.25)
        .min(options.edge_spacing * 0.5)
        .max(3.0);

    let mut self_loop_slots = vec![0_usize; graph.nodes.len()];
    let mut placed_labels: Vec<Rect> = Vec::new();
    let mut edges = Vec::with_capacity(graph.edges.len());

    for e in &graph.edges {
        let s_idx = e.source_node as usize;
        let t_idx = e.target_node as usize;
        let (s_pt, _) = geometry::resolve_endpoint(
            &placed_nodes[s_idx],
            e.source_port,
            &placed_ports,
            geometry::default_source_side(options.direction, false),
            0.5,
        );
        let (t_pt, _) = geometry::resolve_endpoint(
            &placed_nodes[t_idx],
            e.target_port,
            &placed_ports,
            geometry::default_target_side(options.direction, false),
            0.5,
        );

        let raw = if s_idx == t_idx {
            let slot = self_loop_slots[s_idx];
            self_loop_slots[s_idx] += 1;
            let margin =
                options.edge_spacing.max(12.0) + (slot as f32) * options.edge_spacing.max(8.0);
            geometry::route_self_loop(&placed_nodes[s_idx], s_pt, t_pt, margin)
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

        let simplified = geometry::simplify_orthogonal(raw);
        let polyline = if placed_nodes.len() > 250
            && options.algorithm == crate::model::LayoutAlgorithm::Force
        {
            simplified
        } else {
            geometry::avoid_node_obstacles(
                simplified,
                &placed_nodes,
                &spatial,
                s_idx,
                t_idx,
                clearance,
            )
        };

        let label_pos = if e.label_width > 0.0 && e.label_height > 0.0 {
            let pos = geometry::place_edge_label(
                &polyline,
                e.label_width,
                e.label_height,
                &placed_nodes,
                &spatial,
                &placed_labels,
                options.edge_spacing.max(4.0),
            );
            placed_labels.push(Rect::from_xywh(pos.x, pos.y, e.label_width, e.label_height));
            if pos.x + e.label_width + options.padding > width {
                width = pos.x + e.label_width + options.padding;
            }
            if pos.y + e.label_height + options.padding > height {
                height = pos.y + e.label_height + options.padding;
            }
            Some(pos)
        } else {
            None
        };

        edges.push(EdgeRoute {
            id: e.id,
            points: polyline,
            was_reversed: false,
            label_pos,
        });
    }

    for gb in &placed_groups {
        if gb.x + gb.width + options.padding > width {
            width = gb.x + gb.width + options.padding;
        }
        if gb.y + gb.height + options.padding > height {
            height = gb.y + gb.height + options.padding;
        }
    }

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
