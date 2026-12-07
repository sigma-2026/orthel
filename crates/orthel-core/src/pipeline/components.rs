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
use crate::index::sort::sort_by;
use crate::model::{
    Edge, EdgeRoute, Graph, GroupBounds, LayoutMetrics, LayoutOptions, LayoutResult, Node,
    NodePlacement, Point, Port, PortPlacement, PreviousLayout,
};

fn dsu_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn dsu_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = dsu_find(parent, a);
    let rb = dsu_find(parent, b);
    if ra != rb {
        if ra < rb {
            parent[rb] = ra;
        } else {
            parent[ra] = rb;
        }
    }
}

/// Partition `graph` into deterministic connected components (linking edges and shared `group_id`s).
pub(crate) fn partition_components(graph: &Graph) -> Vec<Vec<usize>> {
    let n = graph.nodes.len();
    if n == 0 {
        return Vec::new();
    }

    let mut parent: Vec<usize> = (0..n).collect();
    for e in &graph.edges {
        dsu_union(&mut parent, e.source_node as usize, e.target_node as usize);
    }

    // Link nodes sharing the same root compound group so containers never split across components.
    let mut group_ids: Vec<u32> = Vec::new();
    let mut group_first: Vec<usize> = Vec::new();
    for (idx, node) in graph.nodes.iter().enumerate() {
        if let Some(gid) = node.group_id {
            let root = root_group(&graph.groups, gid);
            if let Some(pos) = group_ids.iter().position(|&r| r == root) {
                dsu_union(&mut parent, group_first[pos], idx);
            } else {
                group_ids.push(root);
                group_first.push(idx);
            }
        }
    }

    let mut root_to_comp = vec![usize::MAX; n];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for u in 0..n {
        let r = dsu_find(&mut parent, u);
        let c_idx = if root_to_comp[r] == usize::MAX {
            let id = components.len();
            root_to_comp[r] = id;
            components.push(Vec::new());
            id
        } else {
            root_to_comp[r]
        };
        components[c_idx].push(u);
    }

    // Order components deterministically by minimum Node::id for cross-run stability.
    if components.len() > 1 {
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
    }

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
    node_to_local: &[usize],
) -> ComponentSubgraph {
    let nodes: Vec<Node> = comp_nodes.iter().map(|&u| graph.nodes[u].clone()).collect();

    let mut ports: Vec<Port> = Vec::new();
    let mut global_ports: Vec<usize> = Vec::new();
    let mut port_to_local = vec![u32::MAX; graph.ports.len()];

    for (pidx, port) in graph.ports.iter().enumerate() {
        let local_node = node_to_local[port.node_index as usize];
        if local_node != usize::MAX {
            let local_port = ports.len() as u32;
            port_to_local[pidx] = local_port;
            global_ports.push(pidx);
            let mut cloned = port.clone();
            cloned.node_index = local_node as u32;
            ports.push(cloned);
        }
    }

    let mut edges: Vec<Edge> = Vec::new();
    let mut global_edges: Vec<usize> = Vec::new();
    for (eidx, edge) in graph.edges.iter().enumerate() {
        let su = node_to_local[edge.source_node as usize];
        let sv = node_to_local[edge.target_node as usize];
        if su != usize::MAX && sv != usize::MAX {
            global_edges.push(eidx);
            edges.push(Edge {
                id: edge.id,
                source_node: su as u32,
                source_port: edge
                    .source_port
                    .map(|p| port_to_local[p as usize])
                    .filter(|&p| p != u32::MAX),
                target_node: sv as u32,
                target_port: edge
                    .target_port
                    .map(|p| port_to_local[p as usize])
                    .filter(|&p| p != u32::MAX),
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
    let mut node_to_local = vec![usize::MAX; n];

    for (comp_idx, comp) in components.iter().enumerate() {
        for (local_i, &global_u) in comp.iter().enumerate() {
            node_to_local[global_u] = local_i;
        }
        let sub = extract_subgraph(graph, comp, &node_to_local);
        for &global_u in comp {
            node_to_local[global_u] = usize::MAX;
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

        for (&np, &global_u) in sub_res.nodes.iter().zip(&sub.global_nodes) {
            let mut np = np;
            np.x += dx;
            np.y += dy;
            placed_nodes[global_u] = np;
        }

        for (&pp, &global_p) in sub_res.ports.iter().zip(&sub.global_ports) {
            let mut pp = pp;
            pp.node_index = graph.ports[global_p].node_index;
            pp.x += dx;
            pp.y += dy;
            placed_ports[global_p] = pp;
        }

        for (mut er, &global_e) in sub_res.edges.into_iter().zip(&sub.global_edges) {
            for pt in &mut er.points {
                *pt = Point::new(pt.x + dx, pt.y + dy);
            }
            if let Some(lp) = er.label_pos {
                er.label_pos = Some(Point::new(lp.x + dx, lp.y + dy));
            }
            placed_edges[global_e] = er;
        }

        for &gb in &sub_res.groups {
            let mut gb = gb;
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

    for i in 1..groups.len() {
        let mut j = i;
        while j > 0 && groups[j].group_id < groups[j - 1].group_id {
            groups.swap(j, j - 1);
            j -= 1;
        }
    }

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
