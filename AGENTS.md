# AGENTS.md — AI Coding Assistant & Maintainer Guidelines

This document defines mandatory engineering constraints for any AI agent or developer working in `/Users/sigmaliu/github/orthel`.

## 1. Strategic Identity (Do Not Drift)

`orthel` is **NOT** a 1:1 port of Eclipse ELK.
`orthel` is a **clean-room, MIT/Apache-2.0, sub-50KB gzip Rust/WASM orthogonal layered layout engine** built for modern web canvases (React Flow, AI Agent workflow builders, and Rust-native diagram tools).

## 2. Hard Invariants (Never Violate)

1. **100% Clean-Room (`CLEAN_ROOM.md`)**:
   - NEVER reference, read, copy, or translate Eclipse ELK, `elkjs`, `openedges/elk-rs`, `elkrs`, or `merman_elk_layered`.
   - NEVER add EPL-2.0, GPL, LGPL, or AGPL dependencies (`deny.toml` enforces this).
   - Design all algorithms from first principles and public academic literature (Sugiyama, Eades-Lin-Smyth, Gansner, Brandes-Köpf, Misue Mental-Map, orthogonal channel routing).

2. **Compact WASM Budget (`<= 120 KB` raw / `<= 50 KB` gzipped)**:
   - NEVER add `serde`, `serde_json`, `regex`, or heavy reflection metadata to `orthel-core`, `orthel-abi`, or `orthel-wasm`.
   - Keep `orthel-core` and `orthel-abi` **zero-dependency** and `no_std` + `alloc` compatible.
   - Communicate across the JS <-> WASM boundary exclusively via the flat little-endian TypedArray binary protocol (`OTHL` v1 in `crates/orthel-abi` and `packages/orthel/src/codec.ts`).
   - Do NOT require `simd128` or WebAssembly Reference Types in the default WASM artifact (`bulk-memory` only) to preserve broad browser, WebView, and Cloudflare Workers compatibility.

3. **First-Class Modern Canvas Features**:
   - Fixed ports (`North`, `South`, `East`, `West`, `Free`) and port ordering constraints are core primitives, not afterthoughts.
   - Orthogonal obstacle-avoiding channel routing must produce strict 90-degree polylines (every segment strictly horizontal or vertical) without penetrating any node interior (including source/target nodes).
   - Incremental stability (**Mental-Map Preservation**) via `PreviousLayout` hints is a core differentiator — preserve relative node ordering, remain idempotent on repeated identical layouts, and minimize layout churn on small graph edits.

4. **Strict Layer Separation**:
   - `crates/orthel-core`: Pure Rust layout engine (zero WASM assumptions, usable natively by Typst/Dioxus/egui/Tauri).
   - `crates/orthel-abi`: Binary wire codec (`OTHL` v1) shared by WASM and native FFI.
   - `crates/orthel-wasm`: Minimal `cdylib` linear-memory FFI wrapper (`orthel_alloc`, `orthel_dealloc`, `orthel_layout`).
   - `packages/orthel`: TypeScript SDK + `DataView` codec matching `orthel-abi` byte-for-byte.
   - `packages/elk-compat`: Thin, opt-in ELK JSON compatibility adapter (lives strictly in TS, warns on unsupported options).
   - `packages/react-flow`: React Flow integration with automatic Mental-Map previous-layout tracking.

## 3. Verification Gates Before Completing Any Change

- Rust: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- `no_std` check: `cargo check -p orthel-core --no-default-features && cargo check -p orthel-abi --no-default-features`
- License gate: `cargo deny check licenses`
- WASM size gate: `./scripts/build-wasm.sh` (asserts raw `.wasm <= 122,880 bytes` and gzipped `<= 51,200 bytes`)
- TypeScript: `pnpm run test:ts`
