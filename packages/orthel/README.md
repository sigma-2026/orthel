# `orthel`

Clean-room, MIT/Apache-2.0, sub-100KB orthogonal layered graph layout engine in Rust/WASM.

## Features
- Sub-100KB uncompressed (`< 40 KB` gzipped) baseline MVP WebAssembly binary
- Flat little-endian `OTHL` v1 TypedArray binary ABI (zero `serde_json` / `wasm-bindgen` bloat)
- Fixed ports (`free`, `fixedSide`, `fixedOrder`, `fixedPosition`), multi-level nested groups, edge label placement, obstacle-avoiding 90° orthogonal routing, and Mental-Map incremental stability
- Zero-copy Web Worker client (`orthel/worker`) and SVG path helpers (`orthel/svg`)

See the [root README](../../README.md) for full documentation and examples.
