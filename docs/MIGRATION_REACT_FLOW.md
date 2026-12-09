# 5-Minute React Flow Migration Guide (`dagre` & `elkjs` → `orthel`)

Switch your React Flow (`@xyflow/react`) or Vue Flow canvas from **`dagre`** or **`elkjs`** to **`orthel`** in under 5 minutes — gaining **84 KB raw / 38 KB gzip** cold starts, **28× faster** layouts, **first-class fixed ports & 90° orthogonal routing**, **zero EPL/GPL legal friction (MIT / Apache-2.0)**, and **Mental-Map incremental stability** for AI workflow canvases.

## 1. Install

```bash
pnpm add orthel @orthel/react-flow
# Optional — only if migrating existing ELK JSON graphs 1:1:
pnpm add @orthel/elk-compat
```

## 2. Migrating from `dagre` (5-Line Drop-In)

`@orthel/react-flow` accepts classic `dagre` `rankdir` values (`"LR" | "TB" | "RL" | "BT"`) and automatically sets `sourcePosition` / `targetPosition` on every leaf node just like React Flow's official `dagre` example.

### Before (`dagre`)

```ts
import dagre from "@dagrejs/dagre";

export function getLayoutedElements(nodes, edges, direction = "LR") {
  const g = new dagre.graphlib.Graph().setDefaultEdgeLabel(() => ({}));
  g.setGraph({ rankdir: direction });
  nodes.forEach((n) => g.setNode(n.id, { width: 180, height: 64 }));
  edges.forEach((e) => g.setEdge(e.source, e.target));
  dagre.layout(g);

  return {
    nodes: nodes.map((n) => {
      const pos = g.node(n.id);
      return {
        ...n,
        sourcePosition: direction === "LR" ? "right" : "bottom",
        targetPosition: direction === "LR" ? "left" : "top",
        position: { x: pos.x - 90, y: pos.y - 32 },
      };
    }),
    edges,
  };
}
```

### After (`@orthel/react-flow`)

```ts
import orthelWasmUrl from "orthel/wasm?url"; // Vite / Webpack 5 / esbuild static asset URL
import { createReactFlowLayout } from "@orthel/react-flow";

// Instantiate once at module load (~0.5 ms compile, 38 KB gzip)
const orthel = await createReactFlowLayout(fetch(orthelWasmUrl), {
  direction: "LR",
  stabilityWeight: 0.8, // Low-churn Mental-Map updates when streaming/editing nodes
});

export function getLayoutedElements(nodes, edges, direction: "LR" | "TB" | "RL" | "BT" = "LR") {
  return orthel.layout(nodes, edges, { direction });
}
```

**What you immediately gain over `dagre`:**
- Automatic `sourcePosition` / `targetPosition` matching flow direction (disable via `assignHandlePositions: false`).
- Automatic `measured.width` / `measured.height` pickup (falls back to `width`/`height` or `180×64`).
- Real 90° obstacle-avoiding orthogonal routes stored on `edge.data.orthelPath` and `edge.data.orthelPoints`.
- Automatic sub-flow container sizing (`parentId`) and parent-relative child coordinates.
- Built-in Mental-Map stability (call `orthel.reset()` when switching to a brand-new document).

## 3. Rendering True 90° Orthogonal Edges in React Flow

React Flow's built-in `smoothstep` edge ignores node obstacles. Use `getOrthelEdgePath(edge)` to render `orthel`'s collision-free orthogonal SVG path and obstacle-free label coordinates in 15 lines:

```tsx
import { BaseEdge, EdgeLabelRenderer, getSmoothStepPath, type EdgeProps } from "@xyflow/react";
import { getOrthelEdgePath } from "@orthel/react-flow";

export function OrthelEdge(props: EdgeProps) {
  const orthel = getOrthelEdgePath(props);
  const [fallbackPath, fallbackX, fallbackY] = getSmoothStepPath(props);

  const path = orthel?.path ?? fallbackPath;
  const labelX = orthel?.labelX ?? fallbackX;
  const labelY = orthel?.labelY ?? fallbackY;

  return (
    <>
      <BaseEdge id={props.id} path={path} markerEnd={props.markerEnd} style={props.style} />
      {props.label && (
        <EdgeLabelRenderer>
          <div
            style={{
              position: "absolute",
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
              pointerEvents: "all",
            }}
          >
            {props.label}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}

// Register once on <ReactFlow edgeTypes={{ orthel: OrthelEdge }} />
```

## 4. Migrating from `elkjs`

You have two paths depending on whether you already construct ELK JSON:

### Option A: Zero-Rewrite Drop-In (`@orthel/elk-compat`)

```ts
// BEFORE:
// import ELK from "elkjs/lib/elk.bundled.js";
// const elk = new ELK();

// AFTER (~38 KB gzip instead of ~400 KB gzip, MIT/Apache-2.0 instead of EPL-2.0):
import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel } from "orthel";
import { ElkCompat } from "@orthel/elk-compat";

const engine = await initOrthel(fetch(orthelWasmUrl));
const elk = new ElkCompat(engine);

// Same async signature:
const laidOut = await elk.layout(elkJsonGraph);
```

### Option B: Direct React Flow Migration (`@orthel/react-flow`)

Skip building intermediate ELK JSON altogether — pass React Flow's `nodes` and `edges` directly to `createReactFlowLayout(...)` and gain automatic Mental-Map tracking across streaming updates.

## 5. Off-Main-Thread Web Worker (Large / 500+ Node Canvases)

For 500–2,000+ node canvases, run `orthel.wasm` in a Web Worker using zero-copy `Transferable ArrayBuffer` messaging:

```ts
// layout.worker.ts
import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel } from "orthel";
import { attachOrthelWorker } from "orthel/worker";

const engine = await initOrthel(fetch(orthelWasmUrl));
attachOrthelWorker(engine, self);
```

```ts
// canvas.ts
import { OrthelWorkerClient } from "orthel/worker";
import { AsyncFlowLayoutSession } from "@orthel/react-flow";

const worker = new Worker(new URL("./layout.worker.ts", import.meta.url), { type: "module" });
const session = new AsyncFlowLayoutSession(new OrthelWorkerClient(worker), {
  direction: "LR",
  stabilityWeight: 0.85,
});

const { nodes, edges } = await session.layout(rfNodes, rfEdges);
```

## 6. Bundler Setup Cheatsheet

| Environment | How to Load `orthel.wasm` |
|---|---|
| **Vite** | `import wasmUrl from "orthel/wasm?url"; await initOrthel(fetch(wasmUrl));` |
| **Next.js (App Router)** | Copy `node_modules/orthel/wasm/orthel.wasm` to `public/orthel.wasm` and call `initOrthel(fetch("/orthel.wasm"))` |
| **Node.js / Bun / Deno** | `import { readFileSync } from "node:fs"; import { createRequire } from "node:module"; const wasm = readFileSync(createRequire(import.meta.url).resolve("orthel/wasm")); await initOrthel(wasm);` |
| **Cloudflare Workers** | `import wasmModule from "orthel/wasm"; await initOrthel(wasmModule);` |
