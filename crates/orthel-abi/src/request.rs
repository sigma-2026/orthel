//! `OTHL` v1 request encoder and decoder (`(Graph, LayoutOptions)` <-> bytes).

use alloc::vec::Vec;
use orthel_core::{
    Direction, Edge, Graph, Group, LayeringStrategy, LayoutAlgorithm, LayoutOptions, Node,
    PlacementStrategy, Port, PortConstraint, PortSide, PreviousLayout, PreviousNodePos,
};

use crate::cursor::{ByteReader, ByteWriter};
use crate::error::AbiError;
use crate::spec::{
    ABI_VERSION, FLAG_ALGO_FORCE, FLAG_ALGO_TREE, FLAG_COMPACT_PLACEMENT, FLAG_HAS_EDGE_LABELS,
    FLAG_HAS_GROUPS, FLAG_LONGEST_PATH_LAYERING, MAGIC, NONE_U32, REQ_EDGE_BYTES,
    REQ_EDGE_LABEL_BYTES, REQ_GROUP_BYTES, REQ_HEADER_BYTES, REQ_NODE_BYTES, REQ_OPTIONS_BYTES,
    REQ_PORT_BYTES, REQ_PREV_NODE_BYTES,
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
        .any(|e| e.label_width > 0.0 || e.label_height > 0.0);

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

    let (options, flags) = decode_options(&mut r)?;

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
            let id = r.next_u32();
            let parent_raw = r.next_u32();
            gs.push(Group {
                id,
                parent_group: (parent_raw != NONE_U32).then_some(parent_raw),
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
            stability_weight,
            crossing_sweeps,
            placement_strategy,
            layering_strategy,
            algorithm,
        },
        flags,
    ))
}

fn decode_node(r: &mut ByteReader<'_>) -> Result<Node, AbiError> {
    let id = r.next_u32();
    let width = r.next_f32();
    let height = r.next_f32();
    let group_raw = r.next_u32();
    let port_constraint =
        PortConstraint::from_u8(r.next_discriminant()?).ok_or(AbiError::InvalidDiscriminant)?;
    let layer_raw = r.next_u32();
    Ok(Node {
        id,
        width,
        height,
        group_id: (group_raw != NONE_U32).then_some(group_raw),
        port_constraint,
        layer_hint: (layer_raw != NONE_U32).then_some(layer_raw),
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
    let id = r.next_u32();
    let source_node = r.next_u32();
    let sp_raw = r.next_u32();
    let target_node = r.next_u32();
    let tp_raw = r.next_u32();
    Edge {
        id,
        source_node,
        source_port: (sp_raw != NONE_U32).then_some(sp_raw),
        target_node,
        target_port: (tp_raw != NONE_U32).then_some(tp_raw),
        label_width: 0.0,
        label_height: 0.0,
    }
}
