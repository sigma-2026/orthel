//! End-to-end integration tests for `orthel-core` invariants and extensibility.

use orthel_core::pipeline::{EdgeRouter, LayoutPipeline, PipelineContext, PlacedGraph};
use orthel_core::{
    layout, Direction, Edge, EdgeRoute, Graph, Group, LayoutOptions, Node, Point, Port,
    PortConstraint, PortSide, PreviousLayout, PreviousNodePos,
};

fn assert_strictly_orthogonal(points: &[Point]) {
    assert!(points.len() >= 2, "edge must have at least 2 points");
    for w in points.windows(2) {
        let dx = (w[0].x - w[1].x).abs();
        let dy = (w[0].y - w[1].y).abs();
        assert!(
            dx < 1e-2 || dy < 1e-2,
            "non-orthogonal segment detected: {:?} -> {:?}",
            w[0],
            w[1]
        );
    }
}

fn assert_no_node_overlap(nodes: &[orthel_core::NodePlacement]) {
    for i in 0..nodes.len() {
        for j in (i + 1)..nodes.len() {
            let a = &nodes[i];
            let b = &nodes[j];
            let sep_x = a.x + a.width <= b.x + 1e-2 || b.x + b.width <= a.x + 1e-2;
            let sep_y = a.y + a.height <= b.y + 1e-2 || b.y + b.height <= a.y + 1e-2;
            assert!(
                sep_x || sep_y,
                "nodes {} and {} overlap: {:?} vs {:?}",
                a.id,
                b.id,
                a,
                b
            );
        }
    }
}

#[test]
fn simple_dag_left_to_right_is_orthogonal_and_non_overlapping() {
    let graph = Graph {
        nodes: vec![
            Node::new(0, 120.0, 48.0),
            Node::new(1, 140.0, 56.0),
            Node::new(2, 140.0, 56.0),
            Node::new(3, 120.0, 48.0),
        ],
        ports: vec![
            Port::new(0, 0, PortSide::East, 0),
            Port::new(1, 1, PortSide::West, 0),
            Port::new(2, 2, PortSide::West, 0),
            Port::new(3, 1, PortSide::East, 0),
            Port::new(4, 2, PortSide::East, 0),
            Port::new(5, 3, PortSide::West, 0),
        ],
        edges: vec![
            Edge::with_ports(0, 0, 0, 1, 1),
            Edge::with_ports(1, 0, 0, 2, 2),
            Edge::with_ports(2, 1, 3, 3, 5),
            Edge::with_ports(3, 2, 4, 3, 5),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("layout should succeed");
    assert_eq!(res.nodes.len(), 4);
    assert_eq!(res.edges.len(), 4);
    assert_eq!(res.metrics.layer_count, 3);
    assert!(res.nodes[0].x < res.nodes[1].x);
    assert!(res.nodes[1].x < res.nodes[3].x);

    assert_no_node_overlap(&res.nodes);
    for edge in &res.edges {
        assert_strictly_orthogonal(&edge.points);
    }
}

#[test]
fn all_four_directions_preserve_flow_and_orthogonality() {
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 40.0),
            Node::new(1, 100.0, 40.0),
            Node::new(2, 100.0, 40.0),
        ],
        ports: vec![],
        edges: vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2)],
        previous_layout: None,
        groups: vec![],
    };

    for dir in [
        Direction::Right,
        Direction::Left,
        Direction::Down,
        Direction::Up,
    ] {
        let opts = LayoutOptions {
            direction: dir,
            ..LayoutOptions::default()
        };
        let res = layout(&graph, &opts).expect("directional layout should succeed");
        assert_no_node_overlap(&res.nodes);
        for edge in &res.edges {
            assert_strictly_orthogonal(&edge.points);
        }
        match dir {
            Direction::Right => {
                assert!(res.nodes[0].x < res.nodes[1].x && res.nodes[1].x < res.nodes[2].x);
            }
            Direction::Left => {
                assert!(res.nodes[0].x > res.nodes[1].x && res.nodes[1].x > res.nodes[2].x);
            }
            Direction::Down => {
                assert!(res.nodes[0].y < res.nodes[1].y && res.nodes[1].y < res.nodes[2].y);
            }
            Direction::Up => {
                assert!(res.nodes[0].y > res.nodes[1].y && res.nodes[1].y > res.nodes[2].y);
            }
        }
    }
}

