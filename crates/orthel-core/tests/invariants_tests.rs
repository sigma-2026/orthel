//! Deterministic property-based invariant test suite for `orthel-core`.
//!
//! Generates 100+ diverse original graphs (DAGs, cyclic networks, multi-component graphs,
//! dense fan-in/fan-out workflows, fixed ports, self-loops, grouped graphs, and incremental
//! Mental-Map mutations) using a self-contained deterministic xorshift64 PRNG (zero external
//! dependencies) and asserts core mathematical invariants on every single output.

use orthel_core::{
    layout, Direction, Edge, Graph, Group, LayoutAlgorithm, LayoutOptions, LayoutResult, Node,
    PlacementStrategy, Port, PortConstraint, PortSide, PreviousLayout, PreviousNodePos,
};

struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range_usize(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }

    fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        let frac = ((self.next_u64() & 0xffff) as f32) / 65535.0;
        lo + frac * (hi - lo)
    }
}

fn assert_layout_invariants(graph: &Graph, res: &LayoutResult, opts: &LayoutOptions) {
    assert!(res.width.is_finite() && res.width >= 0.0);
    assert!(res.height.is_finite() && res.height >= 0.0);
    assert_eq!(res.nodes.len(), graph.nodes.len());
    assert_eq!(res.ports.len(), graph.ports.len());
    assert_eq!(res.edges.len(), graph.edges.len());

    // 1. All coordinates finite and non-overlapping
    for (i, a) in res.nodes.iter().enumerate() {
        assert!(a.x.is_finite() && a.y.is_finite());
        assert!(a.width.is_finite() && a.height.is_finite());
        for b in res.nodes.iter().skip(i + 1) {
            let sep_x = a.x + a.width <= b.x + 1e-2 || b.x + b.width <= a.x + 1e-2;
            let sep_y = a.y + a.height <= b.y + 1e-2 || b.y + b.height <= a.y + 1e-2;
            assert!(
                sep_x || sep_y,
                "overlap between node {} ({:?}) and node {} ({:?})",
                a.id,
                a,
                b.id,
                b
            );
        }
    }

    // 2. Ports lie on expected owning node boundary (unless FixedPosition)
    for (idx, p) in res.ports.iter().enumerate() {
        assert!(p.x.is_finite() && p.y.is_finite());
        let owner = &res.nodes[p.node_index as usize];
        let model_node = &graph.nodes[p.node_index as usize];
        if model_node.port_constraint != PortConstraint::FixedPosition {
            assert!(
                p.x >= owner.x - 1e-2 && p.x <= owner.x + owner.width + 1e-2,
                "port {idx} x out of owner bounds"
            );
            assert!(
                p.y >= owner.y - 1e-2 && p.y <= owner.y + owner.height + 1e-2,
                "port {idx} y out of owner bounds"
            );
        }
    }

    // 3. Every edge polyline is finite, strictly 90-degree orthogonal, avoids unrelated
    //    node interiors, and any placed edge labels avoid all nodes and other labels.
    let mut placed_label_rects: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (eidx, edge) in res.edges.iter().enumerate() {
        assert!(edge.points.len() >= 2, "edge {} has < 2 points", edge.id);
        for pt in &edge.points {
            assert!(pt.x.is_finite() && pt.y.is_finite());
        }
        let src_idx = graph.edges[eidx].source_node as usize;
        let tgt_idx = graph.edges[eidx].target_node as usize;
        for seg in edge.points.windows(2) {
            let dx = (seg[0].x - seg[1].x).abs();
            let dy = (seg[0].y - seg[1].y).abs();
            assert!(
                dx < 1e-2 || dy < 1e-2,
                "edge {} has diagonal segment {:?} -> {:?}",
                edge.id,
                seg[0],
                seg[1]
            );

            // Assert segment never cuts through the open interior of ANY node
            // (including src/tgt unless the anchor itself is a FixedPosition interior port).
            let min_x = seg[0].x.min(seg[1].x);
            let max_x = seg[0].x.max(seg[1].x);
            let min_y = seg[0].y.min(seg[1].y);
            let max_y = seg[0].y.max(seg[1].y);
            let p0 = edge.points[0];
            let p_last = edge.points[edge.points.len() - 1];
            for (nidx, node) in res.nodes.iter().enumerate() {
                if node.width <= 1.0 || node.height <= 1.0 {
                    continue;
                }
                if nidx == src_idx
                    && p0.x > node.x + 0.5
                    && p0.x < node.x + node.width - 0.5
                    && p0.y > node.y + 0.5
                    && p0.y < node.y + node.height - 0.5
                {
                    continue;
                }
                if nidx == tgt_idx
                    && p_last.x > node.x + 0.5
                    && p_last.x < node.x + node.width - 0.5
                    && p_last.y > node.y + 0.5
                    && p_last.y < node.y + node.height - 0.5
                {
                    continue;
                }
                let cuts_interior = max_x > node.x + 0.5
                    && min_x < node.x + node.width - 0.5
                    && max_y > node.y + 0.5
                    && min_y < node.y + node.height - 0.5;
                assert!(
                    !cuts_interior,
                    "edge {} (src={}, tgt={}) cut through node {} ({:?}): seg {:?} -> {:?}",
                    edge.id, src_idx, tgt_idx, node.id, node, seg[0], seg[1]
                );
            }
        }

        let lw = graph.edges[eidx].label_width;
        let lh = graph.edges[eidx].label_height;
        if lw > 0.0 && lh > 0.0 {
            let lp = edge.label_pos.expect("labeled edge must have label_pos");
            assert!(lp.x.is_finite() && lp.y.is_finite());
            for node in &res.nodes {
                let sep_x = lp.x + lw <= node.x + 1e-2 || node.x + node.width <= lp.x + 1e-2;
                let sep_y = lp.y + lh <= node.y + 1e-2 || node.y + node.height <= lp.y + 1e-2;
                assert!(
                    sep_x || sep_y,
                    "edge {} label overlapped node {}",
                    edge.id,
                    node.id
                );
            }
            for &(ox, oy, ow, oh) in &placed_label_rects {
                let sep_x = lp.x + lw <= ox + 1e-2 || ox + ow <= lp.x + 1e-2;
                let sep_y = lp.y + lh <= oy + 1e-2 || oy + oh <= lp.y + 1e-2;
                assert!(
                    sep_x || sep_y,
                    "edge {} label overlapped another label",
                    edge.id
                );
            }
            placed_label_rects.push((lp.x, lp.y, lw, lh));
        } else {
            assert!(edge.label_pos.is_none());
        }
    }

    // 4. Nested group containment: every child group lies strictly inside its parent group.
    for g in &graph.groups {
        if let Some(pid) = g.parent_group {
            if let (Some(cb), Some(pb)) = (
                res.groups.iter().find(|b| b.group_id == g.id),
                res.groups.iter().find(|b| b.group_id == pid),
            ) {
                assert!(
                    pb.x <= cb.x + 1e-2
                        && pb.y <= cb.y + 1e-2
                        && pb.x + pb.width >= cb.x + cb.width - 1e-2
                        && pb.y + pb.height >= cb.y + cb.height - 1e-2,
                    "parent group {pb:?} failed to enclose child group {cb:?}"
                );
            }
        }
    }

    // 4. Determinism: identical call produces identical output
    let second = layout(graph, opts).expect("second deterministic layout");
    assert_eq!(res, &second, "layout must be bit-for-bit deterministic");
}

