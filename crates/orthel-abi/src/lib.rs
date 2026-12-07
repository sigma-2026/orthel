//! `orthel-abi` — Flat little-endian binary wire protocol (`OTHL` v1).
//!
//! # Module Organization
//! - [`spec`]: Wire magic, protocol version, sentinels, and exact record byte sizes.
//! - [`error`]: [`AbiError`] decoding error enum.
//! - [`cursor`]: Bounds-checked, OOM-safe little-endian reader/writer cursors.
//! - [`request`]: `(Graph, LayoutOptions)` request encoder and decoder.
//! - [`response`]: `LayoutResult` response encoder and decoder.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod cursor;
pub mod error;
pub mod request;
pub mod response;
pub mod spec;

pub use error::AbiError;
pub use request::{decode_request, encode_request};
pub use response::{decode_response, encode_response};
pub use spec::{ABI_VERSION, MAGIC, NONE_U32};

#[cfg(test)]
mod tests {
    use alloc::vec;
    use orthel_core::{layout, Edge, Graph, Group, LayoutOptions, Node, Port, PortSide};

    use super::*;

    #[test]
    fn roundtrip_request_and_response() {
        let graph = Graph {
            nodes: vec![
                Node::new(1, 100.0, 40.0).with_group(2),
                Node::new(2, 120.0, 50.0).with_group(2),
            ],
            ports: vec![
                Port::new(10, 0, PortSide::East, 0),
                Port::new(20, 1, PortSide::West, 0),
            ],
            edges: vec![Edge::with_ports(100, 0, 0, 1, 1).with_label(64.0, 18.0)],
            groups: vec![Group::new(1), Group::with_parent(2, 1)],
            previous_layout: None,
        };
        let options = LayoutOptions::default();

        let req_bytes = encode_request(&graph, &options);
        let (decoded_graph, decoded_opts) = decode_request(&req_bytes).expect("decode request");
        assert_eq!(decoded_graph, graph);
        assert_eq!(decoded_opts, options);

        let result = layout(&decoded_graph, &decoded_opts).expect("layout");
        let resp_bytes = encode_response(&result);
        let decoded_result = decode_response(&resp_bytes).expect("decode response");
        assert_eq!(decoded_result, result);
    }

    #[test]
    fn rejects_invalid_magic_and_malformed_huge_counts_without_oom() {
        assert_eq!(decode_request(b"NOPE"), Err(AbiError::InvalidMagic));

        // Craft a header claiming u32::MAX nodes in a tiny 60-byte buffer.
        let mut crafted = encode_request(&Graph::default(), &LayoutOptions::default());
        crafted[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode_request(&crafted), Err(AbiError::UnexpectedEof));
    }
}
