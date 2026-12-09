//! Structural and numeric precondition validation for [`Graph`] and [`LayoutOptions`].
//!
//! # Invariant Guarantee
//! Once [`validate`] succeeds, every pipeline stage may assume:
//! - All spacing, padding, node dimensions, edge label sizes, and port offsets are finite and in range.
//! - Every `port.node_index` is a valid index into `graph.nodes`.
//! - Every `edge.source_node` and `edge.target_node` is a valid index into `graph.nodes`.
//! - Every `edge.source_port` and `edge.target_port` exists and belongs to its endpoint node.
//! - Group `parent_group` hierarchy links form a forest (acyclic).

use crate::error::OrthelError;
use crate::geom::math::abs_f32;
use crate::model::options::MAX_CROSSING_SWEEPS;
use crate::model::{Graph, LayoutOptions};

/// Upper bound on finite coordinates, spacings, and dimensions to prevent float overflow/NaN.
const MAX_COORD_EXTENT: f32 = 1.0e6;
/// Upper bound on explicit `Node::layer_hint` values to prevent OOM layer-bucket allocation.
const MAX_LAYER_HINT: u32 = 4_096;

/// Validate `graph` and `options` before entering the layout pipeline.
pub(crate) fn validate(graph: &Graph, options: &LayoutOptions) -> Result<(), OrthelError> {
    validate_options(options)?;
    validate_nodes(graph)?;
    validate_ports(graph)?;
    validate_edges(graph)?;
    validate_groups(graph)?;
    validate_previous_layout(graph)?;
    Ok(())
}

fn is_non_negative_finite(v: f32) -> bool {
    v.is_finite() && (0.0..=MAX_COORD_EXTENT).contains(&v)
}

fn validate_options(options: &LayoutOptions) -> Result<(), OrthelError> {
    let vals = [
        options.node_spacing,
        options.layer_spacing,
        options.edge_spacing,
        options.padding,
        options.group_padding,
        options.group_padding_top,
        options.aspect_ratio,
    ];
    for v in vals {
        if !is_non_negative_finite(v) {
            return Err(OrthelError::InvalidOptions);
        }
    }
    if !options.stability_weight.is_finite()
        || !(0.0..=1.0).contains(&options.stability_weight)
        || options.crossing_sweeps > MAX_CROSSING_SWEEPS
    {
        return Err(OrthelError::InvalidOptions);
    }
    Ok(())
}

fn validate_nodes(graph: &Graph) -> Result<(), OrthelError> {
    for (idx, node) in graph.nodes.iter().enumerate() {
        if !is_non_negative_finite(node.width) || !is_non_negative_finite(node.height) {
            return Err(OrthelError::InvalidNodeDimensions { node_index: idx });
        }
        if node.layer_hint.is_some_and(|h| h > MAX_LAYER_HINT) {
            return Err(OrthelError::InvalidOptions);
        }
    }
    Ok(())
}

fn validate_ports(graph: &Graph) -> Result<(), OrthelError> {
    let node_count = graph.nodes.len();
    for (idx, port) in graph.ports.iter().enumerate() {
        if (port.node_index as usize) >= node_count {
            return Err(OrthelError::InvalidPortOwner {
                port_index: idx,
                node_id: port.node_index,
            });
        }
        if !port.offset_x.is_finite()
            || !port.offset_y.is_finite()
            || abs_f32(port.offset_x) > MAX_COORD_EXTENT
            || abs_f32(port.offset_y) > MAX_COORD_EXTENT
        {
            return Err(OrthelError::InvalidPortOffset { port_index: idx });
        }
    }
    Ok(())
}

fn validate_edges(graph: &Graph) -> Result<(), OrthelError> {
    let node_count = graph.nodes.len();
    let port_count = graph.ports.len();

    for (idx, edge) in graph.edges.iter().enumerate() {
        if (edge.source_node as usize) >= node_count {
            return Err(OrthelError::InvalidEdgeEndpoint {
                edge_index: idx,
                node_id: edge.source_node,
            });
        }
        if (edge.target_node as usize) >= node_count {
            return Err(OrthelError::InvalidEdgeEndpoint {
                edge_index: idx,
                node_id: edge.target_node,
            });
        }
        if let Some(sp) = edge.source_port {
            let sp_idx = sp as usize;
            if sp_idx >= port_count || graph.ports[sp_idx].node_index != edge.source_node {
                return Err(OrthelError::InvalidEdgePort {
                    edge_index: idx,
                    port_id: sp,
                });
            }
        }
        if let Some(tp) = edge.target_port {
            let tp_idx = tp as usize;
            if tp_idx >= port_count || graph.ports[tp_idx].node_index != edge.target_node {
                return Err(OrthelError::InvalidEdgePort {
                    edge_index: idx,
                    port_id: tp,
                });
            }
        }
        if !is_non_negative_finite(edge.label_width) || !is_non_negative_finite(edge.label_height) {
            return Err(OrthelError::InvalidEdgeLabel { edge_index: idx });
        }
    }
    Ok(())
}

