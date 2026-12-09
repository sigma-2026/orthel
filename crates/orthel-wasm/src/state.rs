//! Encapsulated single-threaded WASM linear-memory response store and status codes.

use alloc::vec::Vec;
use core::cell::UnsafeCell;

/// Layout succeeded; inspect `orthel_result_ptr` / `orthel_result_len`.
pub const STATUS_OK: u32 = 0;
/// Input buffer could not be decoded as a valid `OTHL` v1 request.
pub const STATUS_ABI_ERROR: u32 = 1;
/// Graph failed structural validation in `orthel-core`.
pub const STATUS_LAYOUT_ERROR: u32 = 2;

/// Detailed machine-readable error codes returned by `orthel_last_error_code()`.
pub const ERR_NONE: u32 = 0;
/// Input pointer was null or byte length was zero.
pub const ERR_ABI_NULL_OR_EMPTY: u32 = 1;
/// Input buffer ended before the expected byte count.
pub const ERR_ABI_UNEXPECTED_EOF: u32 = 2;
/// Input header magic did not match `OTHL`.
pub const ERR_ABI_INVALID_MAGIC: u32 = 3;
/// Unsupported `OTHL` protocol version (`param0` = version).
pub const ERR_ABI_UNSUPPORTED_VERSION: u32 = 4;
/// Invalid enum discriminant byte in `OTHL` header or record.
pub const ERR_ABI_INVALID_DISCRIMINANT: u32 = 5;
/// A node width or height is negative or non-finite (`param0` = `node_index`).
pub const ERR_INVALID_NODE_DIMENSIONS: u32 = 10;
/// A port references an unknown node index (`param0` = `port_index`, `param1` = `node_id`).
pub const ERR_INVALID_PORT_OWNER: u32 = 11;
/// A port has out-of-range or non-finite offsets (`param0` = `port_index`).
pub const ERR_INVALID_PORT_OFFSET: u32 = 12;
/// An edge references an unknown endpoint node (`param0` = `edge_index`, `param1` = `node_id`).
pub const ERR_INVALID_EDGE_ENDPOINT: u32 = 13;
/// An edge references a missing or non-matching port (`param0` = `edge_index`, `param1` = `port_id`).
pub const ERR_INVALID_EDGE_PORT: u32 = 14;
/// An edge has negative or non-finite label dimensions (`param0` = `edge_index`).
pub const ERR_INVALID_EDGE_LABEL: u32 = 15;
/// A group `parent_group` hierarchy contains a cycle (`param0` = `group_id`).
pub const ERR_INVALID_GROUP_HIERARCHY: u32 = 16;
/// Layout options or hints contain invalid or out-of-range parameters.
pub const ERR_INVALID_OPTIONS: u32 = 17;

struct StoreInner {
    bytes: Vec<u8>,
    err_code: u32,
    err_param0: u32,
    err_param1: u32,
}

/// Single-threaded response buffer storage avoiding `static mut` UB warnings.
///
/// # Safety
/// WebAssembly linear-memory instances are single-threaded per module instance.
/// Native tests calling into FFI must serialize access if run concurrently.
pub(crate) struct ResultStore {
    inner: UnsafeCell<StoreInner>,
}

// SAFETY: WASM execution is single-threaded per instance.
unsafe impl Sync for ResultStore {}

impl ResultStore {
    pub(crate) const fn new() -> Self {
        Self {
            inner: UnsafeCell::new(StoreInner {
                bytes: Vec::new(),
                err_code: ERR_NONE,
                err_param0: 0,
                err_param1: 0,
            }),
        }
    }

    /// Replace the stored response bytes and clear any recorded error detail.
    ///
    /// # Safety
    /// Caller must ensure no concurrent reads or writes are active.
    pub(crate) unsafe fn store(&self, bytes: Vec<u8>) {
        let st = &mut *self.inner.get();
        st.bytes = bytes;
        st.err_code = ERR_NONE;
        st.err_param0 = 0;
        st.err_param1 = 0;
    }

    /// Clear any stored response buffer and record structured error metadata.
    ///
    /// # Safety
    /// Caller must ensure no concurrent reads or writes are active.
    pub(crate) unsafe fn set_error(&self, code: u32, param0: u32, param1: u32) {
        let st = &mut *self.inner.get();
        st.bytes = Vec::new();
        st.err_code = code;
        st.err_param0 = param0;
        st.err_param1 = param1;
    }

    /// Return the pointer to the stored response buffer.
    ///
    /// # Safety
    /// Caller must ensure no concurrent writes are active.
    pub(crate) unsafe fn as_ptr(&self) -> *const u8 {
        (*self.inner.get()).bytes.as_ptr()
    }

    /// Return the byte length of the stored response buffer.
    ///
    /// # Safety
    /// Caller must ensure no concurrent writes are active.
    pub(crate) unsafe fn len(&self) -> usize {
        (*self.inner.get()).bytes.len()
    }

    /// Return `(err_code, err_param0, err_param1)` for the most recent `orthel_layout` call.
    ///
    /// # Safety
    /// Caller must ensure no concurrent writes are active.
    pub(crate) unsafe fn error_detail(&self) -> (u32, u32, u32) {
        let st = &*self.inner.get();
        (st.err_code, st.err_param0, st.err_param1)
    }
}