#[test]
fn cyclic_graph_and_self_loop_route_cleanly() {
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 40.0),
            Node::new(1, 100.0, 40.0),
            Node::new(2, 100.0, 40.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 1, 2),
            Edge::new(2, 2, 0),
            Edge::new(3, 1, 1),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("cyclic layout should succeed");
    assert_eq!(res.metrics.reversed_edges, 1);
    assert_no_node_overlap(&res.nodes);
    for edge in &res.edges {
        assert_strictly_orthogonal(&edge.points);
    }
}

#[test]
fn mental_map_preserves_layer_order_when_adding_node() {
    let base_graph = Graph {
        nodes: vec![
            Node::new(10, 120.0, 40.0),
            Node::new(20, 120.0, 40.0),
            Node::new(30, 120.0, 40.0),
            Node::new(40, 120.0, 40.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 2, 3),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let opts = LayoutOptions {
        direction: Direction::Down,
        stability_weight: 0.85,
        ..LayoutOptions::default()
    };

    let first = layout(&base_graph, &opts).expect("first layout");
    let prev = PreviousLayout {
        nodes: first
            .nodes
            .iter()
            .map(|n| PreviousNodePos {
                node_id: n.id,
                x: n.x,
                y: n.y,
                layer: n.layer,
                order: n.order,
            })
            .collect(),
    };

    let mut next_graph = base_graph;
    next_graph.nodes.push(Node::new(50, 120.0, 40.0));
    next_graph.edges.push(Edge::new(4, 1, 4));
    next_graph.previous_layout = Some(prev);

    let second = layout(&next_graph, &opts).expect("incremental layout");
    assert_eq!(second.nodes[1].order, first.nodes[1].order);
    assert_eq!(second.nodes[2].order, first.nodes[2].order);
    assert_no_node_overlap(&second.nodes);
}

#[test]
fn lightweight_group_and_fixed_position_ports() {
    let mut n0 = Node::new(0, 100.0, 50.0);
    n0.group_id = Some(7);
    n0.port_constraint = PortConstraint::FixedPosition;
    let mut n1 = Node::new(1, 100.0, 50.0);
    n1.group_id = Some(7);

    let mut p0 = Port::new(0, 0, PortSide::East, 0);
    p0.offset_x = 100.0;
    p0.offset_y = 12.5;

    let graph = Graph {
        nodes: vec![n0, n1],
        ports: vec![p0],
        edges: vec![Edge {
            id: 0,
            source_node: 0,
            source_port: Some(0),
            target_node: 1,
            target_port: None,
            label_width: 0.0,
            label_height: 0.0,
            label_placement: orthel_core::LabelPlacement::Center,
        }],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("grouped layout");
    assert_eq!(res.groups.len(), 1);
    let g = &res.groups[0];
    assert_eq!(g.group_id, 7);
    assert!(g.x < res.nodes[0].x);
    assert!(g.x + g.width > res.nodes[1].x + res.nodes[1].width);
    assert!((res.ports[0].x - (res.nodes[0].x + 100.0)).abs() < 1e-3);
    assert!((res.ports[0].y - (res.nodes[0].y + 12.5)).abs() < 1e-3);
}

#[test]
fn pipeline_allows_swapping_individual_stage_without_modifying_core() {
    struct StraightLineTestRouter;

    impl EdgeRouter for StraightLineTestRouter {
        fn route_edges(&self, ctx: &PipelineContext<'_>, placed: &PlacedGraph) -> Vec<EdgeRoute> {
            ctx.graph
                .edges
                .iter()
                .map(|e| {
                    let s = &placed.nodes[e.source_node as usize];
                    let t = &placed.nodes[e.target_node as usize];
                    EdgeRoute {
                        id: e.id,
                        points: vec![Point::new(s.x, s.y), Point::new(t.x, t.y)],
                        was_reversed: false,
                        label_pos: None,
                    }
                })
                .collect()
        }
    }

    let graph = Graph {
        nodes: vec![Node::new(0, 80.0, 40.0), Node::new(1, 80.0, 40.0)],
        ports: vec![],
        edges: vec![Edge::new(42, 0, 1)],
        previous_layout: None,
        groups: vec![],
    };

    let custom = LayoutPipeline::standard().with_edge_router(StraightLineTestRouter);
    let res = custom
        .run(&graph, &LayoutOptions::default())
        .expect("custom pipeline should succeed");
    assert_eq!(res.edges.len(), 1);
    assert_eq!(res.edges[0].id, 42);
    assert_eq!(res.edges[0].points.len(), 2);
}

#[test]
fn long_edge_routes_through_dummy_corridor_avoiding_intermediate_nodes() {
    // 0 -> 1 -> 2 -> 3 plus long bypass 0 -> 3 spanning 3 layers
    let graph = Graph {
        nodes: vec![
            Node::new(0, 120.0, 48.0),
            Node::new(1, 120.0, 48.0),
            Node::new(2, 120.0, 48.0),
            Node::new(3, 120.0, 48.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 1, 2),
            Edge::new(2, 2, 3),
            Edge::new(3, 0, 3),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("long-edge layout");
    assert_no_node_overlap(&res.nodes);
    let bypass = &res.edges[3];
    assert_strictly_orthogonal(&bypass.points);

    // Verify no segment of the bypass edge intersects the interior of intermediate nodes 1 or 2.
    for intermediate in [&res.nodes[1], &res.nodes[2]] {
        for seg in bypass.points.windows(2) {
            let min_x = seg[0].x.min(seg[1].x);
            let max_x = seg[0].x.max(seg[1].x);
            let min_y = seg[0].y.min(seg[1].y);
            let max_y = seg[0].y.max(seg[1].y);
            let cuts_interior = max_x > intermediate.x + 1.0
                && min_x < intermediate.x + intermediate.width - 1.0
                && max_y > intermediate.y + 1.0
                && min_y < intermediate.y + intermediate.height - 1.0;
            assert!(
                !cuts_interior,
                "long edge cut through intermediate node {}: seg {:?} -> {:?}, node {:?}",
                intermediate.id, seg[0], seg[1], intermediate
            );
        }
    }
}

#[test]
fn disconnected_components_pack_cleanly_and_multi_self_loops_separate() {
    let graph = Graph {
        nodes: vec![
            // Component A
            Node::new(1, 100.0, 44.0),
            Node::new(2, 100.0, 44.0),
            // Component B (disconnected)
            Node::new(10, 110.0, 44.0),
            Node::new(11, 110.0, 44.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 0),
            Edge::new(2, 0, 0),
            Edge::new(3, 2, 3),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("multi-component layout");
    assert_no_node_overlap(&res.nodes);
    for edge in &res.edges {
        assert_strictly_orthogonal(&edge.points);
    }
    // Two self-loops on node 0 must have distinct non-coincident paths.
    assert_ne!(res.edges[1].points, res.edges[2].points);
}

#[test]
fn distinct_groups_stay_cohesive_and_non_overlapping_with_portless_multiedge_fanout() {
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 44.0),
            Node::new(1, 100.0, 44.0).with_group(1),
            Node::new(2, 100.0, 44.0).with_group(2),
            Node::new(3, 100.0, 44.0).with_group(1),
            Node::new(4, 100.0, 44.0).with_group(2),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 0, 3),
            Edge::new(3, 0, 4),
            // Parallel portless multi-edge between (0, 1)
            Edge::new(4, 0, 1),
        ],
        previous_layout: None,
        groups: vec![],
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("grouped layout");
    assert_eq!(res.groups.len(), 2);
    let g1 = &res.groups[0];
    let g2 = &res.groups[1];
    let sep_x = g1.x + g1.width <= g2.x + 1e-2 || g2.x + g2.width <= g1.x + 1e-2;
    let sep_y = g1.y + g1.height <= g2.y + 1e-2 || g2.y + g2.height <= g1.y + 1e-2;
    assert!(
        sep_x || sep_y,
        "distinct group boxes overlapped: {g1:?} vs {g2:?}"
    );

    // Parallel portless edges (0 and 4) must fan out from distinct start anchors on node 0.
    assert_ne!(res.edges[0].points[0], res.edges[4].points[0]);
    assert_eq!(res.to_previous_layout().nodes.len(), 5);
}

#[test]
fn nested_compound_groups_enclose_children_strictly_and_separate_siblings() {
    // Root group 1 encloses child groups 2 and 3; group 2 also encloses grandchild group 4.
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 44.0).with_group(4),
            Node::new(1, 100.0, 44.0).with_group(4),
            Node::new(2, 100.0, 44.0).with_group(3),
            Node::new(3, 100.0, 44.0).with_group(3),
        ],
        ports: vec![],
        edges: vec![Edge::new(0, 0, 1), Edge::new(1, 0, 2), Edge::new(2, 2, 3)],
        groups: vec![
            Group::new(1),
            Group::with_parent(2, 1),
            Group::with_parent(3, 1),
            Group::with_parent(4, 2),
        ],
        previous_layout: None,
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("nested group layout");
    assert_eq!(res.groups.len(), 4);
    let by_id = |id: u32| res.groups.iter().find(|g| g.group_id == id).unwrap();
    let g1 = by_id(1);
    let g2 = by_id(2);
    let g3 = by_id(3);
    let g4 = by_id(4);

    // Grandchild 4 strictly inside child 2, child 2 & 3 strictly inside root 1.
    for (parent, child) in [(g2, g4), (g1, g2), (g1, g3)] {
        assert!(
            parent.x <= child.x + 1e-2,
            "parent {parent:?} must enclose child {child:?}"
        );
        assert!(
            parent.y <= child.y + 1e-2,
            "parent {parent:?} must enclose child {child:?}"
        );
        assert!(
            parent.x + parent.width >= child.x + child.width - 1e-2,
            "parent {parent:?} must enclose child {child:?}"
        );
        assert!(
            parent.y + parent.height >= child.y + child.height - 1e-2,
            "parent {parent:?} must enclose child {child:?}"
        );
    }

    // Sibling groups 2 and 3 must not overlap.
    let sep_x = g2.x + g2.width <= g3.x + 1e-2 || g3.x + g3.width <= g2.x + 1e-2;
    let sep_y = g2.y + g2.height <= g3.y + 1e-2 || g3.y + g3.height <= g2.y + 1e-2;
    assert!(
        sep_x || sep_y,
        "sibling groups 2 and 3 overlapped: {g2:?} vs {g3:?}"
    );
}

#[test]
fn edge_labels_place_without_overlapping_nodes_or_other_labels() {
    let graph = Graph {
        nodes: vec![
            Node::new(0, 120.0, 48.0),
            Node::new(1, 120.0, 48.0),
            Node::new(2, 120.0, 48.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1).with_label(56.0, 18.0),
            Edge::new(1, 0, 2).with_label(56.0, 18.0),
            Edge::new(2, 0, 1).with_label(48.0, 18.0),
        ],
        ..Graph::default()
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("labeled edge layout");
    let mut rects: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (idx, er) in res.edges.iter().enumerate() {
        let lp = er.label_pos.expect("labeled edge must have label_pos");
        let w = graph.edges[idx].label_width;
        let h = graph.edges[idx].label_height;
        for n in &res.nodes {
            let sep_x = lp.x + w <= n.x + 1e-2 || n.x + n.width <= lp.x + 1e-2;
            let sep_y = lp.y + h <= n.y + 1e-2 || n.y + n.height <= lp.y + 1e-2;
            assert!(sep_x || sep_y, "label {idx} overlapped node {}", n.id);
        }
        for &(ox, oy, ow, oh) in &rects {
            let sep_x = lp.x + w <= ox + 1e-2 || ox + ow <= lp.x + 1e-2;
            let sep_y = lp.y + h <= oy + 1e-2 || oy + oh <= lp.y + 1e-2;
            assert!(sep_x || sep_y, "label {idx} overlapped earlier label");
        }
        rects.push((lp.x, lp.y, w, h));
    }
}

#[test]
fn tree_and_force_algorithms_produce_non_overlapping_orthogonal_layouts() {
    let graph = Graph {
        nodes: (0..8).map(|i| Node::new(i, 100.0, 44.0)).collect(),
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 1, 4),
            Edge::new(4, 2, 5),
            Edge::new(5, 2, 6),
            Edge::new(6, 6, 7).with_label(48.0, 16.0),
        ],
        ..Graph::default()
    };

    for algo in [
        orthel_core::LayoutAlgorithm::Tree,
        orthel_core::LayoutAlgorithm::Force,
    ] {
        let opts = LayoutOptions::default().with_algorithm(algo);
        let res = layout(&graph, &opts).expect("alt algorithm layout");
        assert_eq!(res.nodes.len(), 8);
        assert_eq!(res.edges.len(), 7);
        assert_no_node_overlap(&res.nodes);
        for edge in &res.edges {
            assert_strictly_orthogonal(&edge.points);
        }
        assert!(res.edges[6].label_pos.is_some());
    }
}

#[test]
fn large_1000_node_graph_layouts_cleanly_across_strategies() {
    let n = 1000_u32;
    let nodes: Vec<Node> = (0..n).map(|i| Node::new(i, 120.0, 44.0)).collect();
    let mut edges = Vec::with_capacity(1500);
    let mut eid = 0_u32;
    for i in 0..(n - 1) {
        edges.push(Edge::new(eid, i, i + 1));
        eid += 1;
        if i + 5 < n && i % 2 == 0 {
            edges.push(Edge::new(eid, i, i + 5));
            eid += 1;
        }
    }
    let graph = Graph {
        nodes,
        edges,
        ..Graph::default()
    };

    for opts in [
        LayoutOptions::default(),
        LayoutOptions::default().with_algorithm(orthel_core::LayoutAlgorithm::Tree),
        LayoutOptions::default().with_algorithm(orthel_core::LayoutAlgorithm::Force),
    ] {
        let res = layout(&graph, &opts).expect("1000-node layout");
        assert_eq!(res.nodes.len(), 1000);
        for e in &res.edges {
            assert_strictly_orthogonal(&e.points);
        }
    }
}

/// Count proper geometric crossings between perpendicular orthogonal edge segments
/// belonging to distinct edges.
fn count_orthogonal_edge_crossings(edges: &[orthel_core::EdgeRoute]) -> usize {
    let mut segs: Vec<(usize, f32, f32, f32, f32, bool)> = Vec::new();
    for (ei, e) in edges.iter().enumerate() {
        for w in e.points.windows(2) {
            let dx = (w[1].x - w[0].x).abs();
            let dy = (w[1].y - w[0].y).abs();
            if dx <= 1e-3 && dy <= 1e-3 {
                continue;
            }
            let horiz = dy <= 1e-3;
            segs.push((
                ei,
                w[0].x.min(w[1].x),
                w[0].x.max(w[1].x),
                w[0].y.min(w[1].y),
                w[0].y.max(w[1].y),
                horiz,
            ));
        }
    }

    let eps = 0.25_f32;
    let mut crossings = 0_usize;
    for i in 0..segs.len() {
        let (ei, ax0, ax1, ay0, ay1, ah) = segs[i];
        for &(ej, bx0, bx1, by0, by1, bh) in &segs[(i + 1)..] {
            if ei == ej || ah == bh {
                continue;
            }
            let (hx0, hx1, hy, vx, vy0, vy1) = if ah {
                (ax0, ax1, ay0, bx0, by0, by1)
            } else {
                (bx0, bx1, by0, ax0, ay0, ay1)
            };
            if vx > hx0 + eps && vx < hx1 - eps && hy > vy0 + eps && hy < vy1 - eps {
                crossings += 1;
            }
        }
    }
    crossings
}

#[test]
fn hub_1to25_and_wide_fanout_fanin_have_zero_orthogonal_segment_crossings() {
    // 1. stress-hub-1to25: 1 source hub fanning out to 25 targets (all 4 directions)
    let mut hub_nodes = vec![Node::new(0, 140.0, 56.0)];
    let mut hub_edges = Vec::new();
    for i in 1..=25_u32 {
        hub_nodes.push(Node::new(i, 120.0, 40.0));
        hub_edges.push(Edge::new(i - 1, 0, i));
    }
    let hub_graph = Graph {
        nodes: hub_nodes,
        edges: hub_edges,
        ..Graph::default()
    };
    for dir in [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ] {
        let res = layout(&hub_graph, &LayoutOptions::default().with_direction(dir))
            .expect("hub 1-to-25 layout");
        for e in &res.edges {
            assert_strictly_orthogonal(&e.points);
        }
        let crossings = count_orthogonal_edge_crossings(&res.edges);
        assert_eq!(
            crossings, 0,
            "stress-hub-1to25 ({dir:?}) must have 0 orthogonal segment crossings, got {crossings}"
        );
    }

    // 2. tree-wide-fanout-fanin: 1 root -> 16 mid nodes -> 1 sink (all 4 directions)
    let mut ff_nodes = vec![Node::new(0, 140.0, 48.0)];
    let mut ff_edges = Vec::new();
    for i in 1..=16_u32 {
        ff_nodes.push(Node::new(i, 120.0, 40.0));
    }
    ff_nodes.push(Node::new(17, 140.0, 48.0));
    let mut eid = 0_u32;
    for i in 1..=16_u32 {
        ff_edges.push(Edge::new(eid, 0, i));
        eid += 1;
        ff_edges.push(Edge::new(eid, i, 17));
        eid += 1;
    }
    let ff_graph = Graph {
        nodes: ff_nodes,
        edges: ff_edges,
        ..Graph::default()
    };
    for dir in [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ] {
        let res = layout(&ff_graph, &LayoutOptions::default().with_direction(dir))
            .expect("wide fanout-fanin layout");
        for e in &res.edges {
            assert_strictly_orthogonal(&e.points);
        }
        let crossings = count_orthogonal_edge_crossings(&res.edges);
        assert_eq!(
            crossings, 0,
            "tree-wide-fanout-fanin ({dir:?}) must have 0 orthogonal segment crossings, got {crossings}"
        );
    }
}

#[test]
fn group_padding_top_aspect_ratio_model_order_fixed_ratio_and_head_tail_labels() {
    // 1. Asymmetric group_padding_top (header bar clearance) + FixedRatio port + Head/Tail labels
    let mut n0 = Node::new(0, 120.0, 60.0).with_group(1);
    n0.port_constraint = PortConstraint::FixedRatio;
    let n1 = Node::new(1, 120.0, 60.0).with_group(1);
    let p0 = Port::new(0, 0, PortSide::East, 0).with_offset(0.25, 0.0);
    let g = Graph {
        nodes: vec![n0, n1],
        ports: vec![p0],
        edges: vec![
            Edge::new(0, 0, 1)
                .with_label(40.0, 14.0)
                .with_label_placement(orthel_core::LabelPlacement::Tail),
            Edge::new(1, 0, 1)
                .with_label(40.0, 14.0)
                .with_label_placement(orthel_core::LabelPlacement::Head),
        ],
        ..Graph::default()
    };
    let opts = LayoutOptions {
        group_padding: 16.0,
        group_padding_top: 44.0,
        ..LayoutOptions::default()
    };
    let res = layout(&g, &opts).expect("extended layout should succeed");
    let gb = &res.groups[0];
    let top_gap = res.nodes[0].y - gb.y;
    let bot_gap = (gb.y + gb.height) - (res.nodes[0].y + res.nodes[0].height);
    assert!(
        (top_gap - 44.0).abs() < 1e-2,
        "expected top_gap 44, got {top_gap}"
    );
    assert!(
        (bot_gap - 16.0).abs() < 1e-2,
        "expected bot_gap 16, got {bot_gap}"
    );
    assert!((res.ports[0].y - (res.nodes[0].y + 15.0)).abs() < 1e-2);
    let tail_x = res.edges[0].label_pos.expect("tail label").x;
    let head_x = res.edges[1].label_pos.expect("head label").x;
    assert!(
        tail_x < head_x,
        "tail ({tail_x}) should be left of head ({head_x})"
    );

    // 2. 2D aspect_ratio component packing produces wider/shorter canvas than 1D vertical stack
    let comps_graph = Graph {
        nodes: (0..9).map(|i| Node::new(i, 100.0, 50.0)).collect(),
        ..Graph::default()
    };
    let stack_1d = layout(&comps_graph, &LayoutOptions::default()).expect("1d");
    let pack_2d = layout(
        &comps_graph,
        &LayoutOptions {
            aspect_ratio: 1.6,
            ..LayoutOptions::default()
        },
    )
    .expect("2d");
    assert_no_node_overlap(&pack_2d.nodes);
    assert!(pack_2d.width > stack_1d.width && pack_2d.height < stack_1d.height);

    // 3. preserve_model_order keeps real nodes in strict declaration order even when edges cross
    let crossed = Graph {
        nodes: vec![
            Node::new(0, 80.0, 40.0),
            Node::new(1, 80.0, 40.0),
            Node::new(2, 80.0, 40.0),
            Node::new(3, 80.0, 40.0),
        ],
        edges: vec![Edge::new(0, 0, 3), Edge::new(1, 1, 2), Edge::new(2, 1, 3)],
        ..Graph::default()
    };
    let preserved = layout(
        &crossed,
        &LayoutOptions {
            preserve_model_order: true,
            ..LayoutOptions::default()
        },
    )
    .expect("model order");
    assert!(preserved.nodes[0].y < preserved.nodes[1].y);
    assert!(preserved.nodes[2].y < preserved.nodes[3].y);
}

#[test]
fn tree_layout_contour_tucking_narrows_asymmetric_trees_without_overlap() {
    // Asymmetric tree: root (0) -> left child (1) with 4 leaves (3..6) at depth 2,
    // and right child (2) with no depth-2 children.
    // Naive subtree-span summation reserves 380 + 20 + 80 + 40 = 520px;
    // Reingold-Tilford contour merging tucks (2) above (1)'s rightmost depth-2 leaves -> 420px.
    let graph = Graph {
        nodes: (0..7).map(|i| Node::new(i, 80.0, 40.0)).collect(),
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 1, 4),
            Edge::new(4, 1, 5),
            Edge::new(5, 1, 6),
        ],
        ..Graph::default()
    };
    let opts = LayoutOptions {
        direction: Direction::Down,
        node_spacing: 20.0,
        padding: 20.0,
        algorithm: orthel_core::LayoutAlgorithm::Tree,
        ..LayoutOptions::default()
    };
    let res = layout(&graph, &opts).expect("tree layout");
    assert_no_node_overlap(&res.nodes);
    for edge in &res.edges {
        assert_strictly_orthogonal(&edge.points);
    }
    assert!(
        res.width < 460.0,
        "expected contour tucking width < 460 (vs naive 520), got {}",
        res.width
    );
}