fn validate_groups(graph: &Graph) -> Result<(), OrthelError> {
    let limit = graph.groups.len() + 1;
    for g in &graph.groups {
        let mut cur = g.id;
        let mut steps = 0;
        while let Some(next) = crate::pipeline::placement::groups::parent_of(&graph.groups, cur) {
            steps += 1;
            if next == g.id || steps > limit {
                return Err(OrthelError::InvalidGroupHierarchy { group_id: g.id });
            }
            cur = next;
        }
    }
    Ok(())
}

fn validate_previous_layout(graph: &Graph) -> Result<(), OrthelError> {
    const MAX_PREV_COORD: f32 = MAX_COORD_EXTENT * 16.0;
    const MAX_PREV_LAYER: u32 = MAX_LAYER_HINT * 4;
    if let Some(prev) = &graph.previous_layout {
        for p in &prev.nodes {
            if !p.x.is_finite()
                || !p.y.is_finite()
                || abs_f32(p.x) > MAX_PREV_COORD
                || abs_f32(p.y) > MAX_PREV_COORD
                || p.layer > MAX_PREV_LAYER
            {
                return Err(OrthelError::InvalidOptions);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::model::{Edge, Group, Node, Port, PortSide};

    #[test]
    fn rejects_invalid_options() {
        let g = Graph::default();
        let bad = LayoutOptions {
            stability_weight: 1.5,
            ..LayoutOptions::default()
        };
        assert_eq!(validate(&g, &bad), Err(OrthelError::InvalidOptions));

        let bad_spacing = LayoutOptions {
            node_spacing: -1.0,
            ..LayoutOptions::default()
        };
        assert_eq!(validate(&g, &bad_spacing), Err(OrthelError::InvalidOptions));

        let dos_sweeps = LayoutOptions {
            crossing_sweeps: 1_000_000,
            ..LayoutOptions::default()
        };
        assert_eq!(validate(&g, &dos_sweeps), Err(OrthelError::InvalidOptions));

        let max_valid_sweeps = LayoutOptions {
            crossing_sweeps: MAX_CROSSING_SWEEPS,
            ..LayoutOptions::default()
        };
        assert_eq!(validate(&g, &max_valid_sweeps), Ok(()));

        let dos_hint = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0).with_layer_hint(1_000_000)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&dos_hint, &LayoutOptions::default()),
            Err(OrthelError::InvalidOptions)
        );
    }

    #[test]
    fn rejects_bad_node_dimensions() {
        let g = Graph {
            nodes: vec![Node::new(0, f32::NAN, 40.0)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&g, &LayoutOptions::default()),
            Err(OrthelError::InvalidNodeDimensions { node_index: 0 })
        );
    }

    #[test]
    fn rejects_invalid_port_owner_and_mismatched_edge_port() {
        let g_owner = Graph {
            nodes: vec![Node::new(0, 100.0, 40.0)],
            ports: vec![Port::new(0, 99, PortSide::East, 0)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&g_owner, &LayoutOptions::default()),
            Err(OrthelError::InvalidPortOwner {
                port_index: 0,
                node_id: 99,
            })
        );

        let g_edge_port = Graph {
            nodes: vec![Node::new(0, 100.0, 40.0), Node::new(1, 100.0, 40.0)],
            ports: vec![Port::new(0, 1, PortSide::West, 0)],
            edges: vec![Edge::with_ports(0, 0, 0, 1, 0)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&g_edge_port, &LayoutOptions::default()),
            Err(OrthelError::InvalidEdgePort {
                edge_index: 0,
                port_id: 0,
            })
        );
    }

    #[test]
    fn rejects_cyclic_group_hierarchy_and_bad_edge_label() {
        let cyclic = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0).with_group(1)],
            groups: vec![Group::with_parent(1, 2), Group::with_parent(2, 1)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&cyclic, &LayoutOptions::default()),
            Err(OrthelError::InvalidGroupHierarchy { group_id: 1 })
        );

        let bad_label = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0), Node::new(1, 80.0, 40.0)],
            edges: vec![Edge::new(0, 0, 1).with_label(-5.0, 16.0)],
            ..Graph::default()
        };
        assert_eq!(
            validate(&bad_label, &LayoutOptions::default()),
            Err(OrthelError::InvalidEdgeLabel { edge_index: 0 })
        );
    }
}
