//! Constraint-aware port anchor placement along node boundaries.
//!
//! Implements all four [`PortConstraint`] modes:
//! - `Free`: infers the optimal side facing connected neighbors (when `PortSide::Auto`) and
//!   orders slots by neighbor center coordinate to minimize local crossings.
//! - `FixedSide`: preserves the declared side and optimizes slot ordering by neighbor coordinate.
//! - `FixedOrder`: preserves both side and explicit `(port.order, port.id)` ordering.
//! - `FixedPosition`: preserves exact `(node.x + port.offset_x, node.y + port.offset_y)`.

use alloc::vec;
use alloc::vec::Vec;

use crate::index::sort::sort_by;
use crate::model::{Direction, Graph, NodePlacement, PortConstraint, PortPlacement, PortSide};

/// Resolve boundary sides and compute world anchor coordinates for every port.
pub(crate) fn place_ports(
    graph: &Graph,
    placed_nodes: &[NodePlacement],
    direction: Direction,
) -> Vec<PortPlacement> {
    let port_count = graph.ports.len();
    if port_count == 0 {
        return Vec::new();
    }

    // Collect connected neighbor centers per port for `Free` and `FixedSide` optimization.
    let neighbor_centers = compute_port_neighbor_centers(graph, placed_nodes);

    let mut side_buckets: Vec<Vec<usize>> = vec![Vec::new(); graph.nodes.len() * 5];
    let mut resolved_sides = vec![PortSide::Auto; port_count];

    for (idx, port) in graph.ports.iter().enumerate() {
        let node_model = &graph.nodes[port.node_index as usize];
        let owner = &placed_nodes[port.node_index as usize];
        let side = resolve_port_side(
            port.side,
            node_model.port_constraint,
            owner,
            neighbor_centers[idx],
            direction,
        );
        resolved_sides[idx] = side;
        side_buckets[(port.node_index as usize) * 5 + (side as usize)].push(idx);
    }

    // Sort each `(node, side)` bucket according to the owning node's `PortConstraint`.
    let mut result = vec![
        PortPlacement {
            id: 0,
            node_index: 0,
            side: PortSide::Auto,
            x: 0.0,
            y: 0.0,
        };
        port_count
    ];

    for (key, mut bucket) in side_buckets.into_iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let node_idx = key / 5;
        let side = PortSide::from_u8((key % 5) as u8).unwrap_or(PortSide::Auto);
        let node_model = &graph.nodes[node_idx];
        let np = &placed_nodes[node_idx];
        let constraint = node_model.port_constraint;

        match constraint {
            PortConstraint::Free | PortConstraint::FixedSide => {
                sort_by(&mut bucket, |&a, &b| {
                    let ca = target_axis_score(side, neighbor_centers[a], graph.ports[a].order);
                    let cb = target_axis_score(side, neighbor_centers[b], graph.ports[b].order);
                    ca.total_cmp(&cb)
                        .then_with(|| graph.ports[a].order.cmp(&graph.ports[b].order))
                        .then_with(|| graph.ports[a].id.cmp(&graph.ports[b].id))
                });
            }
            PortConstraint::FixedOrder | PortConstraint::FixedPosition => {
                sort_by(&mut bucket, |&a, &b| {
                    graph.ports[a]
                        .order
                        .cmp(&graph.ports[b].order)
                        .then_with(|| graph.ports[a].id.cmp(&graph.ports[b].id))
                });
            }
        }

        let count = bucket.len() as f32;
        for (slot, &port_idx) in bucket.iter().enumerate() {
            let port = &graph.ports[port_idx];
            let resolved = resolved_sides[port_idx];
            let t = ((slot as f32) + 1.0) / (count + 1.0);

            let (x, y) = if constraint == PortConstraint::FixedPosition {
                (np.x + port.offset_x, np.y + port.offset_y)
            } else {
                boundary_point(np, resolved, t)
            };

            result[port_idx] = PortPlacement {
                id: port.id,
                node_index: port.node_index,
                side: resolved,
                x,
                y,
            };
        }
    }

    result
}

/// Compute average `(cx, cy)` of remote endpoint nodes connected to each port.
fn compute_port_neighbor_centers(
    graph: &Graph,
    placed_nodes: &[NodePlacement],
) -> Vec<Option<(f32, f32)>> {
    let mut sum_x = vec![0.0_f32; graph.ports.len()];
    let mut sum_y = vec![0.0_f32; graph.ports.len()];
    let mut counts = vec![0_u32; graph.ports.len()];

    for edge in &graph.edges {
        let src_node = &placed_nodes[edge.source_node as usize];
        let tgt_node = &placed_nodes[edge.target_node as usize];
        let src_c = (
            src_node.x + src_node.width * 0.5,
            src_node.y + src_node.height * 0.5,
        );
        let tgt_c = (
            tgt_node.x + tgt_node.width * 0.5,
            tgt_node.y + tgt_node.height * 0.5,
        );

        if let Some(sp) = edge.source_port {
            let idx = sp as usize;
            sum_x[idx] += tgt_c.0;
            sum_y[idx] += tgt_c.1;
            counts[idx] += 1;
        }
        if let Some(tp) = edge.target_port {
            let idx = tp as usize;
            sum_x[idx] += src_c.0;
            sum_y[idx] += src_c.1;
            counts[idx] += 1;
        }
    }

    counts
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            if c == 0 {
                None
            } else {
                Some((sum_x[i] / (c as f32), sum_y[i] / (c as f32)))
            }
        })
        .collect()
}

fn resolve_port_side(
    declared: PortSide,
    constraint: PortConstraint,
    owner: &NodePlacement,
    neighbor_center: Option<(f32, f32)>,
    direction: Direction,
) -> PortSide {
    if declared != PortSide::Auto && constraint != PortConstraint::Free {
        return declared;
    }

    // For Free ports or Auto side, infer the side facing connected neighbors if available.
    if let Some((nx, ny)) = neighbor_center {
        let ox = owner.x + owner.width * 0.5;
        let oy = owner.y + owner.height * 0.5;
        let dx = nx - ox;
        let dy = ny - oy;
        if direction.is_horizontal() {
            return if dx >= 0.0 {
                PortSide::East
            } else {
                PortSide::West
            };
        }
        return if dy >= 0.0 {
            PortSide::South
        } else {
            PortSide::North
        };
    }

    if declared != PortSide::Auto {
        return declared;
    }

    match direction {
        Direction::Right => PortSide::East,
        Direction::Left => PortSide::West,
        Direction::Down => PortSide::South,
        Direction::Up => PortSide::North,
    }
}

fn target_axis_score(
    side: PortSide,
    neighbor_center: Option<(f32, f32)>,
    fallback_order: u32,
) -> f32 {
    match neighbor_center {
        Some((nx, ny)) => match side {
            PortSide::North | PortSide::South => nx,
            PortSide::East | PortSide::West | PortSide::Auto => ny,
        },
        None => fallback_order as f32,
    }
}

#[inline]
fn boundary_point(np: &NodePlacement, side: PortSide, t: f32) -> (f32, f32) {
    match side {
        PortSide::North => (np.x + np.width * t, np.y),
        PortSide::South => (np.x + np.width * t, np.y + np.height),
        PortSide::East => (np.x + np.width, np.y + np.height * t),
        PortSide::West | PortSide::Auto => (np.x, np.y + np.height * t),
    }
}
