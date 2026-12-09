//! `OTHL` v1 request encoder and decoder (`(Graph, LayoutOptions)` <-> bytes).

use alloc::vec::Vec;
use orthel_core::{
    Direction, Edge, Graph, Group, LabelPlacement, LayeringStrategy, LayoutAlgorithm,
    LayoutOptions, Node, PlacementStrategy, Port, PortConstraint, PortSide, PreviousLayout,
    PreviousNodePos,
};

use crate::cursor::{ByteReader, ByteWriter};
use crate::error::AbiError;
use crate::spec::{
    ABI_VERSION, FLAG_ALGO_FORCE, FLAG_ALGO_TREE, FLAG_COMPACT_PLACEMENT, FLAG_HAS_EDGE_LABELS,
    FLAG_HAS_EDGE_LABEL_PLACEMENTS, FLAG_HAS_EXT_OPTIONS, FLAG_HAS_GROUPS,
    FLAG_LONGEST_PATH_LAYERING, FLAG_PRESERVE_MODEL_ORDER, MAGIC, NONE_U32, REQ_EDGE_BYTES,
    REQ_EDGE_LABEL_BYTES, REQ_EDGE_LABEL_PLACEMENT_BYTES, REQ_EXT_OPTIONS_BYTES, REQ_GROUP_BYTES,
    REQ_HEADER_BYTES, REQ_NODE_BYTES, REQ_OPTIONS_BYTES, REQ_PORT_BYTES, REQ_PREV_NODE_BYTES,
};

