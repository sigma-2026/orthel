<p align="center">
  <img src="./assets/hero-banner.svg" alt="orthel — Clean-Room Sub-50KB Gzip Orthogonal Layered Layout Engine" width="100%" />
</p>

<p align="center">
  <strong>100% Clean-Room &middot; MIT / Apache-2.0 &middot; Sub-50KB Gzip WASM &middot; Zero EPL/GPL Legal Friction</strong>
</p>

<p align="center">
  <a href="./README.zh-CN.md">简体中文</a> &middot;
  <a href="./docs/MIGRATION_REACT_FLOW.md">React Flow 5-Min Migration</a> &middot;
  <a href="./CLEAN_ROOM.md">Clean-Room Policy</a> &middot;
  <a href="./docs/ARCHITECTURE.md">Architecture</a> &middot;
  <a href="./docs/BENCHMARKS.md">Benchmarks</a> &middot;
  <a href="./docs/ROADMAP.md">Roadmap</a>
</p>

## Why we didn't port ELK.

Porting Java ELK to Rust gives you a **5.4 MB WASM blob** and an **EPL-2.0 license**.

**`orthel`** is a **clean-room, MIT/Apache-2.0 licensed, sub-50KB gzip orthogonal layered layout engine in Rust/WASM** — built for modern web canvases (React Flow, AI Agent workflows, diagrams) and permissive Rust native apps.

<p align="center">
  <img src="./assets/bundle-comparison.svg" alt="Uncompressed Web Bundle Size Comparison" width="100%" />
</p>

## When to use `orthel` (and when NOT to)

We believe in honest engineering trade-offs:

