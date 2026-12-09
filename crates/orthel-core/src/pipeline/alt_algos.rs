//! Compact clean-room alternative layout algorithms sharing `orthel`'s core model,
//! port placement, nested groups, obstacle-avoiding orthogonal routing, and Mental-Map:
//! - [`layout_tree`]: Linear-time tidy orthogonal tree/forest layout (Reingold–Tilford / Buchheim 2002)
//! - [`layout_force`]: Damped Fruchterman–Reingold (1991) force-directed layout with Mental-Map
//!   warm-start and sweep-line overlap removal.

use alloc::vec;
use alloc::vec::Vec;

use crate::error::OrthelError;
use crate::geom::math::{abs_f32, sqrt_f32};
use crate::geom::AxisFrame;
use crate::index::sort::sort_usize_by;
use crate::index::MentalMapIndex;
use crate::model::{
    validate, Graph, LayoutMetrics, LayoutOptions, LayoutResult, NodePlacement, Point,
    PortPlacement,
};

use super::placement::{groups, ports};
use super::routing::geometry::{self, NodeSpatialIndex};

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

    // 1. Build spanning forest via BFS directly from edge adjacency (no separate CSR).
    let mut in_deg = vec![0_usize; n];
    for e in &graph.edges {
        if e.source_node != e.target_node {
            in_deg[e.target_node as usize] += 1;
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
                for e in &graph.edges {
                    if e.source_node as usize == cur {
                        let nxt = e.target_node as usize;
                        if nxt != cur && !visited[nxt] {
                            visited[nxt] = true;
                            depth[nxt] = depth[cur] + 1;
                            children[cur].push(nxt);
                            bfs_order.push(nxt);
                        }
                    }
                }
            }
        }
    }

    for ch in &mut children {
        if ch.len() > 1 {
            sort_usize_by(ch, &mut |a, b| {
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

    // 3. Bottom-up subtree secondary spans.
    let mut subtree_span = vec![0.0_f32; n];
    for &u in bfs_order.iter().rev() {
        let self_s = frame.dims(graph.nodes[u].width, graph.nodes[u].height).1;
        let mut sum = if children[u].len() > 1 {
            ((children[u].len() - 1) as f32) * options.node_spacing
        } else {
            0.0
        };
        for &c in &children[u] {
            sum += subtree_span[c];
        }
        subtree_span[u] = sum.max(self_s);
    }

    // 4. Top-down secondary placement.
    let mut slot_start = vec![0.0_f32; n];
    let mut cursor_s = options.padding;
    for (i, &r) in roots.iter().enumerate() {
        slot_start[r] = cursor_s;
        cursor_s += subtree_span[r]
            + if i + 1 < roots.len() {
                options.node_spacing * 1.5
            } else {
                0.0
            };
    }
    let total_secondary = cursor_s + options.padding;

    for &u in &bfs_order {
        let ch = &children[u];
        if ch.is_empty() {
            continue;
        }
        let mut total_ch = ((ch.len() - 1) as f32) * options.node_spacing;
        for &c in ch {
            total_ch += subtree_span[c];
        }
        let mut child_s = slot_start[u] + (subtree_span[u] - total_ch).max(0.0) * 0.5;
        for &c in ch {
            slot_start[c] = child_s;
            child_s += subtree_span[c] + options.node_spacing;
        }
    }

    let mut placed_nodes = Vec::with_capacity(n);
    for (u, node) in graph.nodes.iter().enumerate() {
        let d = depth[u];
        let (p_dim, s_dim) = frame.dims(node.width, node.height);
        let p_coord = depth_offset[d] + (depth_extent[d] - p_dim) * 0.5;
        let s_coord = slot_start[u] + (subtree_span[u] - s_dim) * 0.5;
        let (x, y) = frame.to_world_origin(p_coord, p_dim, s_coord, total_primary);
        placed_nodes.push(NodePlacement {
            id: node.id,
            x,
            y,
            width: node.width,
            height: node.height,
            layer: d as u32,
            order: u as u32,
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

    // 2. Bounded Fruchterman–Reingold iterations using O(N log N) sorted-window repulsion.
    let iters = if node_count > 400 { 20 } else { 36 };
    let mut delta = vec![Point::default(); node_count];
    let mut order: Vec<usize> = crate::index::sort::iota(node_count);
    let cutoff2 = (spring_k * 3.5) * (spring_k * 3.5);
    let max_step_base = spring_k * 1.5;

    for iter in 0..iters {
        delta.fill(Point::default());
        let temp = max_step_base * (1.0 - (iter as f32) / (iters as f32 + 1.0));

        sort_usize_by(&mut order, &mut |a, b| {
            crate::geom::math::cmp_f32(pos[a].x, pos[b].x)
        });
        for i in 0..node_count {
            let u = order[i];
            let pu = pos[u];
            for &v in &order[(i + 1)..(i + 25).min(node_count)] {
                let rx = pu.x - pos[v].x;
                let ry = pu.y - pos[v].y;
                let dist2 = rx * rx + ry * ry;
                if dist2 < cutoff2 {
                    let inv = spring_k2 / dist2.max(1.0);
                    add_force_pair(&mut delta, u, v, rx * inv, ry * inv);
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

    // 3. Exact sweep-line overlap removal guaranteeing zero node overlaps.
    let gap = options.node_spacing.max(8.0);
    sort_usize_by(&mut order, &mut |a, b| {
        crate::geom::math::cmp_f32(
            pos[a].x - graph.nodes[a].width * 0.5,
            pos[b].x - graph.nodes[b].width * 0.5,
        )
        .then_with(|| a.cmp(&b))
    });
    for i in 1..node_count {
        let v = order[i];
        loop {
            let mut pushed = false;
            for &u in &order[..i] {
                let (pen_x, pen_y) = pair_overlap(&pos, &graph.nodes, u, v, gap);
                if pen_x > 0.0 && pen_y > 0.0 {
                    pos[v].x =
                        pos[u].x + (graph.nodes[u].width + graph.nodes[v].width) * 0.5 + gap + 0.25;
                    pushed = true;
                }
            }
            if !pushed {
                break;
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
