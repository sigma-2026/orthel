//! Connected component decomposition and deterministic packing.
//!
//! Ensures disconnected subgraphs (e.g., independent workflows or isolated nodes)
//! are laid out with crisp internal proportions and packed cleanly without
//! stretching unrelated nodes across layers. Nodes sharing a `group_id` are kept
//! in the same component so lightweight group boxes never tear apart.

use alloc::vec;
use alloc::vec::Vec;

use super::placement::groups::root_group;
use crate::geom::AxisFrame;
use crate::index::sort::{sort_by, sort_ord};
use crate::index::{Csr, SortedMap};
use crate::model::{
    Edge, EdgeRoute, Graph, GroupBounds, LayoutMetrics, LayoutOptions, LayoutResult, Node,
    NodePlacement, Point, Port, PortPlacement, PreviousLayout,
};

/// Partition `graph` into deterministic connected components (linking edges and shared `group_id`s).
pub(crate) fn partition_components(graph: &Graph) -> Vec<Vec<usize>> {
    let n = graph.nodes.len();
    if n == 0 {
        return Vec::new();
    }

    // Count undirected degrees (edges + root-group chain) to allocate a flat 2-Vec CSR.
    let mut deg = vec![0_usize; n];
    for e in &graph.edges {
        let u = e.source_node as usize;
        let v = e.target_node as usize;
        if u != v {
            deg[u] += 1;
            deg[v] += 1;
        }
    }

    let mut group_rep: SortedMap<u32, usize> = SortedMap::new();
    let mut group_links: Vec<(usize, usize)> = Vec::new();
    for (idx, node) in graph.nodes.iter().enumerate() {
        if let Some(gid) = node.group_id {
            let root = root_group(&graph.groups, gid);
            let first = *group_rep.entry_or_insert_with(root, || idx);
            if first != idx {
                deg[first] += 1;
                deg[idx] += 1;
                group_links.push((first, idx));
            }
        }
    }

    let (mut adj, mut cur) = Csr::allocate(&deg, 0_usize);
    for e in &graph.edges {
        let u = e.source_node as usize;
        let v = e.target_node as usize;
        if u != v {
            adj.push_at(&mut cur, u, v);
            adj.push_at(&mut cur, v, u);
        }
    }
    for (a, b) in group_links {
        adj.push_at(&mut cur, a, b);
        adj.push_at(&mut cur, b, a);
    }

    let mut visited = vec![false; n];
    let mut components: Vec<Vec<usize>> = Vec::new();
    let mut queue: Vec<usize> = Vec::with_capacity(n);

    for start in 0..n {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push(start);
        let mut head = 0_usize;
        let mut comp = Vec::new();

        while head < queue.len() {
            let u = queue[head];
            head += 1;
            comp.push(u);
            for &v in adj.row(u) {
                if !visited[v] {
                    visited[v] = true;
                    queue.push(v);
                }
            }
        }

        sort_ord(&mut comp);
        components.push(comp);
    }

    // Order components deterministically by minimum Node::id for cross-run stability.
    sort_by(&mut components, |a, b| {
        let ka = a
            .iter()
            .map(|&u| graph.nodes[u].id)
            .min()
            .unwrap_or(u32::MAX);
        let kb = b
            .iter()
            .map(|&u| graph.nodes[u].id)
            .min()
            .unwrap_or(u32::MAX);
        ka.cmp(&kb)
    });

    components
}

/// Extract a local subgraph for one component plus reverse index maps back to `graph`.
struct ComponentSubgraph {
    graph: Graph,
    global_nodes: Vec<usize>,
    global_ports: Vec<usize>,
    global_edges: Vec<usize>,
}

fn extract_subgraph(
    graph: &Graph,
    comp_nodes: &[usize],
    node_to_local: &[Option<usize>],
) -> ComponentSubgraph {
    let nodes: Vec<Node> = comp_nodes.iter().map(|&u| graph.nodes[u].clone()).collect();

    let mut ports: Vec<Port> = Vec::new();
    let mut global_ports: Vec<usize> = Vec::new();
    let mut port_to_local: Vec<Option<u32>> = vec![None; graph.ports.len()];

    for (pidx, port) in graph.ports.iter().enumerate() {
        if let Some(local_node) = node_to_local[port.node_index as usize] {
            let local_port = ports.len() as u32;
            port_to_local[pidx] = Some(local_port);
            global_ports.push(pidx);
            let mut cloned = port.clone();
            cloned.node_index = local_node as u32;
            ports.push(cloned);
        }
    }

    let mut edges: Vec<Edge> = Vec::new();
    let mut global_edges: Vec<usize> = Vec::new();
    for (eidx, edge) in graph.edges.iter().enumerate() {
        if let (Some(su), Some(sv)) = (
            node_to_local[edge.source_node as usize],
            node_to_local[edge.target_node as usize],
        ) {
            global_edges.push(eidx);
            edges.push(Edge {
                id: edge.id,
                source_node: su as u32,
                source_port: edge.source_port.and_then(|p| port_to_local[p as usize]),
                target_node: sv as u32,
                target_port: edge.target_port.and_then(|p| port_to_local[p as usize]),
                label_width: edge.label_width,
                label_height: edge.label_height,
            });
        }
    }

    // Forward relevant PreviousLayout entries if present.
    let previous_layout = graph.previous_layout.as_ref().map(|prev| PreviousLayout {
        nodes: prev.nodes.clone(),
    });

    ComponentSubgraph {
        graph: Graph {
            nodes,
            ports,
            edges,
            groups: graph.groups.clone(),
            previous_layout,
        },
        global_nodes: comp_nodes.to_vec(),
        global_ports,
        global_edges,
    }
}