#[test]
fn force_layout_preserves_2d_separation_and_zero_overlap() {
    // 2 disconnected clusters stacked vertically via Mental-Map prior (plus overlapping pairs).
    let prev = PreviousLayout {
        nodes: vec![
            PreviousNodePos {
                node_id: 0,
                x: 100.0,
                y: 100.0,
                layer: 0,
                order: 0,
            },
            PreviousNodePos {
                node_id: 1,
                x: 110.0,
                y: 105.0,
                layer: 0,
                order: 1,
            },
            PreviousNodePos {
                node_id: 2,
                x: 100.0,
                y: 500.0,
                layer: 0,
                order: 2,
            },
            PreviousNodePos {
                node_id: 3,
                x: 110.0,
                y: 505.0,
                layer: 0,
                order: 3,
            },
        ],
    };
    let graph = Graph {
        nodes: (0..4).map(|i| Node::new(i, 100.0, 48.0)).collect(),
        edges: vec![Edge::new(0, 0, 1), Edge::new(1, 2, 3)],
        previous_layout: Some(prev),
        ..Graph::default()
    };
    let opts = LayoutOptions {
        algorithm: orthel_core::LayoutAlgorithm::Force,
        stability_weight: 0.9,
        ..LayoutOptions::default()
    };
    let res = layout(&graph, &opts).expect("force layout");
    assert_no_node_overlap(&res.nodes);
    // Vertical separation between top cluster (0,1) and bottom cluster (2,3) should remain significant
    let top_y = res.nodes[0].y.max(res.nodes[1].y);
    let bot_y = res.nodes[2].y.min(res.nodes[3].y);
    assert!(
        bot_y > top_y + 100.0,
        "expected 2D vertical cluster separation, got top_y={top_y}, bot_y={bot_y}"
    );
}

