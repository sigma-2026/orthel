# Changelog

## Unreleased — 0.1.0-alpha.0 source candidate

- Native Rust layout and WASM/TypeScript SDKs share the OTHL v1 binary protocol. The Rust core and ABI have zero third-party crate dependencies and build without `std`.
- Fixed ports and orthogonal routing support workflow editors. React Flow sessions reuse unaffected edges on drag; supported flat DAG appends preserve previous node positions. Nested edits and cycles can fall back to full layout.
- Reduced crossings and node span on the [ordinary DAG corpus](docs/DAG-AND-EDITING-2026-12-09.zh-CN.md); subsequent [bend refinement](docs/DAG-BENDS-2026-12-09.zh-CN.md) reduced total default bends by 4.0% on 118 graphs. Warm full-layout time increased on some inputs.
- The default WASM budget is 160 KiB raw / 70 KiB gzip. SIMD is a separate artifact.
- Current project source and package archives use MIT. Publishing source, deploying the playground, and publishing to registries are separate operations.
