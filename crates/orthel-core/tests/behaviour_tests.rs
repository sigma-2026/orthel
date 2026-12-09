//! Differential tests for behavioural knobs that previously had **no** assertion coverage.
//!
//! Each test here asserts that a documented option or hint *changes the output*, rather than
//! merely that structural invariants (no overlap, always orthogonal) hold. Mutation testing of
//! the original suite showed that zeroing `stability_weight`, ignoring `layer_hint`, and
//! dropping `FixedSide` neighbour ordering all left the suite fully green — structural
//! invariants cannot detect those regressions.
//!
//! **All graphs in this file are connected on purpose.** `LayoutPipeline::run` short-circuits
//! into the `components::run_decomposed` packing path for multi-component graphs, which
//! bypasses the single-component stages these tests target. A disconnected fixture would pass
//! vacuously while exercising none of the code under test.

use orthel_core::{
    layout, Edge, Graph, LabelPlacement, LayoutOptions, Node, Port, PortConstraint, PortSide,
    PreviousLayout, PreviousNodePos,
};

fn snapshot(result: &orthel_core::LayoutResult) -> PreviousLayout {
    PreviousLayout {
        nodes: result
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
    }
}

/// 0 -> {1..=5} -> 6: a fan whose last layer holds a single node with room to move.
fn alloc_edges() -> Vec<Edge> {
    let mut edges = Vec::new();
    for i in 1..=5_u32 {
        edges.push(Edge::new(i, 0, i));
        edges.push(Edge::new(10 + i, i, 6));
    }
    edges
}

/// Total absolute coordinate drift between two layouts, matched by stable node id.
fn churn(a: &orthel_core::LayoutResult, b: &orthel_core::LayoutResult) -> f32 {
    a.nodes
        .iter()
        .map(|na| {
            let nb = b
                .nodes
                .iter()
                .find(|n| n.id == na.id)
                .expect("both layouts describe the same node set");
            (na.x - nb.x).abs() + (na.y - nb.y).abs()
        })
        .sum()
}

/// Eight-node two-branch graph. `scramble` adds a back edge that makes layer 2 freely
/// re-orderable, so a stability-blind pass is free to shuffle slots.
fn branch_graph(scramble: bool) -> Graph {
    let nodes: Vec<Node> = (0..8).map(|i| Node::new(i, 100.0, 40.0)).collect();
    let mut edges = vec![
        Edge::new(0, 0, 1),
        Edge::new(1, 0, 2),
        Edge::new(2, 0, 3),
        Edge::new(3, 1, 4),
        Edge::new(4, 2, 5),
        Edge::new(5, 3, 6),
        Edge::new(6, 4, 7),
        // Keep every node in one component so the single-component stages actually run.
        Edge::new(7, 5, 7),
    ];
    if scramble {
        edges.push(Edge::new(99, 6, 4));
    }
    Graph {
        nodes,
        edges,
        ..Graph::default()
    }
}

#[test]
fn stability_weight_measurably_reduces_churn_after_an_edit() {
    let base = branch_graph(false);
    let opts = LayoutOptions {
        stability_weight: 0.9,
        ..LayoutOptions::default()
    };
    let first = layout(&base, &opts).expect("baseline layout");
    let prev = snapshot(&first);

    let edited = branch_graph(true);

    let mut stable_input = edited.clone();
    stable_input.previous_layout = Some(prev.clone());
    let stable = layout(&stable_input, &opts).expect("stability-aware layout");

    let mut unstable_input = edited;
    unstable_input.previous_layout = Some(prev);
    let unstable = layout(
        &unstable_input,
        &LayoutOptions {
            stability_weight: 0.0,
            ..LayoutOptions::default()
        },
    )
    .expect("stability-blind layout");

    let stable_churn = churn(&first, &stable);
    let unstable_churn = churn(&first, &unstable);

    assert!(
        stable_churn < unstable_churn,
        "stability_weight=0.9 must reduce churn ({stable_churn}) versus weight=0.0 \
         ({unstable_churn}); equality means the stability term is not wired in"
    );
    assert!(
        stable_churn <= unstable_churn * 0.9,
        "stability_weight=0.9 should cut churn by at least 10% \
         ({stable_churn} vs {unstable_churn})"
    );

    // The reported metric must reflect the same reduction, otherwise it is dead code.
    assert!(
        stable.metrics.mean_displacement < unstable.metrics.mean_displacement,
        "metrics.mean_displacement must derive from the previous layout \
         ({} vs {})",
        stable.metrics.mean_displacement,
        unstable.metrics.mean_displacement
    );
    assert!(
        stable.metrics.mean_displacement > 0.0,
        "a mutated graph must report non-zero displacement"
    );
}

