//! `OTHL` v1 response encoder and decoder (`LayoutResult` <-> bytes).

use alloc::vec::Vec;
use orthel_core::{
    EdgeRoute, GroupBounds, LayoutMetrics, LayoutResult, NodePlacement, Point, PortPlacement,
    PortSide,
};

use crate::cursor::{ByteReader, ByteWriter};
use crate::error::AbiError;
use crate::spec::{
    ABI_VERSION, MAGIC, RESP_EDGE_FLAG_LABEL_POS, RESP_EDGE_FLAG_REVERSED, RESP_EDGE_HEADER_BYTES,
    RESP_GROUP_BYTES, RESP_HEADER_BYTES, RESP_LABEL_POS_BYTES, RESP_NODE_BYTES, RESP_POINT_BYTES,
    RESP_PORT_BYTES,
};

/// Encode a [`LayoutResult`] into an `OTHL` v1 binary response buffer.
#[must_use]
pub fn encode_response(result: &LayoutResult) -> Vec<u8> {
    let total_points: usize = result.edges.iter().map(|e| e.points.len()).sum();
    let total_labels: usize = result
        .edges
        .iter()
        .filter(|e| e.label_pos.is_some())
        .count();
    let capacity = RESP_HEADER_BYTES
        + result.nodes.len() * RESP_NODE_BYTES
        + result.ports.len() * RESP_PORT_BYTES
        + result.edges.len() * RESP_EDGE_HEADER_BYTES
        + total_points * RESP_POINT_BYTES
        + total_labels * RESP_LABEL_POS_BYTES
        + result.groups.len() * RESP_GROUP_BYTES;
    let mut w = ByteWriter::with_capacity(capacity);

    // Header (48 bytes)
    w.write_bytes(&MAGIC);
    w.write_u32(ABI_VERSION);
    w.write_f32(result.width);
    w.write_f32(result.height);
    w.write_u32(result.nodes.len() as u32);
    w.write_u32(result.ports.len() as u32);
    w.write_u32(result.edges.len() as u32);
    w.write_u32(result.groups.len() as u32);
    w.write_u32(result.metrics.layer_count);
    w.write_u32(result.metrics.reversed_edges);
    w.write_u32(result.metrics.crossings);
    w.write_f32(result.metrics.mean_displacement);

    // Nodes (28 bytes each)
    for n in &result.nodes {
        w.write_u32(n.id);
        w.write_f32(n.x);
        w.write_f32(n.y);
        w.write_f32(n.width);
        w.write_f32(n.height);
        w.write_u32(n.layer);
        w.write_u32(n.order);
    }

    // Ports (20 bytes each)
    for p in &result.ports {
        w.write_u32(p.id);
        w.write_u32(p.node_index);
        w.write_u32(u32::from(p.side as u8));
        w.write_f32(p.x);
        w.write_f32(p.y);
    }

    // Edges (12 bytes prefix + 8 bytes per point + optional 8 bytes label_pos)
    for e in &result.edges {
        w.write_u32(e.id);
        let mut edge_flags = if e.was_reversed {
            RESP_EDGE_FLAG_REVERSED
        } else {
            0
        };
        if e.label_pos.is_some() {
            edge_flags |= RESP_EDGE_FLAG_LABEL_POS;
        }
        w.write_u32(edge_flags);
        w.write_u32(e.points.len() as u32);
        for pt in &e.points {
            w.write_f32(pt.x);
            w.write_f32(pt.y);
        }
        if let Some(lp) = e.label_pos {
            w.write_f32(lp.x);
            w.write_f32(lp.y);
        }
    }

    // Groups (20 bytes each)
    for g in &result.groups {
        w.write_u32(g.group_id);
        w.write_f32(g.x);
        w.write_f32(g.y);
        w.write_f32(g.width);
        w.write_f32(g.height);
    }

    w.into_vec()
}

/// Decode an `OTHL` v1 binary response buffer into [`LayoutResult`].
///
/// # Errors
/// Returns [`AbiError`] if the buffer is truncated or malformed.
pub fn decode_response(bytes: &[u8]) -> Result<LayoutResult, AbiError> {
    let mut r = ByteReader::new(bytes);

    if r.read_bytes::<4>()? != MAGIC {
        return Err(AbiError::InvalidMagic);
    }
    let version = r.read_u32()?;
    if version != ABI_VERSION {
        return Err(AbiError::UnsupportedVersion(version));
    }

    let width = r.read_f32()?;
    let height = r.read_f32()?;
    let node_count = r.read_u32()? as usize;
    let port_count = r.read_u32()? as usize;
    let edge_count = r.read_u32()? as usize;
    let group_count = r.read_u32()? as usize;

    let metrics = LayoutMetrics {
        layer_count: r.read_u32()?,
        reversed_edges: r.read_u32()?,
        crossings: r.read_u32()?,
        mean_displacement: r.read_f32()?,
    };

    r.ensure_records(node_count, RESP_NODE_BYTES)?;
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        nodes.push(NodePlacement {
            id: r.read_u32()?,
            x: r.read_f32()?,
            y: r.read_f32()?,
            width: r.read_f32()?,
            height: r.read_f32()?,
            layer: r.read_u32()?,
            order: r.read_u32()?,
        });
    }

    r.ensure_records(port_count, RESP_PORT_BYTES)?;
    let mut ports = Vec::with_capacity(port_count);
    for _ in 0..port_count {
        ports.push(PortPlacement {
            id: r.read_u32()?,
            node_index: r.read_u32()?,
            side: PortSide::from_u8(r.read_discriminant()?).ok_or(AbiError::InvalidDiscriminant)?,
            x: r.read_f32()?,
            y: r.read_f32()?,
        });
    }

    r.ensure_records(edge_count, RESP_EDGE_HEADER_BYTES)?;
    let mut edges = Vec::with_capacity(edge_count);
    for _ in 0..edge_count {
        let id = r.read_u32()?;
        let edge_flags = r.read_u32()?;
        let was_reversed = (edge_flags & RESP_EDGE_FLAG_REVERSED) != 0;
        let has_label_pos = (edge_flags & RESP_EDGE_FLAG_LABEL_POS) != 0;
        let pt_count = r.read_u32()? as usize;
        r.ensure_records(pt_count, RESP_POINT_BYTES)?;
        let mut points = Vec::with_capacity(pt_count);
        for _ in 0..pt_count {
            points.push(Point::new(r.read_f32()?, r.read_f32()?));
        }
        let label_pos = if has_label_pos {
            r.ensure_records(1, RESP_LABEL_POS_BYTES)?;
            Some(Point::new(r.read_f32()?, r.read_f32()?))
        } else {
            None
        };
        edges.push(EdgeRoute {
            id,
            points,
            was_reversed,
            label_pos,
        });
    }

    r.ensure_records(group_count, RESP_GROUP_BYTES)?;
    let mut groups = Vec::with_capacity(group_count);
    for _ in 0..group_count {
        groups.push(GroupBounds {
            group_id: r.read_u32()?,
            x: r.read_f32()?,
            y: r.read_f32()?,
            width: r.read_f32()?,
            height: r.read_f32()?,
        });
    }

    Ok(LayoutResult {
        width,
        height,
        nodes,
        ports,
        edges,
        groups,
        metrics,
    })
}
