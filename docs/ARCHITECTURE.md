# `orthel` Technical Architecture

This document is the authoritative architectural map for both human maintainers and AI coding assistants working in `orthel`. Every module is designed for **high cohesion, strict single responsibility, explicit typed contracts, and zero-cost extensibility** while enforcing the hard `<= 160 KiB raw / <= 70 KiB gzip` WASM budget.

---

## 1. Architectural Principles (AI-Era Cohesive Design)

1. **Strict Acyclic Layer Boundaries** — Dependencies flow strictly downward (`Adapters -> TS SDK -> OTHL v1 ABI -> WASM FFI -> ABI Codec -> Pure Rust Core`). No reverse imports, no cross-layer leakage.
2. **One File, One Concept (~60–180 lines)** — Every file owns a single, unmistakable responsibility with a doc header stating its invariants. No God files, no loose parallel arrays, no duplicated axis-flipping branches.
3. **Typed Stage-Transition IR & Open-Closed Extensibility** — The 5-stage pipeline uses static-dispatch traits (`LayoutPipeline<CB, LA, CM, CA, ER>`) with typed intermediate representations (`AcyclicGraph -> LayeredGraph -> OrderedGraph -> PlacedGraph -> Vec<EdgeRoute>`). Future algorithms (e.g., Brandes–Köpf placement, dummy-node long-edge splitting, obstacle-avoiding channel routing) plug in via `.with_*()` with **zero vtable overhead and zero WASM bloat**.
4. **Compact Sub-70KiB Gzipped WASM (`<= 160 KiB` raw / `<= 70 KiB` gzipped)** —
   - Zero third-party dependencies in `orthel-core` and `orthel-abi` (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).
   - Deterministic `SortedMap<K, V>` over contiguous `Vec<(K, V)>` instead of `BTreeMap` or `HashMap` — eliminates both `SipHash` nondeterminism and ~14 KB+ of `BTreeMap` node-rebalancing monomorphizations in WASM.
   - Zero `serde` / `serde_json` / `wasm-bindgen` glue.
   - Baseline WebAssembly MVP target by default (no mandatory `simd128` or Reference Types).

---

## 2. Workspace Layer & Dependency Map

```mermaid
flowchart TD
    ELK["@orthel/elk-compat (TS)"] -->|LayoutRunner| SDK["orthel (TS SDK + DataView Codec)"]
    RF["@orthel/react-flow (TS)"] -->|LayoutRunner| SDK
    SDK -->|"OTHL v1 TypedArray"| WASM["crates/orthel-wasm (cdylib FFI)"]
    WASM --> ABI["crates/orthel-abi (no_std binary codec)"]
    WASM --> CORE["crates/orthel-core (no_std layout engine)"]
    ABI --> CORE
```

| Layer | Package / Crate | Responsibility | Must NEVER Contain |
|---|---|---|---|
| **Canvas Adapters** | `packages/react-flow`, `packages/elk-compat` | Framework/format translation, string ID mapping, Mental-Map session state | Binary wire offsets, direct WASM memory calls |
| **JS/TS SDK** | `packages/orthel` | `LayoutRunner` contract, `OTHL` v1 `DataView` codec, WASM lifecycle, structured `OrthelError` | Framework-specific types (React Flow / ELK keys) |
| **WASM FFI** | `crates/orthel-wasm` | Minimal `extern "C"` linear-memory exports + encapsulated `ResultStore` | Layout algorithm logic, JSON, `wasm-bindgen` |
| **Wire ABI** | `crates/orthel-abi` | `no_std`, OOM-safe, bounds-checked `OTHL` v1 encoder/decoder & wire spec | Layout heuristics, `serde` |
| **Core Engine** | `crates/orthel-core` | Pure `no_std` 5-stage orthogonal layered layout engine | WASM assumptions, FFI, ELK strings, third-party deps |

---

## 3. Module Map & Responsibilities

### 3.1 `crates/orthel-core/src/`