fn generate_random_graph(rng: &mut Rng, node_count: usize, edge_count: usize) -> Graph {
    let mut nodes = Vec::with_capacity(node_count);
    let mut ports = Vec::new();

    for i in 0..node_count {
        let mut node = Node::new(
            (i as u32) + 100,
            rng.range_f32(60.0, 220.0),
            rng.range_f32(32.0, 96.0),
        );
        if rng.range_usize(4) == 0 {
            node.group_id = Some((rng.range_usize(3) as u32) + 1);
        }
        node.port_constraint = match rng.range_usize(4) {
            0 => PortConstraint::Free,
            1 => PortConstraint::FixedSide,
            2 => PortConstraint::FixedOrder,
            _ => PortConstraint::FixedPosition,
        };
        nodes.push(node);

        let pcount = rng.range_usize(3);
        for p in 0..pcount {
            let side = match rng.range_usize(5) {
                0 => PortSide::Auto,
                1 => PortSide::North,
                2 => PortSide::East,
                3 => PortSide::South,
                _ => PortSide::West,
            };
            let mut port = Port::new(ports.len() as u32, i as u32, side, p as u32);
            port.offset_x = rng.range_f32(0.0, nodes[i].width);
            port.offset_y = rng.range_f32(0.0, nodes[i].height);
            ports.push(port);
        }
    }

    let mut ports_by_node: Vec<Vec<u32>> = vec![Vec::new(); node_count];
    for (pidx, p) in ports.iter().enumerate() {
        ports_by_node[p.node_index as usize].push(pidx as u32);
    }

    let mut edges = Vec::with_capacity(edge_count);
    for e in 0..edge_count {
        if node_count == 0 {
            break;
        }
        let u = rng.range_usize(node_count);
        let v = rng.range_usize(node_count);
        let sp = if !ports_by_node[u].is_empty() && rng.range_usize(2) == 0 {
            Some(ports_by_node[u][rng.range_usize(ports_by_node[u].len())])
        } else {
            None
        };
        let tp = if !ports_by_node[v].is_empty() && rng.range_usize(2) == 0 {
            Some(ports_by_node[v][rng.range_usize(ports_by_node[v].len())])
        } else {
            None
        };
        let (lw, lh) = if rng.range_usize(5) == 0 {
            (rng.range_f32(24.0, 64.0), rng.range_f32(12.0, 22.0))
        } else {
            (0.0, 0.0)
        };
        edges.push(Edge {
            id: e as u32,
            source_node: u as u32,
            source_port: sp,
            target_node: v as u32,
            target_port: tp,
            label_width: lw,
            label_height: lh,
            label_placement: orthel_core::LabelPlacement::Center,
        });
    }

    let groups = if node_count > 3 && rng.range_usize(3) == 0 {
        vec![
            Group::new(1),
            Group::with_parent(2, 1),
            Group::with_parent(3, 1),
        ]
    } else {
        Vec::new()
    };

    Graph {
        nodes,
        ports,
        edges,
        groups,
        previous_layout: None,
    }
}