- **Use [`@openedges/elk-layout`](https://github.com/openedges/elk-rs)** if you run batch layouts on **Node.js servers (NAPI)**, need all 12+ legacy Eclipse ELK algorithms (Stress, Force, SPOrE, MrTree, Radial), or require **100% pixel-identical parity** with Java ELK 0.12.x. It is an impressive 1:1 port.
- **Use `orthel`** if you build **browser apps** that cannot afford a 5.4 MB WASM cold-start penalty, need a **clean MIT / Apache-2.0 license** with zero EPL/GPL legal friction, or want **low-churn incremental updates (Mental-Map Preservation)** for React Flow and streaming AI workflow canvases.

| Dimension | `dagre` | `elkjs` | `@openedges/elk-layout` (WASM) | `orthel` |
|---|---|---|---|---|
| **Architecture** | Minimal JS DAG | Java ELK via GWT | 1:1 Rust port of Java ELK | Clean-room Rust/WASM orthogonal kernel |
| **WASM / JS Footprint** | ~40–60 KB | ~1.4 MB | 5.4 MB | **~106 KB raw / ~47 KB gzip** (budget: <= 120 KB / 50 KB) |
| **License** | MIT | EPL-2.0 | EPL-2.0 / GPL-3.0+ | **MIT OR Apache-2.0** |
| **Fixed Ports + 90° Routing** | No / weak | Strong | Strong (1:1 port) | **First-class core primitive** |
| **Web Cold-Start TTI** | Very fast | Slow (GWT init) | Slow (5.4 MB fetch + compile) | **Instant (ms instantiation)** |
| **Mental-Map Stability** | None | None | None (1:1 parity lock) | **Built-in low-churn updates** |
| **Best For** | Simple trees | Legacy web apps | Node.js NAPI / strict ELK parity | **React Flow / AI workflows / Web & Rust** |

## Key Capabilities

- **Compact Web-First Footprint (<= 50 KB gzip)**: Focuses on the core workload — layered layout, fixed ports, orthogonal channel routing, and lightweight groups. Zero `serde_json`, zero Java reflection metadata, zero `wasm-bindgen` glue bloat; communicates via a flat little-endian `OTHL` v1 `TypedArray` ABI.
- **Broad Runtime Compatibility**: Default WASM artifact uses standard WebAssembly (`bulk-memory`, no mandatory `simd128` or Reference Types), running smoothly in Browsers, Web Workers, mobile WebViews, Cloudflare Workers, Deno, Bun, and Node.js.
- **Mental-Map Preservation**: Pass `previousLayout` (or use `FlowLayoutSession` in `@orthel/react-flow`) to stabilize relative layer ordering and minimize jarring node jumps when users drag nodes or AI Agents stream new steps onto a canvas.
- **Zero-Dependency Pure Rust Core**: `orthel-core` is `#![forbid(unsafe_code)]`, `no_std` + `alloc` compatible, and has **zero third-party crate dependencies**, making it ideal for Typst plugins, Dioxus, egui, and commercial Tauri apps.

## Quick Start

### 1. Browser / TypeScript (`orthel`)

```ts
import { initOrthel, toPreviousLayout } from "orthel";

const engine = await initOrthel(fetch("/orthel.wasm"));

const result = engine.layout(
  {
    nodes: [
      { id: 0, width: 160, height: 56 },
      { id: 1, width: 180, height: 56 },
      { id: 2, width: 160, height: 56 },
    ],
    ports: [
      { id: 0, nodeIndex: 0, side: "east", order: 0 },
      { id: 1, nodeIndex: 1, side: "west", order: 0 },
      { id: 2, nodeIndex: 1, side: "east", order: 0 },
      { id: 3, nodeIndex: 2, side: "west", order: 0 },
    ],
    edges: [
      { id: 0, sourceNode: 0, sourcePort: 0, targetNode: 1, targetPort: 1 },
      { id: 1, sourceNode: 1, sourcePort: 2, targetNode: 2, targetPort: 3 },
    ],
  },
  { direction: "right", stabilityWeight: 0.65 },
);

// Feed snapshot into the next incremental edit for Mental-Map stability:
const previousLayout = toPreviousLayout(result);
```

### 2. React Flow with Automatic Mental-Map Tracking (`@orthel/react-flow`)

```ts
import { initOrthel } from "orthel";
import { FlowLayoutSession } from "@orthel/react-flow";

const engine = await initOrthel(fetch("/orthel.wasm"));
const session = new FlowLayoutSession(engine);

// Call on every node/edge update — session tracks previous positions automatically
const { nodes, edges } = session.layout(flowNodes, flowEdges, {
  direction: "right",
  stabilityWeight: 0.7,
});
```

### 3. Migrating from `elkjs` (`@orthel/elk-compat`)

```ts
import { initOrthel } from "orthel";
import { layoutElkCompat } from "@orthel/elk-compat";

const engine = await initOrthel(fetch("/orthel.wasm"));
const laidOut = layoutElkCompat(engine, elkJsonGraph);
```

### 4. Pure Rust (`orthel-core`)

```rust
use orthel_core::{layout, Edge, Graph, LayoutOptions, Node};

let graph = Graph {
    nodes: vec![Node::new(0, 120.0, 48.0), Node::new(1, 140.0, 48.0)],
    ports: vec![],
    edges: vec![Edge::new(0, 0, 1)],
    groups: vec![],
    previous_layout: None,
};

let result = layout(&graph, &LayoutOptions::default()).unwrap();
```

## Workspace Structure

```text
orthel/
├── CLEAN_ROOM.md             # Strict clean-room engineering & AI-contributor policy
├── deny.toml                 # cargo-deny hard gate (MIT/Apache-2.0/BSD only; bans EPL/GPL)
├── crates/
│   ├── orthel-core/          # Pure Rust, zero-dep, no_std 5-stage orthogonal engine
│   ├── orthel-abi/           # Zero-JSON OTHL v1 flat TypedArray binary codec
│   └── orthel-wasm/          # Minimal cdylib WASM wrapper (<= 50 KB gzip budget)
├── packages/
│   ├── orthel/               # Core TypeScript SDK + binary DataView codec
│   ├── elk-compat/           # Thin opt-in ELK JSON adapter (TS-only, warns on ignored keys)
│   └── react-flow/           # React Flow adapter with Mental-Map session tracking
├── benchmarks/               # WASM size gate, Cold-Start TTI, and Layout Churn suite
├── scripts/build-wasm.sh     # Reproducible wasm32 build + wasm-opt -Oz + size check
└── docs/                     # Architecture, Benchmarks, and Roadmap
```

## Clean-Room & License Guarantee

`orthel` is built **100% clean-room** from published academic graph-drawing literature and original engineering. It contains zero code, option registries, or test fixtures derived from Eclipse ELK, `elkjs`, or any EPL/GPL port. See [`CLEAN_ROOM.md`](./CLEAN_ROOM.md) for our binding contributor and AI-assistant rules.

Dual-licensed under either of:
- [MIT License](./LICENSE-MIT)
- [Apache License, Version 2.0](./LICENSE-APACHE)

at your option.