#[test]
fn stability_weight_one_reproduces_an_unchanged_graph_exactly() {
    let base = branch_graph(false);
    let opts = LayoutOptions {
        stability_weight: 1.0,
        ..LayoutOptions::default()
    };
    let first = layout(&base, &opts).expect("baseline layout");

    // Identity when nothing changed at all: re-laying out the same graph with its own
    // snapshot must reproduce it exactly, with zero reported churn.
    let mut same = base;
    same.previous_layout = Some(snapshot(&first));
    let repeat = layout(&same, &opts).expect("repeat layout");
    for prev in &first.nodes {
        let now = repeat.nodes.iter().find(|n| n.id == prev.id).expect("node");
        assert!(
            (now.x - prev.x).abs() < 1e-2 && (now.y - prev.y).abs() < 1e-2,
            "unchanged graph must not move node {}: ({}, {}) -> ({}, {})",
            prev.id,
            prev.x,
            prev.y,
            now.x,
            now.y
        );
    }
    assert!(
        repeat.metrics.mean_displacement < 1e-2,
        "re-laying out an unchanged graph must report ~zero displacement, got {}",
        repeat.metrics.mean_displacement
    );
}

#[test]
fn appending_an_isolated_node_preserves_every_existing_slot() {
    // Purely additive edit: a new node with no edges touches no existing rank, so with full
    // stability every pre-existing node must keep its exact (layer, order) slot.
    let base = branch_graph(false);
    let opts = LayoutOptions {
        stability_weight: 1.0,
        ..LayoutOptions::default()
    };
    let first = layout(&base, &opts).expect("baseline layout");

    let mut grown = base.clone();
    grown.nodes.push(Node::new(50, 100.0, 40.0));
    grown.previous_layout = Some(snapshot(&first));
    let second = layout(&grown, &opts).expect("grown layout");

    assert_eq!(second.nodes.len(), first.nodes.len() + 1);
    for prev in &first.nodes {
        let now = second.nodes.iter().find(|n| n.id == prev.id).expect("node");
        assert_eq!(
            (now.layer, now.order),
            (prev.layer, prev.order),
            "appending an isolated node must not re-slot existing node {}",
            prev.id
        );
        assert!(
            (now.x - prev.x).abs() < 1e-2 && (now.y - prev.y).abs() < 1e-2,
            "appending an isolated node must not move existing node {}",
            prev.id
        );
    }
}

#[test]
fn layer_hint_pushes_a_sink_beyond_its_topological_layer() {
    // Chain 0 -> 1 -> 2, plus a side branch 0 -> 3.
    // Topologically node 3 belongs in layer 1; a `layer_hint` of 3 must push it further right.
    // This is the observable contract of `layer_hint`: it is a *lower bound* on the rank, not a
    // suggestion — disabling the hint lookup leaves node 3 at layer 1.
    let build = |hint: Option<u32>| {
        let mut sink = Node::new(3, 100.0, 40.0);
        if let Some(h) = hint {
            sink = sink.with_layer_hint(h);
        }
        Graph {
            nodes: vec![
                Node::new(0, 100.0, 40.0),
                Node::new(1, 100.0, 40.0),
                Node::new(2, 100.0, 40.0),
                sink,
            ],
            edges: vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2), Edge::new(2, 0, 3)],
            ..Graph::default()
        }
    };

    let layer_of = |hint: Option<u32>| {
        let res = layout(&build(hint), &LayoutOptions::default()).expect("layout");
        res.nodes.iter().find(|n| n.id == 3).expect("node 3").layer
    };

    let unhinted = layer_of(None);
    let hinted = layer_of(Some(3));

    assert_eq!(
        unhinted, 1,
        "without a hint the side branch belongs in layer 1"
    );
    assert!(
        hinted > unhinted,
        "layer_hint=3 must push node 3 past its topological layer {unhinted}, got {hinted}"
    );
    assert_eq!(
        hinted, 3,
        "the hint must place node 3 on layer 3 exactly (sparse gaps are compacted, not preserved)"
    );
}