#[test]
fn cyclic_inter_group_graph_keeps_groups_cleanly_separated() {
    // Group 1 (nodes 0, 1) <-> Group 2 (nodes 2, 3) bidirectional cycle across groups.
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 44.0).with_group(1),
            Node::new(1, 100.0, 44.0).with_group(1),
            Node::new(2, 100.0, 44.0).with_group(2),
            Node::new(3, 100.0, 44.0).with_group(2),
        ],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 1, 2),
            Edge::new(2, 2, 3),
            Edge::new(3, 3, 0),
        ],
        groups: vec![Group::new(1), Group::new(2)],
        ..Graph::default()
    };
    let res = layout(&graph, &LayoutOptions::default()).expect("cyclic grouped layout");
    assert_no_node_overlap(&res.nodes);
    assert_eq!(res.groups.len(), 2);
    let g1 = &res.groups[0];
    let g2 = &res.groups[1];
    let sep_x = g1.x + g1.width <= g2.x + 1e-2 || g2.x + g2.width <= g1.x + 1e-2;
    let sep_y = g1.y + g1.height <= g2.y + 1e-2 || g2.y + g2.height <= g1.y + 1e-2;
    assert!(
        sep_x || sep_y,
        "group bounding boxes must remain disjoint even with inter-group cycle: {g1:?} vs {g2:?}"
    );
}