#[test]
fn property_suite_120_diverse_graphs_across_all_directions() {
    let mut rng = Rng::new(0x0007_0517_C0DE_BEEF);
    let dirs = [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ];

    for case in 0..120 {
        let n = match case % 6 {
            0 => 0,
            1 => 1,
            2 => 2 + rng.range_usize(5),
            3 => 6 + rng.range_usize(12),
            4 => 15 + rng.range_usize(25),
            _ => 30 + rng.range_usize(30),
        };
        let e = if n == 0 {
            0
        } else {
            rng.range_usize(n * 2 + 4)
        };

        let mut graph = generate_random_graph(&mut rng, n, e);
        let opts = LayoutOptions {
            direction: dirs[case % 4],
            node_spacing: rng.range_f32(8.0, 48.0),
            layer_spacing: rng.range_f32(24.0, 96.0),
            edge_spacing: rng.range_f32(4.0, 16.0),
            padding: rng.range_f32(0.0, 32.0),
            group_padding: rng.range_f32(4.0, 24.0),
            group_padding_top: if case % 4 == 0 {
                rng.range_f32(16.0, 48.0)
            } else {
                0.0
            },
            aspect_ratio: if case % 6 == 0 { 1.6 } else { 0.0 },
            preserve_model_order: case % 9 == 0,
            stability_weight: rng.range_f32(0.0, 1.0),
            crossing_sweeps: (1 + rng.range_usize(8)) as u32,
            placement_strategy: if case % 5 == 0 {
                PlacementStrategy::Compact
            } else {
                PlacementStrategy::Balanced
            },
            layering_strategy: if case % 7 == 0 {
                orthel_core::LayeringStrategy::LongestPath
            } else {
                orthel_core::LayeringStrategy::NetworkSimplex
            },
            algorithm: orthel_core::LayoutAlgorithm::Layered,
        };

        let first = layout(&graph, &opts).expect("random graph layout should succeed");
        assert_layout_invariants(&graph, &first, &opts);

        // Incremental mutation: feed PreviousLayout and append one node + edge
        if n > 0 && case % 3 == 0 {
            let prev = PreviousLayout {
                nodes: first
                    .nodes
                    .iter()
                    .map(|np| PreviousNodePos {
                        node_id: np.id,
                        x: np.x,
                        y: np.y,
                        layer: np.layer,
                        order: np.order,
                    })
                    .collect(),
            };
            graph.previous_layout = Some(prev);
            graph.nodes.push(Node::new(9999, 110.0, 44.0));
            graph.edges.push(Edge::new(9999, 0, n as u32));
            let second = layout(&graph, &opts).expect("incremental layout should succeed");
            assert_layout_invariants(&graph, &second, &opts);
        }
    }
}