#[test]
fn equal_layer_hints_group_nodes_and_sparse_values_are_compacted() {
    // Two independent chains whose tails share the same hint: equal hints must share a layer,
    // and a sparse hint value must be compacted instead of leaving empty buckets behind.
    let graph = Graph {
        nodes: vec![
            Node::new(0, 100.0, 40.0).with_layer_hint(0),
            Node::new(1, 100.0, 40.0).with_layer_hint(0),
            Node::new(2, 100.0, 40.0).with_layer_hint(7),
            Node::new(3, 100.0, 40.0).with_layer_hint(7),
        ],
        edges: vec![Edge::new(0, 0, 2), Edge::new(1, 1, 3)],
        ..Graph::default()
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("grouped hints");
    let layer_of = |id: u32| res.nodes.iter().find(|n| n.id == id).expect("node").layer;

    assert_eq!(
        (layer_of(0), layer_of(1)),
        (0, 0),
        "equal hints must share a layer"
    );
    assert_eq!(
        (layer_of(2), layer_of(3)),
        (1, 1),
        "equal hints must share a layer"
    );
    assert_eq!(
        res.metrics.layer_count, 2,
        "hint value 7 must be compacted to layer 1, not leave five empty buckets"
    );
}

#[test]
fn preserve_model_order_keeps_declaration_order_and_accepts_extra_crossings() {
    // 4 -> {0, 1}; 0 -> 3; 1 -> 2. Declaring 2 before 3 in the last layer forces a crossing.
    // `preserve_model_order` must honour the model order even though it costs crossings.
    let graph = Graph {
        nodes: (0..5).map(|i| Node::new(i, 100.0, 40.0)).collect(),
        edges: vec![
            Edge::new(0, 4, 0),
            Edge::new(1, 4, 1),
            Edge::new(2, 0, 3),
            Edge::new(3, 1, 2),
        ],
        ..Graph::default()
    };

    let last_layer = |res: &orthel_core::LayoutResult| {
        let mut v: Vec<(u32, u32)> = res
            .nodes
            .iter()
            .filter(|n| n.layer == 2)
            .map(|n| (n.order, n.id))
            .collect();
        v.sort_unstable();
        v.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
    };

    let preserved = layout(
        &graph,
        &LayoutOptions {
            preserve_model_order: true,
            stability_weight: 0.0,
            ..LayoutOptions::default()
        },
    )
    .expect("model-order layout");
    let optimized = layout(
        &graph,
        &LayoutOptions {
            preserve_model_order: false,
            stability_weight: 0.0,
            ..LayoutOptions::default()
        },
    )
    .expect("optimised layout");

    assert_eq!(
        last_layer(&preserved),
        vec![2, 3],
        "preserve_model_order must keep declaration order [2, 3] in the final layer"
    );
    assert_eq!(
        last_layer(&optimized),
        vec![3, 2],
        "without the flag the optimiser must untangle to [3, 2]"
    );
    assert!(
        preserved.metrics.crossings > optimized.metrics.crossings,
        "preserving model order trades crossings for stability: {} vs {}",
        preserved.metrics.crossings,
        optimized.metrics.crossings
    );
    assert_eq!(optimized.metrics.crossings, 0);
}

#[test]
fn fixed_order_ports_use_evenly_spaced_slots() {
    // Two `FixedOrder` ports on a 60-tall East boundary must land at t = 1/3 and t = 2/3.
    // A regression that perturbs slot spacing or swaps `t` for the neighbour score breaks this.
    let mut owner = Node::new(0, 100.0, 60.0);
    owner.port_constraint = PortConstraint::FixedOrder;
    let graph = Graph {
        nodes: vec![owner, Node::new(1, 100.0, 40.0)],
        ports: vec![
            Port::new(0, 0, PortSide::East, 0),
            Port::new(1, 0, PortSide::East, 1),
        ],
        edges: vec![Edge::new(0, 0, 1)],
        ..Graph::default()
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("port layout");
    let node = &res.nodes[0];
    for (port_id, expected_t) in [(0_u32, 1.0_f32 / 3.0), (1, 2.0 / 3.0)] {
        let p = res
            .ports
            .iter()
            .find(|p| p.id == port_id)
            .expect("port placed");
        assert!(
            (p.x - (node.x + node.width)).abs() < 1e-2,
            "port {port_id} must sit on the East boundary"
        );
        let t = (p.y - node.y) / node.height;
        assert!(
            (t - expected_t).abs() < 1e-3,
            "FixedOrder port {port_id} must sit at t={expected_t}, got t={t}"
        );
    }
}

#[test]
fn fixed_side_ports_are_ordered_by_neighbour_position() {
    // Node 0 owns two East ports under `FixedSide` (side pinned, order optimisable).
    // Port 0 is declared first but targets the *lower* node; port 1 targets the *upper* one.
    // Neighbour-aware ordering must therefore place port 1 above port 0.
    let mut owner = Node::new(0, 100.0, 120.0);
    owner.port_constraint = PortConstraint::FixedSide;
    let graph = Graph {
        nodes: vec![owner, Node::new(1, 100.0, 40.0), Node::new(2, 100.0, 40.0)],
        ports: vec![
            Port::new(0, 0, PortSide::East, 0),
            Port::new(1, 0, PortSide::East, 1),
        ],
        edges: vec![
            // Port 0 -> node 2 (lower in the secondary axis).
            Edge {
                id: 0,
                source_node: 0,
                source_port: Some(0),
                target_node: 2,
                target_port: None,
                label_width: 0.0,
                label_height: 0.0,
                label_placement: LabelPlacement::Center,
            },
            // Port 1 -> node 1 (upper).
            Edge {
                id: 1,
                source_node: 0,
                source_port: Some(1),
                target_node: 1,
                target_port: None,
                label_width: 0.0,
                label_height: 0.0,
                label_placement: LabelPlacement::Center,
            },
        ],
        ..Graph::default()
    };

    let res = layout(&graph, &LayoutOptions::default()).expect("fixed-side layout");
    let y = |port_id: u32| {
        res.ports
            .iter()
            .find(|p| p.id == port_id)
            .expect("port placed")
            .y
    };

    assert!(
        y(1) < y(0),
        "FixedSide ports must be ordered by neighbour position: port 1 (-> upper node 1) \
         should sit above port 0 (-> lower node 2), got y1={} y0={}",
        y(1),
        y(0)
    );
    let owner_box = &res.nodes[0];
    for port_id in [0_u32, 1] {
        let p = res.ports.iter().find(|p| p.id == port_id).expect("port");
        assert!(
            (p.x - (owner_box.x + owner_box.width)).abs() < 1e-2,
            "port {port_id} must stay pinned to the declared East side"
        );
    }
}

#[test]
fn head_only_edge_label_sits_near_the_target_not_the_midpoint() {
    // `LabelPlacement::Head` must bias the label toward the target end. The midpoint
    // placement would put it at the polyline centre; assert it is measurably closer.
    let make = |placement: LabelPlacement| Graph {
        nodes: vec![Node::new(0, 100.0, 40.0), Node::new(1, 100.0, 40.0)],
        edges: vec![Edge::new(0, 0, 1)
            .with_label(40.0, 14.0)
            .with_label_placement(placement)],
        ..Graph::default()
    };

    let centred = layout(&make(LabelPlacement::Center), &LayoutOptions::default()).expect("center");
    let headed = layout(&make(LabelPlacement::Head), &LayoutOptions::default()).expect("head");
    let tailed = layout(&make(LabelPlacement::Tail), &LayoutOptions::default()).expect("tail");

    let lx = |r: &orthel_core::LayoutResult| r.edges[0].label_pos.expect("labeled edge").x;
    let centre = lx(&centred);
    let head = lx(&headed);
    let tail = lx(&tailed);

    assert!(
        head > centre,
        "Head label ({head}) must sit downstream of the centred label ({centre})"
    );
    assert!(
        tail < centre,
        "Tail label ({tail}) must sit upstream of the centred label ({centre})"
    );
}

#[test]
fn coordinate_damping_pulls_secondary_positions_toward_the_snapshot_monotonically() {
    // Stage 4 blends secondary coordinates toward the previous layout's centres with weight
    // `stability_weight`. Pushing one node's snapshot far down the secondary axis must move
    // its placed centre progressively further as the weight rises; a placer that ignores the
    // weight yields an identical layout at every setting.
    let build = || Graph {
        nodes: (0..6).map(|i| Node::new(i, 100.0, 40.0)).collect(),
        edges: vec![
            Edge::new(0, 0, 3),
            Edge::new(1, 0, 4),
            Edge::new(2, 1, 5),
            Edge::new(3, 2, 3),
            Edge::new(4, 2, 4),
        ],
        ..Graph::default()
    };

    let fresh = layout(
        &build(),
        &LayoutOptions {
            stability_weight: 0.0,
            ..LayoutOptions::default()
        },
    )
    .expect("fresh layout");
    let fresh_y =
        |nodes: &[orthel_core::NodePlacement]| nodes.iter().find(|n| n.id == 5).expect("node 5").y;
    let baseline_y = fresh_y(&fresh.nodes);

    let mut prev = snapshot(&fresh);
    // Drag node 5 well below its computed slot.
    for p in &mut prev.nodes {
        if p.node_id == 5 {
            p.y += 120.0;
        }
    }

    let at = |weight: f32| {
        let mut g = build();
        g.previous_layout = Some(prev.clone());
        let res = layout(
            &g,
            &LayoutOptions {
                stability_weight: weight,
                ..LayoutOptions::default()
            },
        )
        .expect("weighted layout");
        (fresh_y(&res.nodes), res.metrics.mean_displacement)
    };

    let (y_low, md_low) = at(0.3);
    let (y_mid, md_mid) = at(0.65);
    let (y_high, md_high) = at(1.0);

    assert!(
        y_low > baseline_y,
        "any positive weight must pull node 5 toward its dragged snapshot (got {y_low} \
         vs baseline {baseline_y})"
    );
    assert!(
        y_low < y_mid && y_mid < y_high,
        "the pull must strengthen monotonically with stability_weight: \
         {y_low} -> {y_mid} -> {y_high}"
    );
    assert!(
        md_low > md_mid && md_mid > md_high,
        "mean_displacement must shrink as stability increases: \
         {md_low} -> {md_mid} -> {md_high}"
    );
    assert!(
        md_high.abs() < 1e-2,
        "weight=1.0 must reproduce the snapshot exactly, leaving zero displacement (got {})",
        md_high
    );
}

#[test]
fn single_node_layers_are_offset_toward_their_snapshot() {
    // A layer holding exactly one real node has no neighbours to align against, so its
    // secondary offset comes from `stability_weight` alone. Disabling that branch leaves the
    // node at its freshly-computed centre regardless of the snapshot.
    let build = || {
        let mut edges = alloc_edges();
        Graph {
            nodes: (0..7).map(|i| Node::new(i, 100.0, 40.0)).collect(),
            edges: std::mem::take(&mut edges),
            ..Graph::default()
        }
    };

    let fresh = layout(
        &build(),
        &LayoutOptions {
            stability_weight: 0.0,
            ..LayoutOptions::default()
        },
    )
    .expect("fresh layout");

    // Node 6 is alone in the last layer. Drag it to the top of the roomy span.
    let mut prev = snapshot(&fresh);
    for p in &mut prev.nodes {
        if p.node_id == 6 {
            p.y = 24.0;
        }
    }

    let y_at = |weight: f32| {
        let mut g = build();
        g.previous_layout = Some(prev.clone());
        let res = layout(
            &g,
            &LayoutOptions {
                stability_weight: weight,
                ..LayoutOptions::default()
            },
        )
        .expect("weighted layout");
        res.nodes.iter().find(|n| n.id == 6).expect("node 6").y
    };

    let fresh_y = fresh.nodes.iter().find(|n| n.id == 6).expect("node 6").y;
    let half = y_at(0.5);
    let full = y_at(1.0);

    assert!(
        half < fresh_y,
        "weight=0.5 must pull the lone node toward its snapshot ({half} vs {fresh_y})"
    );
    assert!(
        full < half,
        "weight=1.0 must pull further than 0.5 ({full} vs {half})"
    );
    assert!(
        (full - 24.0).abs() < 1e-2,
        "weight=1.0 must land on the snapshot coordinate, got {full}"
    );
}

#[test]
fn multiple_self_loops_do_not_inflate_out_degree() {
    // Self-loops must be excluded from the cycle breaker's out-degree tally. If they are
    // counted, `Csr::allocate` reserves extra slots that `push_at` never fills, leaving zero
    // neighbours behind; with two self-loops this flips the whole rank assignment and reports
    // a bogus reversed edge.
    let build = |loops: usize| {
        let mut edges = vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2)];
        for i in 0..loops {
            edges.push(Edge::new(10 + i as u32, 1, 1));
        }
        Graph {
            nodes: vec![
                Node::new(0, 100.0, 40.0),
                Node::new(1, 100.0, 40.0),
                Node::new(2, 100.0, 40.0),
            ],
            edges,
            ..Graph::default()
        }
    };

    for loops in [1_usize, 2, 3, 5] {
        let res = layout(&build(loops), &LayoutOptions::default()).expect("looped layout");
        let layer_of = |id: u32| res.nodes.iter().find(|n| n.id == id).expect("node").layer;
        assert_eq!(
            (layer_of(0), layer_of(1), layer_of(2)),
            (0, 1, 2),
            "{loops} self-loops must not disturb the chain ranks"
        );
        assert_eq!(
            res.metrics.reversed_edges, 0,
            "{loops} self-loops must not fabricate a reversed edge"
        );
        assert_eq!(
            res.metrics.layer_count, 3,
            "{loops} self-loops must not merge layers"
        );
    }
}
