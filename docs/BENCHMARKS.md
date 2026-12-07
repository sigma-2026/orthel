# Benchmark Methodology (`docs/BENCHMARKS.md`)

Traditional graph-layout benchmarks only measure **warm-loop compute time** after 100+ iterations on a desktop CPU. While warm speed matters, real web applications are dominated by **bundle download, WASM compilation/instantiation, and visual stability during interactive edits**.

`orthel` benchmarks three end-to-end metrics that reflect real modern canvas workloads:

## 1. Bundle Size (Raw & Gzipped)

Automated via `benchmarks/scripts/check-wasm-size.mjs` on every CI run:

| Engine | Uncompressed | Gzipped | Hard Budget |
|---|---|---|---|
| `orthel` (`orthel.wasm`) | **< 100 KB** | **< 40 KB** | Enforced in CI |
| `dagre` (pure JS, no fixed ports/ortho) | ~40–60 KB | ~15–20 KB | — |
| `elkjs` (GWT transpiled JS) | ~1.4 MB | ~400 KB | — |
| `@openedges/elk-layout` (WASM) | ~5.4 MB | ~1.6 MB | — |

## 2. Cold-Start Time-to-Interactive (Cold-Start TTI)

Measures total wall-clock time from a cold browser load to the first rendered 200-node orthogonal workflow graph:

$$\text{Cold-Start TTI} = T_{\text{fetch}} + T_{\text{WASM compile \& instantiate}} + T_{\text{first 200-node layout}}$$

- **Environment**: Simulated Fast 4G network (1.6 Mbps downlink, 150 ms RTT) + 4× mobile CPU throttling in real Headless Chromium (`pnpm run bench:browser` / `benchmarks/scripts/bench-browser-tti.mjs`).
- **Why it matters**: A 5.4 MB WASM payload incurs seconds of network transfer and compilation overhead before the first frame paints, whereas a `< 100 KB` `.wasm` downloads, instantiates, and lays out 200 nodes in ~360 ms total on Fast 4G.

### Latest Measured Headless Chromium Results (200 nodes / 298 edges)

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