```text
src/
├── lib.rs                      # Crate facade, re-exports, `layout()` convenience entry point
├── error.rs                    # `OrthelError` (no_std Display)
├── geom/                       # Single source of truth for 2D geometry & directional axes
│   ├── mod.rs
│   ├── direction.rs            # `Direction` enum (`Right`, `Down`, `Left`, `Up`)
│   ├── point.rs                # `Point` + internal `Rect` bounding-box algebra
│   ├── frame.rs                # `AxisFrame`: canonical (primary, secondary) <-> world (x, y)
│   └── math.rs                 # `no_std` deterministic math (`abs_f32`, `sqrt_f32`, `EPS`)
├── model/                      # Domain data types partitioned by lifecycle
│   ├── mod.rs
│   ├── graph.rs                # `Graph`, `Node`, `Port`, `PortSide`, `PortConstraint`, `Edge`
│   ├── history.rs              # `PreviousLayout`, `PreviousNodePos`
│   ├── options.rs              # `LayoutOptions` + canonical defaults
│   ├── result.rs               # `LayoutResult`, `NodePlacement`, `PortPlacement`, `EdgeRoute`, `GroupBounds`, `LayoutMetrics`
│   └── validate.rs             # Precondition validator guaranteeing all downstream stage invariants
├── index/                      # Compact deterministic `no_std` indexing & sorting (zero BTreeMap/driftsort bloat)
│   ├── mod.rs
│   ├── sort.rs                 # Compact `O(N log N)` heapsort/insertion-sort eliminating ~50 KB WASM monomorphization bloat
│   ├── sorted_map.rs           # `SortedMap<K, V>` over sorted `Vec<(K, V)>` (O(log N) lookup)
│   └── mental_map.rs           # `MentalMapIndex` prior lookup + Euclidean displacement metric
└── pipeline/                   # Extensible 5-stage typed pipeline (zero-cost static dispatch)
    ├── mod.rs                  # `LayoutPipeline<CB, LA, CM, CA, ER>` + `DefaultPipeline`
    ├── components.rs           # Connected component decomposition & deterministic packing (group-preserving)
    ├── ir.rs                   # `PipelineContext`, `WorkingEdge`, `SegmentEdge`, `AcyclicGraph`, `LayeredGraph`, `OrderedGraph`, `PlacedGraph`
    ├── traits.rs               # `CycleBreaker`, `LayerAssigner`, `CrossingMinimizer`, `CoordinateAssigner`, `EdgeRouter`
    ├── cycle_break.rs          # Stage 1: `GreedyFasCycleBreaker` (Eades–Lin–Smyth 1993)
    ├── layering.rs             # Stage 2: `LongestPathLayerer` (Kahn longest-path + source tightening + Sugiyama dummy chains)
    ├── crossing.rs             # Stage 3: `BarycenterCrossingMinimizer` (Sugiyama 1981 + Barth–Jünger–Mutzel 2004 BIT + transpose + Misue 1995)
    ├── placement/              # Stage 4: `BrandesKopfPlacer` (default) & `CompactAlignedPlacer`
    │   ├── mod.rs
    │   ├── brandes_kopf.rs     # Brandes–Köpf (2001) 4-alignment balanced coordinate assignment + Mental-Map median damping
    │   ├── nodes.rs            # Shared layer measurement + `CompactAlignedPlacer`
    │   ├── ports.rs            # Full 4-mode (`Free`, `FixedSide`, `FixedOrder`, `FixedPosition`) port anchor solver
    │   └── groups.rs           # Lightweight group bounding-box aggregation
    └── routing/                # Stage 5: `ChannelOrthogonalRouter`
        ├── mod.rs              # Coordinates multi-hop dummy-corridor routing & nested self-loops
        ├── channels.rs         # Left-Edge interval-graph channel track packer (Hashimoto–Stevens 1971; Sander 2004)
        └── geometry.rs         # Perpendicular port stubs, channel hops, nested self-loops, collinear simplifier
```

### 3.2 Typed Pipeline Data Flow

```mermaid
flowchart LR
    G["Graph + LayoutOptions"] --> V["model::validate"]
    V --> S1["1. CycleBreaker"]
    S1 -->|"AcyclicGraph"| S2["2. LayerAssigner"]
    S2 -->|"LayeredGraph"| S3["3. CrossingMinimizer"]
    S3 -->|"OrderedGraph"| S4["4. CoordinateAssigner"]
    S4 -->|"PlacedGraph"| S5["5. EdgeRouter"]
    S5 -->|"Vec<EdgeRoute>"| R["LayoutResult"]
```

### 3.3 `crates/orthel-abi/src/` & `crates/orthel-wasm/src/`

```text
crates/orthel-abi/src/
├── lib.rs          # Facade + roundtrip & adversarial OOM-safety tests
├── spec.rs         # Single source of truth for MAGIC, ABI_VERSION, NONE_U32, and record byte sizes
├── error.rs        # `AbiError` with `no_std` Display
├── cursor.rs       # Bounds-checked, OOM-safe `ByteWriter` and `ByteReader`
├── request.rs      # `encode_request` / `decode_request`
└── response.rs     # `encode_response` / `decode_response`

crates/orthel-wasm/src/
├── lib.rs          # Raw `extern "C"` WASM exports + FFI lifecycle tests
└── state.rs        # `StatusCode` constants + Rust-2024-clean `ResultStore` (`UnsafeCell`)
```

### 3.4 TypeScript Packages (`packages/`)