/// Encode a `(Graph, LayoutOptions)` request into an `OTHL` v1 byte buffer.
#[must_use]
pub fn encode_request(graph: &Graph, options: &LayoutOptions) -> Vec<u8> {
    let prev_nodes = graph
        .previous_layout
        .as_ref()
        .map_or(&[][..], |p| p.nodes.as_slice());

    let has_groups = !graph.groups.is_empty();
    let has_edge_labels = graph
        .edges
        .iter()
        .any(|e| e.label_width != 0.0 || e.label_height != 0.0);
    let has_ext_options = options.group_padding_top != 0.0 || options.aspect_ratio != 0.0;
    let has_label_placements = graph
        .edges
        .iter()
        .any(|e| e.label_placement != LabelPlacement::Center);

    let capacity = REQ_HEADER_BYTES
        + REQ_OPTIONS_BYTES
        + graph.nodes.len() * REQ_NODE_BYTES
        + graph.ports.len() * REQ_PORT_BYTES
        + graph.edges.len() * REQ_EDGE_BYTES
        + prev_nodes.len() * REQ_PREV_NODE_BYTES
        + if has_groups {
            4 + graph.groups.len() * REQ_GROUP_BYTES
        } else {
            0
        }
        + if has_edge_labels {
            graph.edges.len() * REQ_EDGE_LABEL_BYTES
        } else {
            0
        }
        + if has_ext_options {
            REQ_EXT_OPTIONS_BYTES
        } else {
            0
        }
        + if has_label_placements {
            graph.edges.len() * REQ_EDGE_LABEL_PLACEMENT_BYTES
        } else {
            0
        };
    let mut w = ByteWriter::with_capacity(capacity);

    // Header (24 bytes)
    w.write_bytes(&MAGIC);
    w.write_u32(ABI_VERSION);
    w.write_u32(graph.nodes.len() as u32);
    w.write_u32(graph.ports.len() as u32);
    w.write_u32(graph.edges.len() as u32);
    w.write_u32(prev_nodes.len() as u32);

    // Options (36 bytes)
    w.write_u32(u32::from(options.direction as u8));
    w.write_f32(options.node_spacing);
    w.write_f32(options.layer_spacing);
    w.write_f32(options.edge_spacing);
    w.write_f32(options.padding);
    w.write_f32(options.group_padding);
    w.write_f32(options.stability_weight);
    w.write_u32(options.crossing_sweeps);
    let mut flags = match options.placement_strategy {
        PlacementStrategy::Balanced => 0,
        PlacementStrategy::Compact => FLAG_COMPACT_PLACEMENT,
    };
    if options.layering_strategy == LayeringStrategy::LongestPath {
        flags |= FLAG_LONGEST_PATH_LAYERING;
    }
    match options.algorithm {
        LayoutAlgorithm::Layered => {}
        LayoutAlgorithm::Tree => flags |= FLAG_ALGO_TREE,
        LayoutAlgorithm::Force => flags |= FLAG_ALGO_FORCE,
    }
    if has_groups {
        flags |= FLAG_HAS_GROUPS;
    }
    if has_edge_labels {
        flags |= FLAG_HAS_EDGE_LABELS;
    }
    if has_ext_options {
        flags |= FLAG_HAS_EXT_OPTIONS;
    }
    if options.preserve_model_order {
        flags |= FLAG_PRESERVE_MODEL_ORDER;
    }
    if has_label_placements {
        flags |= FLAG_HAS_EDGE_LABEL_PLACEMENTS;
    }
    w.write_u32(flags);

    // Nodes (24 bytes each)
    for node in &graph.nodes {
        w.write_u32(node.id);
        w.write_f32(node.width);
        w.write_f32(node.height);
        w.write_u32(node.group_id.unwrap_or(NONE_U32));
        w.write_u32(u32::from(node.port_constraint as u8));
        w.write_u32(node.layer_hint.unwrap_or(NONE_U32));
    }

    // Ports (24 bytes each)
    for port in &graph.ports {
        w.write_u32(port.id);
        w.write_u32(port.node_index);
        w.write_u32(u32::from(port.side as u8));
        w.write_u32(port.order);
        w.write_f32(port.offset_x);
        w.write_f32(port.offset_y);
    }

    // Edges (20 bytes each)
    for edge in &graph.edges {
        w.write_u32(edge.id);
        w.write_u32(edge.source_node);
        w.write_u32(edge.source_port.unwrap_or(NONE_U32));
        w.write_u32(edge.target_node);
        w.write_u32(edge.target_port.unwrap_or(NONE_U32));
    }

    // PreviousLayout hints (20 bytes each)
    for prev in prev_nodes {
        w.write_u32(prev.node_id);
        w.write_f32(prev.x);
        w.write_f32(prev.y);
        w.write_u32(prev.layer);
        w.write_u32(prev.order);
    }

    // Optional compound group hierarchy section (FLAG_HAS_GROUPS)
    if has_groups {
        w.write_u32(graph.groups.len() as u32);
        for g in &graph.groups {
            w.write_u32(g.id);
            w.write_u32(g.parent_group.unwrap_or(NONE_U32));
        }
    }

    // Optional edge label dimensions section (FLAG_HAS_EDGE_LABELS)
    if has_edge_labels {
        for edge in &graph.edges {
            w.write_f32(edge.label_width);
            w.write_f32(edge.label_height);
        }
    }

    // Optional extended options section (FLAG_HAS_EXT_OPTIONS)
    if has_ext_options {
        w.write_f32(options.group_padding_top);
        w.write_f32(options.aspect_ratio);
    }

    // Optional edge label placements section (FLAG_HAS_EDGE_LABEL_PLACEMENTS)
    if has_label_placements {
        for edge in &graph.edges {
            w.write_u32(u32::from(edge.label_placement as u8));
        }
    }

    w.into_vec()
}

