# `orthel` Roadmap

Aligned with our browser-first, clean-room, and Rust-native ecosystem strategy:

## Phase 1 — v0.1 Foundation & Sub-100KB Proof (Completed)
- [x] Clean-room governance (`CLEAN_ROOM.md`), automated hygiene scanner (`scripts/check-clean-room.mjs`), dual MIT/Apache-2.0 licensing, `cargo-deny` license gate
- [x] `orthel-core`: Zero-dependency `no_std` extensible 5-stage orthogonal layered layout engine (`LayoutPipeline`)
- [x] `orthel-abi` + `orthel-wasm`: Flat `OTHL` v1 TypedArray binary protocol staying `< 85 KB` raw / `< 32 KB` gzipped even without `wasm-opt`
- [x] TypeScript packages: `orthel`, `@orthel/elk-compat`, `@orthel/react-flow` (including handle-to-port mapping)
- [x] Brandes–Köpf (2001) balanced coordinate assignment + Sugiyama multi-layer dummy-node corridors + connected component packing
- [x] Barth–Jünger–Mutzel (2004) `O(|E| log |V|)` bilayer cross counting + transpose refinement + 4-mode `PortConstraint` support

## Phase 2 — v0.2 Modern Web Canvas & Interactive Playground (Completed Core)
- [x] Left-Edge interval-graph orthogonal channel router with dummy-corridor avoidance & nested self-loops
- [x] Web Worker helper (`orthel/worker`) with zero-copy `Transferable ArrayBuffer` messaging
- [x] Interactive zero-dependency Playground (`playground/index.html`) demonstrating streaming Mental-Map stability & 4 flow directions
- [x] Automated latency, quality, and Mental-Map churn benchmark harness (`benchmarks/scripts/run-benchmarks.mjs`) + SVG visual gallery (`examples/render_svg.rs`)
- [x] Headless Chromium Cold-Start TTI benchmark harness (`benchmarks/scripts/bench-browser-tti.mjs` via CDP, Fast 4G + 4× mobile CPU throttling)

## Phase 3 — v0.3 Rust Native Ecosystem & Release
- [x] Deterministic 120-graph property-based invariant test suite (`crates/orthel-core/tests/invariants_tests.rs`) & native Rust custom-pipeline example (`examples/custom_pipeline.rs`)
- [x] Optional `orthel-simd.wasm` build mode (`bash scripts/build-wasm.sh --simd`) while keeping default `orthel.wasm` baseline MVP-compatible
- [x] Group-aware cluster cohesion & non-overlapping `GroupBounds` separation + portless multi-edge fan-out + `PlacementStrategy` flag over `OTHL` v1
- [x] Full Top-15 `@orthel/elk-compat` options + compound groups + `ElkCompat` async facade; `@orthel/react-flow` sub-flow parent-relative layout, SVG paths, & `AsyncFlowLayoutSession`
- [x] Multi-level nested compound groups (`Graph.groups`), automatic obstacle-avoiding edge label placement (`Edge.with_label`), and strict edge-node interior obstacle avoidance verified across 120 property-tested graphs
- [x] TypeScript `.d.ts` declaration emission & strict `tsc` typechecking in CI, crates.io/npm publish metadata, and tag-triggered release workflow (`.github/workflows/release.yml`)
- [ ] Trigger release tag (`v0.1.0-alpha.1` / `v0.1.0`) with `CARGO_REGISTRY_TOKEN` & `NPM_TOKEN` to publish on crates.io and npm
