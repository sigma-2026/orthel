//! `orthel-wasm` — Minimal raw WebAssembly exports for `orthel`.
//!
//! Intentionally avoids `wasm-bindgen`, `serde`, and `serde_json` to keep the
//! compiled `.wasm` binary within the <= 160 KiB raw / <= 70 KiB gzipped budget
//! and universally compatible with Browsers, Web Workers, Cloudflare Workers,
//! Deno, Bun, and Node.js without requiring `simd128` or Reference Types.

#![cfg_attr(target_arch = "wasm32", no_std)]
#![allow(unsafe_code)]

extern crate alloc;

#[cfg(target_arch = "wasm32")]
mod alloc_wasm;
mod state;

use core::slice;

use state::ResultStore;
pub use state::{
    ERR_ABI_INVALID_DISCRIMINANT, ERR_ABI_INVALID_MAGIC, ERR_ABI_NULL_OR_EMPTY,
    ERR_ABI_UNEXPECTED_EOF, ERR_ABI_UNSUPPORTED_VERSION, ERR_INVALID_EDGE_ENDPOINT,
    ERR_INVALID_EDGE_LABEL, ERR_INVALID_EDGE_PORT, ERR_INVALID_GROUP_HIERARCHY,
    ERR_INVALID_NODE_DIMENSIONS, ERR_INVALID_OPTIONS, ERR_INVALID_PORT_OFFSET,
    ERR_INVALID_PORT_OWNER, ERR_NONE, STATUS_ABI_ERROR, STATUS_LAYOUT_ERROR, STATUS_OK,
};

static LAST_RESULT: ResultStore = ResultStore::new();

/// Return the supported `OTHL` binary ABI version (`1`).
#[no_mangle]
pub extern "C" fn orthel_abi_version() -> u32 {
    orthel_abi::ABI_VERSION
}

/// Allocate `len` bytes inside WASM linear memory for host-to-guest input writing.
/// Returns a null pointer on OOM instead of trapping the WASM instance.
#[no_mangle]
pub extern "C" fn orthel_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return core::ptr::NonNull::<u8>::dangling().as_ptr();
    }
    let Ok(layout) = core::alloc::Layout::from_size_align(len, 1) else {
        return core::ptr::null_mut();
    };
    unsafe { alloc::alloc::alloc(layout) }
}

/// Free a buffer previously allocated by [`orthel_alloc`].
///
/// # Safety
/// `ptr` and `len` must match a prior [`orthel_alloc`] call and must not be freed twice.
#[no_mangle]
pub unsafe extern "C" fn orthel_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        if let Ok(layout) = core::alloc::Layout::from_size_align(len, 1) {
            alloc::alloc::dealloc(ptr, layout);
        }
    }
}

/// Execute an orthogonal layered layout on an `OTHL` v1 binary request at `[ptr .. ptr + len]`.
///
/// On success (`STATUS_OK`), call [`orthel_result_ptr`] and [`orthel_result_len`]
/// to read the `OTHL` v1 binary response directly from WASM linear memory.
///
/// # Safety
/// `[ptr .. ptr + len]` must point to a valid initialized byte slice in WASM memory.
#[no_mangle]
pub unsafe extern "C" fn orthel_layout(ptr: *const u8, len: usize) -> u32 {
    if ptr.is_null() || len == 0 {
        LAST_RESULT.set_error(ERR_ABI_NULL_OR_EMPTY, 0, 0);
        return STATUS_ABI_ERROR;
    }

    let input = slice::from_raw_parts(ptr, len);
    let (graph, options) = match orthel_abi::decode_request(input) {
        Ok(decoded) => decoded,
        Err(err) => {
            let (code, p0) = match err {
                orthel_abi::AbiError::UnexpectedEof => (ERR_ABI_UNEXPECTED_EOF, 0),
                orthel_abi::AbiError::InvalidMagic => (ERR_ABI_INVALID_MAGIC, 0),
                orthel_abi::AbiError::UnsupportedVersion(v) => (ERR_ABI_UNSUPPORTED_VERSION, v),
                orthel_abi::AbiError::InvalidDiscriminant => (ERR_ABI_INVALID_DISCRIMINANT, 0),
            };
            LAST_RESULT.set_error(code, p0, 0);
            return STATUS_ABI_ERROR;
        }
    };

    let result = match orthel_core::layout(&graph, &options) {
        Ok(res) => res,
        Err(err) => {
            let (code, p0, p1) = match err {
                orthel_core::OrthelError::InvalidNodeDimensions { node_index } => {
                    (ERR_INVALID_NODE_DIMENSIONS, node_index as u32, 0)
                }
                orthel_core::OrthelError::InvalidPortOwner {
                    port_index,
                    node_id,
                } => (ERR_INVALID_PORT_OWNER, port_index as u32, node_id),
                orthel_core::OrthelError::InvalidPortOffset { port_index } => {
                    (ERR_INVALID_PORT_OFFSET, port_index as u32, 0)
                }
                orthel_core::OrthelError::InvalidEdgeEndpoint {
                    edge_index,
                    node_id,
                } => (ERR_INVALID_EDGE_ENDPOINT, edge_index as u32, node_id),
                orthel_core::OrthelError::InvalidEdgePort {
                    edge_index,
                    port_id,
                } => (ERR_INVALID_EDGE_PORT, edge_index as u32, port_id),
                orthel_core::OrthelError::InvalidEdgeLabel { edge_index } => {
                    (ERR_INVALID_EDGE_LABEL, edge_index as u32, 0)
                }
                orthel_core::OrthelError::InvalidGroupHierarchy { group_id } => {
                    (ERR_INVALID_GROUP_HIERARCHY, group_id, 0)
                }
                orthel_core::OrthelError::InvalidOptions => (ERR_INVALID_OPTIONS, 0, 0),
            };
            LAST_RESULT.set_error(code, p0, p1);
            return STATUS_LAYOUT_ERROR;
        }
    };

    LAST_RESULT.store(orthel_abi::encode_response(&result));
    STATUS_OK
}