#[test]
fn five_level_nested_groups_enclose_cleanly() {
    let groups = vec![
        Group::new(1),
        Group::with_parent(2, 1),
        Group::with_parent(3, 2),
        Group::with_parent(4, 3),
        Group::with_parent(5, 4),
    ];
    let graph = Graph {
        nodes: vec![
            Node::new(0, 90.0, 40.0).with_group(5),
            Node::new(1, 90.0, 40.0).with_group(5),
            Node::new(2, 90.0, 40.0).with_group(1),
        ],
        edges: vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2)],
        groups,
        ..Graph::default()
    };
    let res = layout(&graph, &LayoutOptions::default()).expect("5-level nested layout");
    assert_no_node_overlap(&res.nodes);
    assert_eq!(res.groups.len(), 5);
    for gid in 2..=5_u32 {
        let child = res.groups.iter().find(|g| g.group_id == gid).unwrap();
        let parent = res.groups.iter().find(|g| g.group_id == gid - 1).unwrap();
        assert!(
            parent.x <= child.x + 1e-2
                && parent.y <= child.y + 1e-2
                && parent.x + parent.width >= child.x + child.width - 1e-2
                && parent.y + parent.height >= child.y + child.height - 1e-2,
            "parent group {} failed to enclose child group {}",
            parent.group_id,
            child.group_id
        );
    }
}

