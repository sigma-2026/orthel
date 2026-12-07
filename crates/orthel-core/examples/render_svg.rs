//! Visual debugging & regression gallery renderer for `orthel-core`.
//!
//! Renders original clean-room benchmark scenarios directly to standalone SVG files
//! with zero external dependencies.
//!
//! Run with: `cargo run -p orthel-core --example render_svg -- [output_dir]`

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use orthel_core::{
    layout, Direction, Edge, Graph, LayoutOptions, LayoutResult, Node, Port, PortSide,
};

fn render_result_svg(title: &str, labels: &[&str], res: &LayoutResult) -> String {
    let w = res.width.max(240.0);
    let h = res.height.max(160.0);
    let mut svg = String::with_capacity(4096);

    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.1}" height="{h:.1}" viewBox="0 0 {w:.1} {h:.1}">"#
    );
    let _ = writeln!(
        svg,
        r##"  <defs>
    <marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 10 5 L 0 9 z" fill="#64748b"/>
    </marker>
  </defs>
  <rect width="100%" height="100%" fill="#0f172a"/>
  <text x="12" y="18" fill="#94a3b8" font-family="ui-monospace, monospace" font-size="11">{title} — {nodes} nodes, {edges} edges, crossings={crossings}</text>"##,
        nodes = res.nodes.len(),
        edges = res.edges.len(),
        crossings = res.metrics.crossings,
    );

    for g in &res.groups {
        let _ = writeln!(
            svg,
            r##"  <rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="10" fill="#1e293b" fill-opacity="0.45" stroke="#38bdf8" stroke-dasharray="5 4" stroke-width="1.2"/>"##,
            g.x, g.y, g.width, g.height
        );
    }

    for e in &res.edges {
        if e.points.len() < 2 {
            continue;
        }
        let mut pts = String::new();
        for (i, p) in e.points.iter().enumerate() {
            if i > 0 {
                pts.push(' ');
            }
            let _ = write!(pts, "{:.1},{:.1}", p.x, p.y);
        }
        let stroke = if e.was_reversed { "#f59e0b" } else { "#94a3b8" };
        let _ = writeln!(
            svg,
            r#"  <polyline points="{pts}" fill="none" stroke="{stroke}" stroke-width="1.8" stroke-linejoin="round" marker-end="url(#arrow)"/>"#
        );
    }

    for (idx, n) in res.nodes.iter().enumerate() {
        let label = labels.get(idx).copied().unwrap_or("Node");
        let cx = n.x + n.width * 0.5;
        let cy = n.y + n.height * 0.5 + 4.0;
        let _ = writeln!(
            svg,
            r##"  <rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="8" fill="#1e293b" stroke="#38bdf8" stroke-width="1.5"/>"##,
            n.x, n.y, n.width, n.height
        );
        let _ = writeln!(
            svg,
            r##"  <text x="{cx:.1}" y="{cy:.1}" text-anchor="middle" fill="#f8fafc" font-family="system-ui, sans-serif" font-size="12">{label}</text>"##
        );
    }

    for p in &res.ports {
        let _ = writeln!(
            svg,
            r##"  <circle cx="{:.1}" cy="{:.1}" r="3.5" fill="#38bdf8" stroke="#0f172a" stroke-width="1.2"/>"##,
            p.x, p.y
        );
    }

    svg.push_str("</svg>\n");
    svg
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("target/svg-gallery"), PathBuf::from);
    fs::create_dir_all(&out_dir).expect("create svg gallery directory");

    // Scenario 1: AI Agent Workflow with Long-Edge Bypass & Retry Cycle
    let mut n1 = Node::new(1, 136.0, 48.0);
    n1.group_id = Some(1);
    let mut n2 = Node::new(2, 136.0, 48.0);
    n2.group_id = Some(1);
    let agent_graph = Graph {
        nodes: vec![
            Node::new(0, 128.0, 48.0),
            n1,
            n2,
            Node::new(3, 136.0, 48.0),
            Node::new(4, 128.0, 48.0),
        ],
        ports: vec![
            Port::new(0, 0, PortSide::East, 0),
            Port::new(1, 1, PortSide::West, 0),
            Port::new(2, 2, PortSide::West, 0),
        ],
        edges: vec![
            Edge::with_ports(0, 0, 0, 1, 1),
            Edge::with_ports(1, 0, 0, 2, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 2, 3),
            Edge::new(4, 3, 4),
            Edge::new(5, 0, 4), // Long bypass edge
            Edge::new(6, 3, 1), // Retry feedback cycle
        ],
        ..Graph::default()
    };
    let agent_res = layout(&agent_graph, &LayoutOptions::default()).expect("agent layout");
    let agent_svg = render_result_svg(
        "AI Agent Workflow (LR)",
        &["Prompt", "Planner", "Retriever", "Evaluator", "Output"],
        &agent_res,
    );
    fs::write(out_dir.join("01-ai-agent-workflow.svg"), agent_svg).expect("write svg");

    // Scenario 2: Top-Down Microservices Multi-Component Architecture
    let services_graph = Graph {
        nodes: vec![
            Node::new(10, 140.0, 44.0),
            Node::new(11, 140.0, 44.0),
            Node::new(12, 140.0, 44.0),
            Node::new(13, 140.0, 44.0),
            Node::new(20, 130.0, 44.0),
            Node::new(21, 130.0, 44.0),
        ],
        ports: vec![],
        edges: vec![
            Edge::new(0, 0, 1),
            Edge::new(1, 0, 2),
            Edge::new(2, 1, 3),
            Edge::new(3, 2, 3),
            Edge::new(4, 4, 5),
            Edge::new(5, 5, 5), // Self-loop
        ],
        ..Graph::default()
    };
    let svc_res = layout(
        &services_graph,
        &LayoutOptions {
            direction: Direction::Down,
            ..LayoutOptions::default()
        },
    )
    .expect("services layout");
    let svc_svg = render_result_svg(
        "Multi-Component Services (TB)",
        &["Gateway", "Auth", "Billing", "Postgres", "Cron", "Worker"],
        &svc_res,
    );
    fs::write(out_dir.join("02-multi-component-services.svg"), svc_svg).expect("write svg");

    println!("[render_svg] Wrote gallery SVGs to {}", out_dir.display());
}