/// Decode an `OTHL` v1 byte buffer into `(Graph, LayoutOptions)`.
///
/// # Errors
/// Returns [`AbiError`] if the buffer is truncated, has an invalid header,
/// or contains an unrecognized enum discriminant.
pub fn decode_request(bytes: &[u8]) -> Result<(Graph, LayoutOptions), AbiError> {
    let mut r = ByteReader::new(bytes);

    if r.read_bytes::<4>()? != MAGIC {
        return Err(AbiError::InvalidMagic);
    }
    let version = r.read_u32()?;
    if version != ABI_VERSION {
        return Err(AbiError::UnsupportedVersion(version));
    }

    // Verify remaining header + options bytes upfront so field reads need no per-word EOF branches.
    r.ensure_records(1, (REQ_HEADER_BYTES - 8) + REQ_OPTIONS_BYTES)?;
    let node_count = r.next_u32() as usize;
    let port_count = r.next_u32() as usize;
    let edge_count = r.next_u32() as usize;
    let prev_count = r.next_u32() as usize;

    let (mut options, flags) = decode_options(&mut r)?;

    r.ensure_records(node_count, REQ_NODE_BYTES)?;
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        nodes.push(decode_node(&mut r)?);
    }

    r.ensure_records(port_count, REQ_PORT_BYTES)?;
    let mut ports = Vec::with_capacity(port_count);
    for _ in 0..port_count {
        ports.push(decode_port(&mut r)?);
    }

    r.ensure_records(edge_count, REQ_EDGE_BYTES)?;
    let mut edges = Vec::with_capacity(edge_count);
    for _ in 0..edge_count {
        edges.push(decode_edge(&mut r));
    }

    let previous_layout = if prev_count == 0 {
        None
    } else {
        r.ensure_records(prev_count, REQ_PREV_NODE_BYTES)?;
        let mut prev_nodes = Vec::with_capacity(prev_count);
        for _ in 0..prev_count {
            prev_nodes.push(PreviousNodePos {
                node_id: r.next_u32(),
                x: r.next_f32(),
                y: r.next_f32(),
                layer: r.next_u32(),
                order: r.next_u32(),
            });
        }
        Some(PreviousLayout { nodes: prev_nodes })
    };

    let groups = if (flags & FLAG_HAS_GROUPS) != 0 {
        let group_count = r.read_u32()? as usize;
        r.ensure_records(group_count, REQ_GROUP_BYTES)?;
        let mut gs = Vec::with_capacity(group_count);
        for _ in 0..group_count {
            gs.push(Group {
                id: r.next_u32(),
                parent_group: next_opt_u32(&mut r),
            });
        }
        gs
    } else {
        Vec::new()
    };

    if (flags & FLAG_HAS_EDGE_LABELS) != 0 {
        r.ensure_records(edge_count, REQ_EDGE_LABEL_BYTES)?;
        for edge in &mut edges {
            edge.label_width = r.next_f32();
            edge.label_height = r.next_f32();
        }
    }

    if (flags & FLAG_HAS_EXT_OPTIONS) != 0 {
        r.ensure_records(1, REQ_EXT_OPTIONS_BYTES)?;
        options.group_padding_top = r.next_f32();
        options.aspect_ratio = r.next_f32();
    }

    if (flags & FLAG_HAS_EDGE_LABEL_PLACEMENTS) != 0 {
        r.ensure_records(edge_count, REQ_EDGE_LABEL_PLACEMENT_BYTES)?;
        for edge in &mut edges {
            edge.label_placement = LabelPlacement::from_u8(r.next_discriminant()?)
                .ok_or(AbiError::InvalidDiscriminant)?;
        }
    }

    Ok((
        Graph {
            nodes,
            ports,
            edges,
            groups,
            previous_layout,
        },
        options,
    ))
}

fn decode_options(r: &mut ByteReader<'_>) -> Result<(LayoutOptions, u32), AbiError> {
    let direction =
        Direction::from_u8(r.next_discriminant()?).ok_or(AbiError::InvalidDiscriminant)?;
    let node_spacing = r.next_f32();
    let layer_spacing = r.next_f32();
    let edge_spacing = r.next_f32();
    let padding = r.next_f32();
    let group_padding = r.next_f32();
    let stability_weight = r.next_f32();
    let crossing_sweeps = r.next_u32();
    let flags = r.next_u32();
    let placement_strategy = if (flags & FLAG_COMPACT_PLACEMENT) != 0 {
        PlacementStrategy::Compact
    } else {
        PlacementStrategy::Balanced
    };
    let layering_strategy = if (flags & FLAG_LONGEST_PATH_LAYERING) != 0 {
        LayeringStrategy::LongestPath
    } else {
        LayeringStrategy::NetworkSimplex
    };
    let algorithm = if (flags & FLAG_ALGO_TREE) != 0 {
        LayoutAlgorithm::Tree
    } else if (flags & FLAG_ALGO_FORCE) != 0 {
        LayoutAlgorithm::Force
    } else {
        LayoutAlgorithm::Layered
    };

    Ok((
        LayoutOptions {
            direction,
            node_spacing,
            layer_spacing,
            edge_spacing,
            padding,
            group_padding,
            group_padding_top: 0.0,
            aspect_ratio: 0.0,
            preserve_model_order: (flags & FLAG_PRESERVE_MODEL_ORDER) != 0,
            stability_weight,
            crossing_sweeps,
            placement_strategy,
            layering_strategy,
            algorithm,
        },
        flags,
    ))
}

#[inline]
fn next_opt_u32(r: &mut ByteReader<'_>) -> Option<u32> {
    let raw = r.next_u32();
    (raw != NONE_U32).then_some(raw)
}

