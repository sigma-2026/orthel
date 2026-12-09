# `@orthel/react-flow`

First-class React Flow (`@xyflow/react`) and Vue Flow layout adapter for [`orthel`](../../README.md) — **84 KB raw / 38 KB gzip**, **MIT / Apache-2.0**, **28× faster than `elkjs`**, with automatic **Mental-Map incremental stability**.

## Install

```bash
pnpm add orthel @orthel/react-flow
```

## 5-Minute Quick Start (Drop-In `dagre` Replacement)

```ts
import orthelWasmUrl from "orthel/wasm?url";
import { createReactFlowLayout } from "@orthel/react-flow";

const orthel = await createReactFlowLayout(fetch(orthelWasmUrl), {
  direction: "LR",       // Accepts "LR"|"TB"|"RL"|"BT" or "right"|"down"|"left"|"up"
  stabilityWeight: 0.8,  // Low-churn Mental-Map updates when streaming/editing nodes
});

// Auto-sets `position`, `sourcePosition`, `targetPosition`, sub-flow container sizes,
// and obstacle-free orthogonal paths on `edge.data.orthelPath`.
const { nodes, edges } = orthel.layout(rfNodes, rfEdges);
```

## Custom 90° Orthogonal Edge Component

```tsx
import { BaseEdge, EdgeLabelRenderer, getSmoothStepPath, type EdgeProps } from "@xyflow/react";
import { getOrthelEdgePath } from "@orthel/react-flow";

export function OrthelEdge(props: EdgeProps) {
  const info = getOrthelEdgePath(props);
  const [fallbackPath, fx, fy] = getSmoothStepPath(props);
  return (
    <>
      <BaseEdge id={props.id} path={info?.path ?? fallbackPath} markerEnd={props.markerEnd} />
      {props.label && (
        <EdgeLabelRenderer>
          <div style={{ position: "absolute", transform: `translate(-50%, -50%) translate(${info?.labelX ?? fx}px, ${info?.labelY ?? fy}px)` }}>
            {props.label}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}
```

## Key APIs

| Export | Purpose |
|---|---|
| `createReactFlowLayout(wasmSource, defaults?)` | One-line async factory returning `{ layout, reset, resetAll, engine, session }` |
| `layoutReactFlow(engineOrSession, nodes, edges, opts?)` | Drop-in synchronous layout call (stateful with `FlowLayoutSession`, stateless with `OrthelEngine`) |
| `FlowLayoutSession` | Stateful Mental-Map controller with `reset()` / `resetAll()` |
| `AsyncFlowLayoutSession` | Off-main-thread controller backed by `OrthelWorkerClient` |
| `getOrthelEdgePath(edge)` | Extracts `{ path, labelX, labelY, points, wasReversed }` for custom React Flow edges |

See the full **[5-Minute React Flow Migration Guide](../../docs/MIGRATION_REACT_FLOW.md)** for `dagre`/`elkjs` before-and-after examples, sub-flow groups, Web Worker setup, and bundler configuration.