/// Run `run_single` independently on each connected component and pack the results
/// cleanly along the secondary axis with `options.node_spacing` separation.
pub(crate) fn run_decomposed<F>(
    graph: &Graph,
    options: &LayoutOptions,
    components: &[Vec<usize>],
    run_single: F,
) -> LayoutResult
where
    F: Fn(&Graph, &LayoutOptions) -> LayoutResult,
{
    let n = graph.nodes.len();
    let p_count = graph.ports.len();
    let e_count = graph.edges.len();
    let frame = AxisFrame::new(options.direction);
    let horizontal = options.direction.is_horizontal();

    let mut comp_opts = options.clone();
    comp_opts.padding = 0.0;

    let mut placed_nodes = vec![
        NodePlacement {
            id: 0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            layer: 0,
            order: 0,
        };
        n
    ];
    let mut placed_ports = vec![
        PortPlacement {
            id: 0,
            node_index: 0,
            side: crate::model::PortSide::Auto,
            x: 0.0,
            y: 0.0,
        };
        p_count
    ];
    let mut placed_edges = vec![
        EdgeRoute {
            id: 0,
            points: Vec::new(),
            was_reversed: false,
            label_pos: None,
        };
        e_count
    ];
    let mut groups: Vec<GroupBounds> = Vec::new();

    let mut max_layer_count = 0_u32;
    let mut total_reversed = 0_u32;
    let mut total_crossings = 0_u32;

    let mut cursor_s = options.padding;
    let mut max_p = 0.0_f32;
    let mut node_to_local = vec![None; n];

    for (comp_idx, comp) in components.iter().enumerate() {
        for (local_i, &global_u) in comp.iter().enumerate() {
            node_to_local[global_u] = Some(local_i);
        }
        let sub = extract_subgraph(graph, comp, &node_to_local);
        for &global_u in comp {
            node_to_local[global_u] = None;
        }

        let sub_res = run_single(&sub.graph, &comp_opts);
        let (sub_p, sub_s) = frame.dims(sub_res.width, sub_res.height);
        if sub_p > max_p {
            max_p = sub_p;
        }

        let (dx, dy) = if horizontal {
            (options.padding, cursor_s)
        } else {
            (cursor_s, options.padding)
        };

        for (local_i, &global_u) in sub.global_nodes.iter().enumerate() {
            let mut np = sub_res.nodes[local_i];
            np.x += dx;
            np.y += dy;
            placed_nodes[global_u] = np;
        }

        for (local_p, &global_p) in sub.global_ports.iter().enumerate() {
            let mut pp = sub_res.ports[local_p];
            pp.node_index = graph.ports[global_p].node_index;
            pp.x += dx;
            pp.y += dy;
            placed_ports[global_p] = pp;
        }

        for (local_e, &global_e) in sub.global_edges.iter().enumerate() {
            let mut er = sub_res.edges[local_e].clone();
            for pt in &mut er.points {
                *pt = Point::new(pt.x + dx, pt.y + dy);
            }
            if let Some(lp) = er.label_pos {
                er.label_pos = Some(Point::new(lp.x + dx, lp.y + dy));
            }
            placed_edges[global_e] = er;
        }

        for mut gb in sub_res.groups {
            gb.x += dx;
            gb.y += dy;
            groups.push(gb);
        }

        if sub_res.metrics.layer_count > max_layer_count {
            max_layer_count = sub_res.metrics.layer_count;
        }
        total_reversed += sub_res.metrics.reversed_edges;
        total_crossings += sub_res.metrics.crossings;

        cursor_s += sub_s;
        if comp_idx + 1 < components.len() {
            cursor_s += options.node_spacing;
        }
    }

    sort_by(&mut groups, |a, b| a.group_id.cmp(&b.group_id));

    let total_primary = max_p + options.padding * 2.0;
    let total_secondary = cursor_s + options.padding;
    let (width, height) = frame.to_world_bounds(total_primary, total_secondary);

    let mental_map = crate::index::MentalMapIndex::from_graph(graph);
    let mean_displacement = mental_map.mean_displacement(graph, &placed_nodes);

    LayoutResult {
        width,
        height,
        nodes: placed_nodes,
        ports: placed_ports,
        edges: placed_edges,
        groups,
        metrics: LayoutMetrics {
            layer_count: max_layer_count,
            reversed_edges: total_reversed,
            crossings: total_crossings,
            mean_displacement,
        },
    }
}
