# `orthel`

Clean-room, **MIT / Apache-2.0**, **sub-100KB** orthogonal layered graph layout engine in Rust/WASM — built for modern web canvases (React Flow, Vue Flow, AI Agent workflows, diagrams) and zero-dependency Rust apps.

- **84.1 KB raw / 37.95 KB gzip** baseline WebAssembly MVP binary (optional `orthel/wasm-simd` build included)
- **28× median speedup** vs `elkjs` (1,000 nodes in ~11 ms, 2,000 nodes in ~33 ms)
- **Zero-JSON `OTHL` v1 TypedArray ABI** + `layoutView()` zero-copy SoA API
- **First-class fixed ports, nested compound groups, obstacle-avoiding 90° routing, edge labels, and Mental-Map stability**

## Install

```bash
pnpm add orthel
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
| `orthel/wasm` | Baseline MVP `orthel.wasm` binary (84 KB raw / 38 KB gzip) |
| `orthel/wasm-simd` | Optional `simd128` `orthel-simd.wasm` binary |

## Ecosystem Packages

- **`@orthel/react-flow`**: Drop-in React Flow / Vue Flow adapter (`createReactFlowLayout`, `FlowLayoutSession`, `getOrthelEdgePath`) — see the [5-Minute React Flow Migration Guide](../../docs/MIGRATION_REACT_FLOW.md).
- **`@orthel/elk-compat`**: Thin Top-15 ELK JSON adapter (`ElkCompat`, `layoutElkCompat`) for effortless `elkjs` migration.