/// Pointer to the latest encoded `OTHL` v1 response buffer in WASM linear memory.
#[no_mangle]
pub extern "C" fn orthel_result_ptr() -> *const u8 {
    unsafe { LAST_RESULT.as_ptr() }
}

/// Byte length of the latest encoded `OTHL` v1 response buffer.
#[no_mangle]
pub extern "C" fn orthel_result_len() -> usize {
    unsafe { LAST_RESULT.len() }
}

/// Structured diagnostic code for the most recent `orthel_layout` failure (`0` on success).
#[no_mangle]
pub extern "C" fn orthel_last_error_code() -> u32 {
    unsafe { LAST_RESULT.error_detail().0 }
}

/// First diagnostic parameter (e.g., offending node/port/edge/group index) for the latest error.
#[no_mangle]
pub extern "C" fn orthel_last_error_param0() -> u32 {
    unsafe { LAST_RESULT.error_detail().1 }
}

/// Second diagnostic parameter (e.g., referenced unknown node/port id) for the latest error.
#[no_mangle]
pub extern "C" fn orthel_last_error_param1() -> u32 {
    unsafe { LAST_RESULT.error_detail().2 }
}

#[cfg(test)]
mod tests {
    use orthel_core::{Edge, Graph, LayoutOptions, Node};

    use super::*;

    #[test]
    fn ffi_roundtrip_and_error_status_codes() {
        assert_eq!(orthel_abi_version(), orthel_abi::ABI_VERSION);

        let graph = Graph {
            nodes: vec![Node::new(1, 100.0, 40.0), Node::new(2, 120.0, 50.0)],
            edges: vec![Edge::new(0, 0, 1)],
            ..Graph::default()
        };
        let req = orthel_abi::encode_request(&graph, &LayoutOptions::default());

        unsafe {
            let ptr = orthel_alloc(req.len());
            core::ptr::copy_nonoverlapping(req.as_ptr(), ptr, req.len());
            assert_eq!(orthel_layout(ptr, req.len()), STATUS_OK);
            let out_slice = slice::from_raw_parts(orthel_result_ptr(), orthel_result_len());
            let decoded = orthel_abi::decode_response(out_slice).expect("valid response");
            assert_eq!(decoded.nodes.len(), 2);
            assert_eq!(decoded.edges.len(), 1);
            orthel_dealloc(ptr, req.len());

            assert_eq!(orthel_layout(core::ptr::null(), 0), STATUS_ABI_ERROR);
        }
    }

    #[test]
    fn alloc_zero_returns_dangling_and_layout_rejects_bad_input() {
        // A zero-length allocation must return a non-null dangling pointer and must not abort.
        let empty = orthel_alloc(0);
        assert!(!empty.is_null(), "zero-length alloc must not return null");
        unsafe { orthel_dealloc(empty, 0) };

        // Garbage input must surface ABI_ERROR, not trap.
        let garbage = [0xAA_u8; 12];
        unsafe {
            let ptr = orthel_alloc(garbage.len());
            core::ptr::copy_nonoverlapping(garbage.as_ptr(), ptr, garbage.len());
            assert_eq!(orthel_layout(ptr, garbage.len()), STATUS_ABI_ERROR);
            orthel_dealloc(ptr, garbage.len());
        }

        // Structurally valid OTHL that fails graph validation must surface LAYOUT_ERROR.
        let bad_graph = Graph {
            nodes: vec![Node::new(1, -10.0, 40.0)],
            ..Graph::default()
        };
        let req = orthel_abi::encode_request(&bad_graph, &LayoutOptions::default());
        unsafe {
            let ptr = orthel_alloc(req.len());
            core::ptr::copy_nonoverlapping(req.as_ptr(), ptr, req.len());
            assert_eq!(orthel_layout(ptr, req.len()), STATUS_LAYOUT_ERROR);
            orthel_dealloc(ptr, req.len());
        }

        // A failed call must leave no stale result behind and must record structured error details.
        assert_eq!(
            orthel_result_len(),
            0,
            "failed layout must clear the result buffer"
        );
        assert_eq!(orthel_last_error_code(), ERR_INVALID_NODE_DIMENSIONS);
        assert_eq!(orthel_last_error_param0(), 0);
        assert_eq!(orthel_last_error_param1(), 0);

        // Edge referencing an invalid port surfaces ERR_INVALID_EDGE_PORT with edge_index & port_id.
        let bad_edge_port = Graph {
            nodes: vec![Node::new(1, 80.0, 40.0), Node::new(2, 80.0, 40.0)],
            edges: vec![Edge::with_ports(0, 0, 9, 1, 0)],
            ..Graph::default()
        };
        let req2 = orthel_abi::encode_request(&bad_edge_port, &LayoutOptions::default());
        unsafe {
            let ptr = orthel_alloc(req2.len());
            core::ptr::copy_nonoverlapping(req2.as_ptr(), ptr, req2.len());
            assert_eq!(orthel_layout(ptr, req2.len()), STATUS_LAYOUT_ERROR);
            orthel_dealloc(ptr, req2.len());
        }
        assert_eq!(orthel_last_error_code(), ERR_INVALID_EDGE_PORT);
        assert_eq!(orthel_last_error_param0(), 0);
        assert_eq!(orthel_last_error_param1(), 9);
    }
}