#[test]
fn degenerate_edge_cases_never_panic() {
    let cases = [
        // Empty graph
        Graph::default(),
        // Zero-sized nodes with self-loops and parallel multiedges
        Graph {
            nodes: vec![Node::new(0, 0.0, 0.0), Node::new(1, 0.0, 0.0)],
            ports: vec![],
            edges: vec![
                Edge::new(0, 0, 0),
                Edge::new(1, 0, 0),
                Edge::new(2, 0, 1),
                Edge::new(3, 0, 1),
                Edge::new(4, 1, 0),
            ],
            previous_layout: None,
            groups: vec![],
        },
        // Disconnected forest of 6 isolated nodes
        Graph {
            nodes: (0..6).map(|i| Node::new(i, 90.0, 40.0)).collect(),
            ports: vec![],
            edges: vec![],
            previous_layout: None,
            groups: vec![],
        },
    ];

    let opts = LayoutOptions::default();
    for g in &cases {
        let res = layout(g, &opts).expect("degenerate graph should succeed");
        assert_layout_invariants(g, &res, &opts);
        for e in &res.edges {
            assert!(!e.points.is_empty());
        }
    }
}

#[test]
fn force_and_tree_fuzz_zero_overlaps_across_80_random_graphs() {
    let mut rng = Rng::new(0x54F0_C3A1_9B22_7711);

    for case in 0..80 {
        // Explicitly cover dense 54-node and variable-width heterogeneous graphs.
        let n = match case % 5 {
            0 => 54,
            1 => 2 + rng.range_usize(20),
            2 => 30 + rng.range_usize(40),
            3 => 64,
            _ => 80 + rng.range_usize(30),
        };
        let e = rng.range_usize(n * 2 + 1);
        let graph = generate_random_graph(&mut rng, n, e);

        for algo in [LayoutAlgorithm::Force, LayoutAlgorithm::Tree] {
            let opts = LayoutOptions::default().with_algorithm(algo);
            let res = layout(&graph, &opts).expect("alt algorithm layout must succeed");
            assert_eq!(res.nodes.len(), graph.nodes.len());

            // Strict zero pairwise node overlaps across every Force & Tree output.
            for (i, a) in res.nodes.iter().enumerate() {
                assert!(a.x.is_finite() && a.y.is_finite());
                for b in res.nodes.iter().skip(i + 1) {
                    let sep_x = a.x + a.width <= b.x + 1e-2 || b.x + b.width <= a.x + 1e-2;
                    let sep_y = a.y + a.height <= b.y + 1e-2 || b.y + b.height <= a.y + 1e-2;
                    assert!(
                        sep_x || sep_y,
                        "{algo:?} case={case} (n={n}) overlap between id={} ({a:?}) and id={} ({b:?})",
                        a.id,
                        b.id
                    );
                }
            }
            for edge in &res.edges {
                assert!(edge.points.len() >= 2);
                for seg in edge.points.windows(2) {
                    let dx = (seg[0].x - seg[1].x).abs();
                    let dy = (seg[0].y - seg[1].y).abs();
                    assert!(dx < 1e-2 || dy < 1e-2, "{algo:?} diagonal segment");
                }
            }
        }
    }
}