```text
packages/orthel/src/
├── index.ts        # Public barrel
├── types.ts        # Domain types, `DEFAULT_OPTIONS`, `LayoutRunner`, and `AsyncLayoutRunner`
├── errors.ts       # Structured `OrthelError` with machine-readable `OrthelErrorCode`
├── protocol.ts     # 1:1 mirror of `crates/orthel-abi/src/spec.rs`
├── codec.ts        # Bounds-checked `BinaryWriter`/`BinaryReader`, `encodeRequest`, `decodeRequest`, `decodeResponse`
├── engine.ts       # `OrthelEngine` (`layout`, `layoutRaw`), `initOrthel`, `toPreviousLayout`
├── svg.ts          # `pointsToSvgPath` (rounded orthogonal corners), `pointsToPolylineAttr`, `edgeMidpoint`
└── worker.ts       # `attachOrthelWorker` & `OrthelWorkerClient` (`Transferable ArrayBuffer` zero-copy)

packages/elk-compat/src/
├── index.ts        # Public barrel
├── types.ts        # ELK JSON compatibility shapes
├── options.ts      # Top-15 ELK option & port-constraint translators
└── adapter.ts      # Pure `fromElkGraph`, `applyElkResult`, and `layoutElkCompat(runner, root)`

packages/react-flow/src/
├── index.ts        # Public barrel
├── types.ts        # `FlowNodeLike`, `FlowEdgeLike`, `FlowLayoutOptions`, `FlowLayoutOutput`
├── id-registry.ts  # Cohesive `StableIdRegistry` (string <-> stable u32 IDs)
├── adapter.ts      # Pure `buildFlowGraph` and `applyFlowResult`
└── session.ts      # Stateful `FlowLayoutSession` composing `LayoutRunner` + `StableIdRegistry`
```

---

## 4. `OTHL` v1 Binary TypedArray Wire Protocol

Both `crates/orthel-abi/src/spec.rs` and `packages/orthel/src/protocol.ts` define identical named byte-size constants:

### Request Buffer Layout
| Section | Size | Fields (all little-endian) |
|---|---|---|
| Header | 24 B | `magic ("OTHL")`, `version (1)`, `node_count`, `port_count`, `edge_count`, `prev_count` |
| Options | 36 B | `direction`, `node_spacing`, `layer_spacing`, `edge_spacing`, `padding`, `group_padding`, `stability_weight`, `crossing_sweeps`, `flags` |
| Nodes | 24 B × N | `id`, `width`, `height`, `group_id`, `port_constraint`, `layer_hint` |
| Ports | 24 B × P | `id`, `node_index`, `side`, `order`, `offset_x`, `offset_y` |
| Edges | 20 B × E | `id`, `source_node`, `source_port`, `target_node`, `target_port` |
| PreviousLayout | 20 B × K | `node_id`, `x`, `y`, `layer`, `order` |

### Response Buffer Layout
| Section | Size | Fields (all little-endian) |
|---|---|---|
| Header | 48 B | `magic`, `version`, `width`, `height`, `node_count`, `port_count`, `edge_count`, `group_count`, `layer_count`, `reversed_edges`, `crossings`, `mean_displacement` |
| Nodes | 28 B × N | `id`, `x`, `y`, `width`, `height`, `layer`, `order` |
| Ports | 20 B × P | `id`, `node_index`, `side`, `x`, `y` |
| Edges | 12 B + 8 B × pts | `id`, `was_reversed`, `point_count`, `[x0, y0, ...]` |
| Groups | 20 B × G | `group_id`, `x`, `y`, `width`, `height` |

---

## 5. Extension Cookbook (How to Evolve Safely)

### Adding a New Algorithm for a Pipeline Stage (e.g., Brandes–Köpf Placement)
1. Create a single cohesive module (e.g., `crates/orthel-core/src/pipeline/placement/brandes_kopf.rs`).
2. Implement the matching trait from `pipeline/traits.rs` (e.g., `impl CoordinateAssigner for BrandesKopfPlacer`).
3. Compose via `LayoutPipeline::standard().with_coordinate_assigner(BrandesKopfPlacer)` — zero edits to other stages, zero runtime dispatch cost.
4. Run `cargo test --workspace` and `bash scripts/build-wasm.sh` to verify invariants and the `<= 160 KiB / 70 KiB gzip` budget.

### Adding a New Option or Wire Field
1. Add the field to `crates/orthel-core/src/model/options.rs` and validation in `model/validate.rs`.
2. Update `crates/orthel-abi/src/spec.rs` + `request.rs` (using the reserved `flags` slot or bumping `ABI_VERSION`).
3. Mirror the exact change in `packages/orthel/src/protocol.ts`, `types.ts`, and `codec.ts`.
4. Verify end-to-end compatibility via `pnpm test` (`packages/orthel/test/wasm.e2e.test.mjs`).

### Adding a New Canvas Adapter (e.g., Vue Flow, Svelte Flow, Web Worker)
1. Depend **only** on `orthel`'s `LayoutRunner` interface (never on concrete WASM internals).
2. Split into `types.ts` (framework shapes), `adapter.ts` (pure `from*` / `apply*` transformers), and an optional thin stateful session wrapper.
3. Add unit tests (mock `LayoutRunner`) + E2E WASM test under `packages/<name>/test/`.