#[test]
fn crowded_edge_labels_stay_local_near_their_edge() {
    // 6 parallel labeled edges between node 0 and node 1 (forcing dense label packing).
    let edges: Vec<Edge> = (0..6)
        .map(|i| Edge::new(i, 0, 1).with_label(56.0, 18.0))
        .collect();
    let graph = Graph {
        nodes: vec![Node::new(0, 100.0, 50.0), Node::new(1, 100.0, 50.0)],
        edges,
        ..Graph::default()
    };
    let res = layout(&graph, &LayoutOptions::default()).expect("crowded edge labels");
    assert_no_node_overlap(&res.nodes);
    let max_node_bottom = res
        .nodes
        .iter()
        .map(|n| n.y + n.height)
        .fold(0.0_f32, f32::max);
    // Labels should stay near the edge bundle rather than all dumping at the global bottom
    let any_near_mid = res.edges.iter().any(|er| {
        let lp = er.label_pos.expect("label_pos");
        lp.y <= max_node_bottom + 40.0
    });
    assert!(any_near_mid, "at least some labels must stay near the edge");
    // Verify no pairwise label-label overlap
    let rects: Vec<(f32, f32, f32, f32)> = res
        .edges
        .iter()
        .map(|er| {
            let lp = er.label_pos.unwrap();
            (lp.x, lp.y, 56.0, 18.0)
        })
        .collect();
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let (ax, ay, aw, ah) = rects[i];
            let (bx, by, bw, bh) = rects[j];
            let sep_x = ax + aw <= bx + 1e-2 || bx + bw <= ax + 1e-2;
            let sep_y = ay + ah <= by + 1e-2 || by + bh <= ay + 1e-2;
            assert!(sep_x || sep_y, "labels {i} and {j} overlapped");
        }
    }
}
