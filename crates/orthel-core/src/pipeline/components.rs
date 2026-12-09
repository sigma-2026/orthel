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
use crate::index::sort::sort_usize_by;
use crate::model::{
    Edge, EdgeRoute, Graph, GroupBounds, LayoutMetrics, LayoutOptions, LayoutResult, Node,
    NodePlacement, Port, PortPlacement, PreviousLayout,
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

    let mut parent: Vec<usize> = crate::index::sort::iota(n);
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
        let mut min_ids: Vec<u32> = Vec::with_capacity(components.len());
        for c in &components {
            let mut m = u32::MAX;
            for &u in c {
                m = m.min(graph.nodes[u].id);
            }
            min_ids.push(m);
        }
        let mut order: Vec<usize> = crate::index::sort::iota(components.len());
        sort_usize_by(&mut order, &mut |a, b| min_ids[a].cmp(&min_ids[b]));
        let mut sorted: Vec<Vec<usize>> = Vec::with_capacity(components.len());
        for idx in order {
            sorted.push(core::mem::take(&mut components[idx]));
        }
        components = sorted;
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
    let mut nodes: Vec<Node> = Vec::with_capacity(comp_nodes.len());
    for &u in comp_nodes {
        nodes.push(graph.nodes[u].clone());
    }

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
                label_placement: edge.label_placement,
            });
        }
    }

    // Forward only PreviousLayout entries matching nodes in this component (avoids O(K*N) cloning).
    let previous_layout = graph.previous_layout.as_ref().and_then(|prev| {
        let mut comp_ids: Vec<usize> = Vec::with_capacity(nodes.len());
        for n in &nodes {
            comp_ids.push(n.id as usize);
        }
        sort_usize_by(&mut comp_ids, &mut |a, b| a.cmp(&b));
        let mut filtered = Vec::new();
        for &p in &prev.nodes {
            let key = p.node_id as usize;
            let mut lo = 0_usize;
            let mut hi = comp_ids.len();
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if comp_ids[mid] < key {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            if lo < comp_ids.len() && comp_ids[lo] == key {
                filtered.push(p);
            }
        }
        (!filtered.is_empty()).then_some(PreviousLayout { nodes: filtered })
    });

    let has_grouped_node = nodes.iter().any(|n| n.group_id.is_some());
    let groups = if has_grouped_node {
        graph.groups.clone()
    } else {
        Vec::new()
    };

    ComponentSubgraph {
        graph: Graph {
            nodes,
            ports,
            edges,
            groups,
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
    let mut placed_edges = Vec::with_capacity(e_count);
    for _ in 0..e_count {
        placed_edges.push(EdgeRoute {
            id: 0,
            points: Vec::new(),
            was_reversed: false,
            label_pos: None,
        });
    }
    let mut groups: Vec<GroupBounds> = Vec::new();

    let mut max_layer_count = 0_u32;
    let mut total_reversed = 0_u32;
    let mut total_crossings = 0_u32;

    let use_2d = options.aspect_ratio > 0.0;
    let mut est_area = 0.0_f32;
    if use_2d {
        for node in &graph.nodes {
            est_area += (node.width + options.node_spacing) * (node.height + options.node_spacing);
        }
    }
    let shelf_limit_p = if use_2d {
        let ratio = if horizontal {
            options.aspect_ratio
        } else {
            1.0 / options.aspect_ratio.max(0.1)
        };
        crate::geom::math::sqrt_f32(est_area * ratio).max(1.0)
    } else {
        0.0
    };

    let mut cursor_p = options.padding;
    let mut cursor_s = options.padding;
    let mut row_max_s = 0.0_f32;
    let mut max_p = 0.0_f32;
    let mut node_to_local = vec![usize::MAX; n];
    let mut shelf_layer_offset = 0_u32;
    let mut layer_order_counts: Vec<u32> = Vec::new();

    for (comp_idx, comp) in components.iter().enumerate() {
        for (local_i, &global_u) in comp.iter().enumerate() {
            node_to_local[global_u] = local_i;
        }
        let sub = extract_subgraph(graph, comp, &node_to_local);
        for &global_u in comp {
            node_to_local[global_u] = usize::MAX;
        }

        let mut sub_res = run_single(&sub.graph, &comp_opts);
        let (sub_p, sub_s) = frame.dims(sub_res.width, sub_res.height);
        if use_2d
            && cursor_p > options.padding
            && (cursor_p - options.padding) + sub_p > shelf_limit_p
        {
            cursor_p = options.padding;
            cursor_s += row_max_s + options.node_spacing;
            row_max_s = 0.0;
            shelf_layer_offset = 0;
        }

        let (dx, dy) = if horizontal {
            (cursor_p, cursor_s)
        } else {
            (cursor_s, cursor_p)
        };
        let right_p = (cursor_p - options.padding) + sub_p;
        if right_p > max_p {
            max_p = right_p;
        }

        super::placement::nodes::shift_placed_origin(
            &mut sub_res.nodes,
            &mut sub_res.ports,
            &mut sub_res.groups,
            dx,
            dy,
        );
        let comp_layer_base = if use_2d { shelf_layer_offset } else { 0 };
        let mut comp_max_layer = 0_u32;
        for (i, &gu) in sub.global_nodes.iter().enumerate() {
            let mut np = sub_res.nodes[i];
            let global_layer = np.layer + comp_layer_base;
            let gl_idx = global_layer as usize;
            if gl_idx >= layer_order_counts.len() {
                layer_order_counts.resize(gl_idx + 1, 0);
            }
            np.layer = global_layer;
            np.order = layer_order_counts[gl_idx];
            layer_order_counts[gl_idx] += 1;
            comp_max_layer = comp_max_layer.max(global_layer + 1);
            placed_nodes[gu] = np;
        }
        if comp_max_layer > max_layer_count {
            max_layer_count = comp_max_layer;
        }
        for (i, &gp) in sub.global_ports.iter().enumerate() {
            let mut pp = sub_res.ports[i];
            pp.node_index = graph.ports[gp].node_index;
            placed_ports[gp] = pp;
        }
        for (i, &ge) in sub.global_edges.iter().enumerate() {
            let er = &mut sub_res.edges[i];
            for pt in &mut er.points {
                pt.x += dx;
                pt.y += dy;
            }
            if let Some(lp) = &mut er.label_pos {
                lp.x += dx;
                lp.y += dy;
            }
            placed_edges[ge].id = er.id;
            placed_edges[ge].was_reversed = er.was_reversed;
            placed_edges[ge].label_pos = er.label_pos;
            placed_edges[ge].points = core::mem::take(&mut er.points);
        }
        groups.extend_from_slice(&sub_res.groups);

        total_reversed += sub_res.metrics.reversed_edges;
        total_crossings += sub_res.metrics.crossings;

        if use_2d {
            cursor_p += sub_p + options.node_spacing;
            shelf_layer_offset = comp_max_layer;
            if sub_s > row_max_s {
                row_max_s = sub_s;
            }
        } else {
            cursor_s += sub_s;
            if comp_idx + 1 < components.len() {
                cursor_s += options.node_spacing;
            }
        }
    }
    if use_2d {
        cursor_s += row_max_s;
    }

    super::placement::groups::sort_group_bounds(&mut groups);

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
