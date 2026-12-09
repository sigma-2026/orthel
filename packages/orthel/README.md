# `orthel`

Clean-room, **MIT**, **compact** orthogonal layered graph layout engine in Rust/WASM — built for modern web canvases (React Flow, Vue Flow, AI Agent workflows, diagrams) and zero-dependency Rust apps.

- **151.2 KiB raw / 67.7 KiB gzip** baseline WebAssembly MVP binary (optional `orthel/wasm-simd` build included)
- For fewer turns on unconstrained DAGs, the default preserves the normal entry and exit faces. Set `portConstraint: "free"` on individual nodes only when a side connection is allowed. See the [bend measurements and example](https://github.com/sigma-2026/orthel/blob/main/docs/DAG-BENDS-2026-12-09.zh-CN.md).
- Bounded refinement for ordinary DAGs trades layout time for fewer routed crossings and a smaller node span. See the [quality and timing measurements](https://github.com/sigma-2026/orthel/blob/main/docs/DAG-AND-EDITING-2026-12-09.zh-CN.md).
- **Zero-JSON `OTHL` v1 TypedArray ABI** + `layoutView()` zero-copy SoA API
- **First-class fixed ports, nested compound groups, obstacle-avoiding 90° routing, edge labels, and Mental-Map stability**

## Install

For the source alpha, follow the [build and packaging guide](https://github.com/sigma-2026/orthel/blob/main/docs/RELEASE.md). After a registry release, select its explicit version:

```bash
pnpm add orthel@0.1.0-alpha.0
```

## Quick Start

```ts
import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel, pointsToSvgPath, toPreviousLayout } from "orthel";

const engine = await initOrthel(fetch(orthelWasmUrl));

const result = engine.layout(
  {
    nodes: [
      { id: 0, width: 160, height: 56 },
      { id: 1, width: 180, height: 56 },
    ],
    edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
  },
  { direction: "right", stabilityWeight: 0.75 },
);

const svgPath = pointsToSvgPath(result.edges[0].points, 8);
const previousLayout = toPreviousLayout(result); // Feed into next edit for Mental-Map stability
```

## Subpath Exports

| Import | Contents |
|---|---|
| `orthel` | `initOrthel`, `OrthelEngine`, `toPreviousLayout`, `encodeRequest`, `decodeResponse`, `decodeResponseView`, SVG helpers |
| `orthel/worker` | `OrthelWorkerClient`, `attachOrthelWorker` (zero-copy `Transferable ArrayBuffer` RPC) |
| `orthel/svg` | `pointsToSvgPath`, `pointsToSplineSvgPath`, `pointsToPolylineAttr`, `extractJunctionPoints`, `edgeMidpoint` |
| `orthel/codec` | Standalone `OTHL` v1 binary encoder/decoder |
| `orthel/wasm` | Baseline MVP `orthel.wasm` binary (151.2 KiB raw / 67.7 KiB gzip) |
| `orthel/wasm-simd` | Optional `simd128` `orthel-simd.wasm` binary |

## Ecosystem Packages

- **`@orthel/react-flow`**: Drop-in React Flow / Vue Flow adapter (`createReactFlowLayout`, `FlowLayoutSession`, `getOrthelEdgePath`) — see the [5-Minute React Flow Migration Guide](https://github.com/sigma-2026/orthel/blob/main/docs/MIGRATION_REACT_FLOW.md).
- **`@orthel/elk-compat`**: Thin Top-15 ELK JSON adapter (`ElkCompat`, `layoutElkCompat`) for effortless `elkjs` migration.

For an initial tree with unordered siblings, use
`{ algorithm: "tree", placementStrategy: "compact" }`. The engine tests sibling swaps
using node dimensions and keeps the ordinary layout if the whole forest would not
become narrower across the flow axis. A previous layout, fixed model order, any
ports, groups, or non-tree edges disable the search. Stable sibling order takes
precedence over a tighter drawing during incremental edits.