fn decode_node(r: &mut ByteReader<'_>) -> Result<Node, AbiError> {
    let id = r.next_u32();
    let width = r.next_f32();
    let height = r.next_f32();
    let group_id = next_opt_u32(r);
    let port_constraint =
        PortConstraint::from_u8(r.next_discriminant()?).ok_or(AbiError::InvalidDiscriminant)?;
    let layer_hint = next_opt_u32(r);
    Ok(Node {
        id,
        width,
        height,
        group_id,
        port_constraint,
        layer_hint,
    })
}

fn decode_port(r: &mut ByteReader<'_>) -> Result<Port, AbiError> {
    let id = r.next_u32();
    let node_index = r.next_u32();
    let side = PortSide::from_u8(r.next_discriminant()?).ok_or(AbiError::InvalidDiscriminant)?;
    Ok(Port {
        id,
        node_index,
        side,
        order: r.next_u32(),
        offset_x: r.next_f32(),
        offset_y: r.next_f32(),
    })
}

fn decode_edge(r: &mut ByteReader<'_>) -> Edge {
    Edge {
        id: r.next_u32(),
        source_node: r.next_u32(),
        source_port: next_opt_u32(r),
        target_node: r.next_u32(),
        target_port: next_opt_u32(r),
        label_width: 0.0,
        label_height: 0.0,
        label_placement: LabelPlacement::Center,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use orthel_core::{PreviousLayout, PreviousNodePos};

    use super::*;

    /// A graph exercising every optional section: groups, edge labels, label placements,
    /// extended options, and a previous-layout snapshot.
    fn kitchen_sink_graph() -> Graph {
        Graph {
            nodes: vec![
                Node::new(1, 100.0, 40.0).with_group(5).with_layer_hint(2),
                Node::new(2, 120.0, 50.0).with_group(5),
                Node {
                    id: 3,
                    width: 80.0,
                    height: 30.0,
                    group_id: None,
                    port_constraint: PortConstraint::FixedPosition,
                    layer_hint: None,
                },
            ],
            ports: vec![
                Port::new(10, 0, PortSide::East, 0).with_offset(1.0, 2.0),
                Port::new(20, 1, PortSide::West, 1),
            ],
            edges: vec![
                Edge::with_ports(100, 0, 0, 1, 1)
                    .with_label(64.0, 18.0)
                    .with_label_placement(LabelPlacement::Head),
                Edge::new(101, 1, 2).with_label_placement(LabelPlacement::Tail),
            ],
            groups: vec![Group::new(4), Group::with_parent(5, 4)],
            previous_layout: Some(PreviousLayout {
                nodes: vec![
                    PreviousNodePos {
                        node_id: 1,
                        x: 10.0,
                        y: 20.0,
                        layer: 0,
                        order: 0,
                    },
                    PreviousNodePos {
                        node_id: 2,
                        x: 30.0,
                        y: 40.0,
                        layer: 1,
                        order: 1,
                    },
                ],
            }),
        }
    }

    #[test]
    fn kitchen_sink_roundtrips_every_optional_section() {
        let graph = kitchen_sink_graph();
        let options = LayoutOptions {
            direction: Direction::Up,
            crossing_sweeps: 3,
            placement_strategy: PlacementStrategy::Compact,
            layering_strategy: LayeringStrategy::LongestPath,
            algorithm: LayoutAlgorithm::Force,
            preserve_model_order: true,
            group_padding_top: 44.0,
            aspect_ratio: 1.75,
            ..LayoutOptions::default()
        };

        let bytes = encode_request(&graph, &options);
        let (decoded_graph, decoded_options) = decode_request(&bytes).expect("decode");

        assert_eq!(decoded_graph, graph, "graph must roundtrip byte-exactly");
        assert_eq!(
            decoded_options, options,
            "options must roundtrip byte-exactly"
        );
        assert_eq!(
            decoded_graph.previous_layout, graph.previous_layout,
            "previous layout hints must survive the wire"
        );
        assert_eq!(
            decoded_graph.groups, graph.groups,
            "nested groups must survive"
        );
        assert_eq!(
            decoded_graph.edges[0].label_placement,
            LabelPlacement::Head,
            "label placement must survive"
        );
        assert_eq!(
            decoded_graph.edges[1].label_placement,
            LabelPlacement::Tail,
            "label placement must survive"
        );
    }

    #[test]
    fn each_algorithm_selector_survives_the_wire() {
        let graph = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0), Node::new(1, 80.0, 40.0)],
            edges: vec![Edge::new(0, 0, 1)],
            ..Graph::default()
        };
        for algorithm in [
            LayoutAlgorithm::Layered,
            LayoutAlgorithm::Tree,
            LayoutAlgorithm::Force,
        ] {
            let options = LayoutOptions {
                algorithm,
                ..LayoutOptions::default()
            };
            let bytes = encode_request(&graph, &options);
            let (_, decoded) = decode_request(&bytes).expect("decode");
            assert_eq!(decoded.algorithm, algorithm, "algorithm {algorithm:?}");
        }

        for strategy in [
            LayeringStrategy::NetworkSimplex,
            LayeringStrategy::LongestPath,
        ] {
            let options = LayoutOptions {
                layering_strategy: strategy,
                ..LayoutOptions::default()
            };
            let bytes = encode_request(&graph, &options);
            let (_, decoded) = decode_request(&bytes).expect("decode");
            assert_eq!(decoded.layering_strategy, strategy);
        }

        for strategy in [PlacementStrategy::Balanced, PlacementStrategy::Compact] {
            let options = LayoutOptions {
                placement_strategy: strategy,
                ..LayoutOptions::default()
            };
            let bytes = encode_request(&graph, &options);
            let (_, decoded) = decode_request(&bytes).expect("decode");
            assert_eq!(decoded.placement_strategy, strategy);
        }
    }

    #[test]
    fn absent_optional_sections_decode_to_empty_defaults() {
        // A minimal graph has no groups, no labels, no ext options, no previous layout:
        // every flag-dependent branch must fall through to the empty/default path.
        let graph = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0), Node::new(1, 80.0, 40.0)],
            edges: vec![Edge::new(0, 0, 1)],
            ..Graph::default()
        };
        let options = LayoutOptions::default();
        let bytes = encode_request(&graph, &options);
        let (decoded_graph, decoded_options) = decode_request(&bytes).expect("decode");

        assert!(decoded_graph.groups.is_empty());
        assert!(decoded_graph.previous_layout.is_none());
        assert!(decoded_graph.edges[0].label_width.abs() < 1e-6);
        assert_eq!(
            decoded_graph.edges[0].label_placement,
            LabelPlacement::Center
        );
        assert!(decoded_options.group_padding_top.abs() < 1e-6);
        assert!(decoded_options.aspect_ratio.abs() < 1e-6);
        assert!(!decoded_options.preserve_model_order);
    }

    #[test]
    fn rejects_wrong_version_bad_magic_and_truncated_sections() {
        let graph = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0), Node::new(1, 80.0, 40.0)],
            edges: vec![Edge::new(0, 0, 1)],
            ..Graph::default()
        };
        let good = encode_request(&graph, &LayoutOptions::default());

        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert_eq!(decode_request(&bad_magic), Err(AbiError::InvalidMagic));

        let mut bad_version = good.clone();
        bad_version[4..8].copy_from_slice(&999_u32.to_le_bytes());
        assert_eq!(
            decode_request(&bad_version),
            Err(AbiError::UnsupportedVersion(999))
        );

        // Truncate inside each section and assert the decoder reports EOF rather than panicking.
        for cut in [10_usize, 30, 44, 60, 100] {
            if cut < good.len() {
                let truncated = &good[..cut];
                let err = decode_request(truncated).expect_err("truncation must fail");
                assert!(
                    matches!(err, AbiError::UnexpectedEof),
                    "cut at {cut} should be UnexpectedEof, got {err:?}"
                );
            }
        }
    }

    #[test]
    fn rejects_out_of_range_enum_discriminants() {
        let graph = Graph {
            nodes: vec![Node::new(0, 80.0, 40.0)],
            ..Graph::default()
        };
        let good = encode_request(&graph, &LayoutOptions::default());

        // Byte 24 holds the direction discriminant: push it past `Direction::Up`.
        let mut bad_direction = good.clone();
        bad_direction[24..28].copy_from_slice(&9_u32.to_le_bytes());
        assert_eq!(
            decode_request(&bad_direction),
            Err(AbiError::InvalidDiscriminant)
        );

        // Node records start at byte 60; `port_constraint` is the 5th word (+16 bytes).
        let mut bad_constraint = good.clone();
        bad_constraint[76..80].copy_from_slice(&200_u32.to_le_bytes());
        assert_eq!(
            decode_request(&bad_constraint),
            Err(AbiError::InvalidDiscriminant)
        );
    }
}
