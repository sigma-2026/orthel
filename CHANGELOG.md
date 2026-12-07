# Changelog

All notable changes to `orthel` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Clean-room engineering governance (`CLEAN_ROOM.md`), dual MIT/Apache-2.0 licensing, and strict `cargo-deny` license policy (`deny.toml`).
- `orthel-core`: Zero-dependency, `no_std`-compatible 5-stage orthogonal layered layout engine (cycle breaking, layering, port-aware crossing minimization, mental-map-stabilized coordinate assignment, orthogonal channel routing).
- `orthel-abi`: Flat little-endian TypedArray binary protocol (`OTHL` v1) with zero JSON overhead.
- `orthel-wasm`: Minimal `cdylib` WASM module targeting `< 100 KB` uncompressed (`< 40 KB` gzipped) without `serde_json` or `wasm-bindgen` bloat.
- TypeScript packages: `orthel` (core SDK + binary codec), `@orthel/elk-compat` (thin Top-15 ELK option shim), and `@orthel/react-flow` (React Flow integration with automatic Mental-Map tracking).
- CI workflow enforcing license compliance, `no_std` builds, Rust/TS tests, strict `tsc` typechecking + `.d.ts` declaration builds, and automated WASM bundle size budgets.
- Multi-level nested compound group hierarchy (`Group::with_parent`, bottom-up nested `GroupBounds`, recursive `@orthel/elk-compat` & multi-level `@orthel/react-flow` sub-flows).
- Obstacle-avoiding orthogonal edge routing and automatic edge label placement (`Edge::with_label`, `EdgeRoute.label_pos`) over backward-compatible `OTHL` v1 flags, verified across the 120-graph property invariant suite.
- Headless Chromium CDP Cold-Start TTI benchmark (`benchmarks/scripts/bench-browser-tti.mjs`) and automated release workflow (`.github/workflows/release.yml`).
