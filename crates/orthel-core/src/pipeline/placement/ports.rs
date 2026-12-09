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

use crate::index::sort::sort_usize_by;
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

    let nbr = compute_port_neighbor_centers(graph, placed_nodes);
    let nbr_center = |idx: usize| -> Option<(f32, f32)> {
        (nbr[idx][2] > 0.0).then_some((nbr[idx][0], nbr[idx][1]))
    };

    let mut side_buckets: Vec<Vec<usize>> = vec![Vec::new(); graph.nodes.len() * 5];

    for (idx, port) in graph.ports.iter().enumerate() {
        let node_model = &graph.nodes[port.node_index as usize];
        let owner = &placed_nodes[port.node_index as usize];
        let side = resolve_port_side(
            port.side,
            node_model.port_constraint,
            owner,
            nbr_center(idx),
            direction,
        );
        side_buckets[(port.node_index as usize) * 5 + (side as usize)].push(idx);
    }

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

    for (key, bucket) in side_buckets.iter_mut().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let node_idx = key / 5;
        let side = PortSide::from_u8((key % 5) as u8).unwrap_or(PortSide::Auto);
        let node_model = &graph.nodes[node_idx];
        let np = &placed_nodes[node_idx];
        let constraint = node_model.port_constraint;

        let by_score = matches!(constraint, PortConstraint::Free | PortConstraint::FixedSide);
        sort_usize_by(bucket, &mut |a, b| {
            let ord = if by_score {
                let ca = target_axis_score(side, nbr_center(a), graph.ports[a].order);
                let cb = target_axis_score(side, nbr_center(b), graph.ports[b].order);
                crate::geom::math::cmp_f32(ca, cb)
            } else {
                core::cmp::Ordering::Equal
            };
            ord.then_with(|| graph.ports[a].order.cmp(&graph.ports[b].order))
                .then_with(|| graph.ports[a].id.cmp(&graph.ports[b].id))
        });

        let count = bucket.len() as f32;
        for (slot, &port_idx) in bucket.iter().enumerate() {
            let port = &graph.ports[port_idx];
            let t = ((slot as f32) + 1.0) / (count + 1.0);

            let (x, y) = if constraint == PortConstraint::FixedPosition {
                (np.x + port.offset_x, np.y + port.offset_y)
            } else if constraint == PortConstraint::FixedRatio {
                let raw_ratio = if matches!(side, PortSide::East | PortSide::West) {
                    if port.offset_y != 0.0 || port.offset_x == 0.0 || port.offset_x >= 1.0 {
                        port.offset_y
                    } else {
                        port.offset_x
                    }
                } else {
                    port.offset_x
                };
                boundary_point(np, side, crate::geom::math::clamp_f32(raw_ratio, 0.0, 1.0))
            } else {
                boundary_point(np, side, t)
            };

            result[port_idx] = PortPlacement {
                id: port.id,
                node_index: port.node_index,
                side,
                x,
                y,
            };
        }
    }

    result
}

/// Compute average `(cx, cy, count)` of remote endpoint nodes connected to each port.
fn compute_port_neighbor_centers(graph: &Graph, placed_nodes: &[NodePlacement]) -> Vec<[f32; 3]> {
    let mut acc = vec![[0.0_f32; 3]; graph.ports.len()];
    for edge in &graph.edges {
        for (p_opt, other_idx) in [
            (edge.source_port, edge.target_node),
            (edge.target_port, edge.source_node),
        ] {
            if let Some(pid) = p_opt {
                let a = &mut acc[pid as usize];
                let other = &placed_nodes[other_idx as usize];
                a[0] += other.x + other.width * 0.5;
                a[1] += other.y + other.height * 0.5;
                a[2] += 1.0;
            }
        }
    }
    for a in &mut acc {
        if a[2] > 0.0 {
            a[0] /= a[2];
            a[1] /= a[2];
        }
    }
    acc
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

    crate::pipeline::routing::geometry::default_source_side(direction, false)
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

#[inline(never)]
pub(crate) fn boundary_point(np: &NodePlacement, side: PortSide, t: f32) -> (f32, f32) {
    match side {
        PortSide::North => (np.x + np.width * t, np.y),
        PortSide::South => (np.x + np.width * t, np.y + np.height),
        PortSide::East => (np.x + np.width, np.y + np.height * t),
        PortSide::West | PortSide::Auto => (np.x, np.y + np.height * t),
    }
}