#[test]
fn all_16_port_side_combinations_never_pierce_self_nodes() {
    let sides = [
        PortSide::North,
        PortSide::East,
        PortSide::South,
        PortSide::West,
    ];
    for dir in [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ] {
        for &s_side in &sides {
            for &t_side in &sides {
                let mut n0 = Node::new(0, 140.0, 64.0);
                let mut n1 = Node::new(1, 140.0, 64.0);
                n0.port_constraint = PortConstraint::FixedSide;
                n1.port_constraint = PortConstraint::FixedSide;
                let graph = Graph {
                    nodes: vec![n0, n1],
                    ports: vec![Port::new(0, 0, s_side, 0), Port::new(1, 1, t_side, 0)],
                    edges: vec![Edge {
                        id: 0,
                        source_node: 0,
                        source_port: Some(0),
                        target_node: 1,
                        target_port: Some(1),
                        label_width: 0.0,
                        label_height: 0.0,
                        label_placement: orthel_core::LabelPlacement::Center,
                    }],
                    groups: vec![],
                    previous_layout: None,
                };
                let opts = LayoutOptions {
                    direction: dir,
                    ..LayoutOptions::default()
                };
                let res = layout(&graph, &opts).expect("port combo layout");
                assert_layout_invariants(&graph, &res, &opts);
            }
        }
    }
}

#[test]
fn repeated_layout_with_stability_weight_is_idempotent() {
    let mut graph = Graph {
        nodes: (0..8).map(|i| Node::new(i, 110.0, 44.0)).collect(),
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 1, 4),
            Edge::new(4, 2, 5),
            Edge::new(5, 3, 6),
            Edge::new(6, 4, 6),
            Edge::new(7, 5, 7),
            Edge::new(8, 6, 7),
        ],
        groups: vec![],
        previous_layout: None,
    };
    let opts = LayoutOptions {
        stability_weight: 0.65,
        ..LayoutOptions::default()
    };
    let first = layout(&graph, &opts).expect("first layout");
    graph.previous_layout = Some(PreviousLayout {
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
    });
    let second = layout(&graph, &opts).expect("second layout");
    assert!((first.width - second.width).abs() < 1e-2);
    assert!((first.height - second.height).abs() < 1e-2);
    for (a, b) in first.nodes.iter().zip(second.nodes.iter()) {
        assert!((a.x - b.x).abs() < 1e-2 && (a.y - b.y).abs() < 1e-2);
    }
}

#[test]
fn multi_component_preserves_unique_layer_order() {
    let graph = Graph {
        nodes: (0..6).map(|i| Node::new(i, 100.0, 40.0)).collect(),
        ports: vec![],
        edges: vec![Edge::new(0, 0, 1), Edge::new(1, 2, 3), Edge::new(2, 4, 5)],
        groups: vec![],
        previous_layout: None,
    };
    let res = layout(&graph, &LayoutOptions::default()).expect("multi-component");
    let mut seen = std::collections::HashSet::new();
    for n in &res.nodes {
        assert!(
            seen.insert((n.layer, n.order)),
            "duplicate (layer, order) = ({}, {}) for node {}",
            n.layer,
            n.order,
            n.id
        );
    }
}
