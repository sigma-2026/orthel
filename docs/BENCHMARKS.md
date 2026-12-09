# Benchmark Methodology (`docs/BENCHMARKS.md`)

Traditional graph-layout benchmarks only measure **warm-loop compute time** after 100+ iterations on a desktop CPU. While warm speed matters, real web applications are dominated by **bundle download, WASM compilation/instantiation, and visual stability during interactive edits**.

`orthel` benchmarks three end-to-end metrics that reflect real modern canvas workloads:

## 1. Bundle Size (Raw & Gzipped)

Automated via `benchmarks/scripts/check-wasm-size.mjs` on every CI run:

| Engine | Uncompressed | Gzipped | Hard Budget |
|---|---|---|---|
| `orthel` (`orthel.wasm`) | **<= 160 KiB (~151.2 KiB)** | **<= 70 KiB (~67.7 KiB)** | Enforced in CI (`160 KiB / 70 KiB`) |
| `dagre` (pure JS, no fixed ports/ortho) | ~40–60 KB | ~15–20 KB | — |
| `elkjs` (GWT transpiled JS) | ~1.4 MB | ~400 KB | — |
| `@openedges/elk-layout` (WASM) | ~5.4 MB | ~1.6 MB | — |

## 2. Cold-Start Time-to-Interactive (Cold-Start TTI)

Measures total wall-clock time from a cold browser load to the first rendered 200-node orthogonal workflow graph:

$$\text{Cold-Start TTI} = T_{\text{fetch}} + T_{\text{WASM compile \& instantiate}} + T_{\text{first 200-node layout}}$$

- **Environment**: Simulated Fast 4G network (1.6 Mbps downlink, 150 ms RTT) + 4× mobile CPU throttling in real Headless Chromium (`pnpm run bench:browser` / `benchmarks/scripts/bench-browser-tti.mjs`).
- **Why it matters**: A 5.4 MB WASM payload incurs seconds of network transfer and compilation overhead before the first frame paints. The historical 37.9 KB artifact took ~360 ms in the Fast 4G simulation below. Re-measure before quoting this for another build.

### Historical Headless Chromium Results (37.9 KB gzip artifact) (200 nodes / 298 edges)

| Profile | Fetch (ms) | WASM Init (ms) | 1st 200-Node Layout (ms) | Total Cold-Start TTI (ms) |
|---|---:|---:|---:|---:|
| Desktop (Unthrottled) | 1.60 | 0.30 | 2.10 | **3.90** |
| Fast 4G + 4× CPU | 352.30 | 0.90 | 7.60 | **361.20** |

Fast 4G wire-transfer lower bounds measured in the same headless Chromium session (excluding parse/compile/layout):
- `orthel.wasm` (37.9 KB gzip) **full TTI**: **361.20 ms** (fetch + WASM init + first 200-node layout)
- `400 KB` gzip bundle class (~1.4 MB JS) fetch-only lower bound: **2,125.50 ms**
- `1.6 MB` gzip bundle class (~5.4 MB WASM) fetch-only lower bound: **7,982.00 ms**

## 3. Incremental Layout Churn (Mental-Map Stability)

Measures visual stability when a user or AI Agent streams a single new node into an existing 50-node canvas:

$$\text{Mean Displacement} = \frac{1}{|V_{\text{prev}}|} \sum_{v \in V_{\text{prev}}} \sqrt{(x'_v - x_v)^2 + (y'_v - y_v)^2}$$

- Compares `orthel` (with `previousLayout` + `stabilityWeight = 0.65`) against stateless full-recompute engines (`elkjs`, `@openedges/elk-layout`).
- Reported directly in `LayoutResult.metrics.meanDisplacement`.

## 4. Ultra-Large Graph Scaling & Network Simplex Impact (`pnpm run bench`)

Measured end-to-end (TS -> `OTHL` v1 -> `orthel.wasm` **<= 160 KiB raw / <= 70 KiB gzip** -> TS):

| Nodes | Edges | Avg Time (ms) | Layers | Crossings | Total Bends | Total Edge Length |
|------:|------:|--------------:|-------:|----------:|------------:|------------------:|
|    10 |    13 |          0.09 |      6 |         0 |          14 |             1,675 |
|    50 |    76 |          0.42 |     17 |        13 |         100 |            16,883 |
|   200 |   298 |          1.53 |     69 |        57 |         438 |            61,025 |
|   500 |   744 |          4.24 |    177 |       113 |       1,016 |           154,973 |
| 1,000 | 1,510 |         10.82 |    356 |       249 |       2,152 |           335,394 |
| 2,000 | 2,988 |         32.58 |    744 |       404 |       4,260 |           707,923 |

- **Network Simplex vs Longest Path (500 nodes / 744 edges)**: Crossings drop from `559` -> **`113` (-79.8%)**; total edge length drops from `1,640,295 px` -> **`154,973 px` (-90.6%)**; latency drops from `17.64 ms` -> **`4.12 ms` (4.28× faster)**.
- **Multi-Algorithm 1,000-Node Latency**: `tree` **6.41 ms**, `layered` **11.28 ms** (sub-60fps frame), `force` **34.42 ms** (zero-alloc spatial hash grid).
- **Segregated `O(1)` WASM Allocator Stress (2,000 nodes, LongestPath ~70k dummy nodes)**: `32,252 ms` -> **`349 ms` (92× speedup)**.
- **Zero-Copy TypedArray View API (`layoutView()` / `decodeResponseView()`, 2,000 nodes / 10,236 polyline points)**: Pure decode drops from `0.271 ms` -> **`0.062 ms` (4.34× faster)** with **zero** `{ x, y }` JS point object allocations.

The [December 2026 assessment](ASSESSMENT-2026-12-09.zh-CN.md) includes a React Flow 13
drag trace, an end-to-end SDK benchmark, the compact tree experiment, and an independent
DAG quality comparison. Its numbers refer to the current baseline WASM build.

[2026-12-09: ordinary DAG quality, fixed-node branch insertion and real React Flow dragging](DAG-AND-EDITING-2026-12-09.zh-CN.md). This compares the default layout to the frozen previous WASM and includes tradeoffs in timing, bends and height.

[118-DAG bend regression: default faces and optional free faces](DAG-BENDS-2026-12-09.zh-CN.md).
