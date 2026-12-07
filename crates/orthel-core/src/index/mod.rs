//! Compact, deterministic `no_std` indexing and sorting primitives.
//!
//! # Why `SortedMap` + compact `sort`?
//! - Zero `SipHash` codegen and guaranteed cross-platform determinism (unlike `HashMap`).
//! - Eliminates ~14 KB of `BTreeMap` node-rebalancing codegen and ~60 KB of
//!   `driftsort`/`ipnsort` per-closure monomorphizations from the WASM binary.

pub(crate) mod csr;
mod mental_map;
pub(crate) mod sort;
mod sorted_map;

pub(crate) use csr::Csr;
pub(crate) use mental_map::MentalMapIndex;
pub(crate) use sorted_map::SortedMap;
