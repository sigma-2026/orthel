# `@orthel/react-flow`

First-class React Flow (`@xyflow/react`) and Vue Flow layout adapter for [`orthel`](https://github.com/sigma-2026/orthel#readme) — **151.2 KiB raw / 67.7 KiB gzip**, **MIT**, with automatic **Mental-Map incremental stability**.

## Install

For the source alpha, follow the [build and packaging guide](https://github.com/sigma-2026/orthel/blob/main/docs/RELEASE.md). After a registry release, select its explicit version:

```bash
pnpm add orthel@0.1.0-alpha.0 @orthel/react-flow@0.1.0-alpha.0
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
  if (props.data?.orthelPath === "") return null; // blocked port: wait for a legal route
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

See the full **[5-Minute React Flow Migration Guide](https://github.com/sigma-2026/orthel/blob/main/docs/MIGRATION_REACT_FLOW.md)** for `dagre`/`elkjs` before-and-after examples, sub-flow groups, Web Worker setup, and bundler configuration.

## Drag without moving the rest of the canvas

Keep one `FlowRoutingSession` per document. On React Flow 13, the change object has an
`applyTo(nodes)` method. Pass the resulting nodes and current edges to the session.
This uses node-local measured handle bounds, including the actual handle size:

```ts
const routes = new FlowRoutingSession(); // import from "@orthel/react-flow"
const dragOptions = {
  getHandleBounds(nodeId: string, role: "source" | "target", id: string | null) {
    return instance.getInternalNode(nodeId)?.internals.handleBounds?.[role]
      ?.find(handle => (handle.id ?? null) === id);
  },
};
const nextNodes = changes.applyTo(nodes);
const nextEdges = routes.route(nextNodes, edges, dragOptions);
```

The session reuses unaffected edge objects for immutable inputs. Moving an unrelated
obstacle across an old segment invalidates that route. A moved edge first tries to keep its
interior bends; measured handle coordinates, exit direction and obstacles take precedence.
Pass the same `nodeOrigin` as the canvas when nodes use a non-default origin; per-node
`origin` overrides it. For nested nodes the handle coordinates are relative to the
parent's top-left in world space. A blocked port returns an empty
path rather than drawing through an obstacle; it is retried after geometry changes.
For nested flows, supply parent-relative positions (top-left origin). Containers are
permeable. A cached route need not become shorter when an obstacle moves away.
Use `routes.reset()` on document switches or when requesting a fresh global pass.

## Stream an Agent workflow

```ts
import { createFlowStream } from "@orthel/react-flow";

const stream = createFlowStream({
  read: () => canvas.getState(), // { nodes, edges }, including last published positions
  layout: (nodes, edges) => layouter.layout(nodes, edges),
  publish: ({ nodes, edges }) => canvas.setState({ nodes, edges }),
  nonGeometricPath: path => /^\/nodes\/\d+\/data\/status$/.test(path),
  options: { direction: "LR", ...dragOptions },
});
// In the AG-UI state-event handler, FIRST apply the snapshot or RFC 6902 delta
// using the application's state store. Then pass the original event:
stream.notify(event);
// On unmount or switch to another document: stream.reset(); layouter.resetAll();
```

The stream coalesces edits until the next animation frame. An append-only delta
(`add /nodes/-` or `add /edges/-`) on a flat branch keeps existing node positions
and reuses unblocked edges. New chains can rejoin existing steps. If the gap is too
small, the branch can run beside the join and return to it; it does not push old
nodes apart. New boxes also avoid the old routed segments. Snapshots, indexed
inserts, geometry replacements, deletions, nested groups or directed cycles use
the supplied layout callback. On an `AsyncFlowLayoutSession`, calling `reset()`
or `resetAll()` rejects pending results from before the reset with `AbortError`.
Whitelist only display fields that cannot resize nodes; measured size changes require
layout. The host owns patch application and the layout callback's history. No AG-UI
runtime dependency or wire-protocol change is required.
