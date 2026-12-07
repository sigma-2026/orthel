//! Native Rust example: running `orthel-core` directly without WASM and composing
//! a custom stage on [`LayoutPipeline`].
//!
//! Run with: `cargo run -p orthel-core --example custom_pipeline`

use orthel_core::pipeline::{CompactAlignedPlacer, LayoutPipeline};
use orthel_core::{layout, Direction, Edge, Graph, LayoutOptions, Node, Port, PortSide};

fn main() {
    let graph = Graph {
        nodes: vec![
            Node::new(1, 140.0, 48.0),
            Node::new(2, 160.0, 56.0),
            Node::new(3, 160.0, 56.0),
            Node::new(4, 140.0, 48.0),
        ],
        ports: vec![
            Port::new(10, 0, PortSide::East, 0),
            Port::new(11, 1, PortSide::West, 0),
            Port::new(12, 2, PortSide::West, 0),
        ],
        edges: vec![
            Edge::with_ports(0, 0, 0, 1, 1),
            Edge::with_ports(1, 0, 0, 2, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 2, 3),
            Edge::new(4, 0, 3), // Long bypass edge routed through dummy corridor
        ],
        ..Graph::default()
    };

    let options = LayoutOptions {
        direction: Direction::Right,
        ..LayoutOptions::default()
    };

    // 1. Standard pipeline (Brandes-Kopf balanced placement + Left-Edge channel router)
    let standard = layout(&graph, &options).expect("standard layout failed");
    println!(
        "[BrandesKopfPlacer]   canvas={:.1}x{:.1} layers={} crossings={}",
        standard.width, standard.height, standard.metrics.layer_count, standard.metrics.crossings
    );

    // 2. Swapping Stage 4 with CompactAlignedPlacer (zero vtable overhead via static dispatch)
    let compact_pipeline =
        LayoutPipeline::standard().with_coordinate_assigner(CompactAlignedPlacer);
    let compact = compact_pipeline
        .run(&graph, &options)
        .expect("compact layout failed");
    println!(
        "[CompactAlignedPlacer] canvas={:.1}x{:.1} layers={} crossings={}",
        compact.width, compact.height, compact.metrics.layer_count, compact.metrics.crossings
    );
}
