---
name: orthel
description: Guide for using Orthel, a sub-50KB gzipped clean-room Rust/WASM orthogonal layered, tree, and force-directed graph layout engine with TypeScript bindings, ELK compatibility, React Flow integration, fixed-node obstacle-avoiding routing, crossing bridges, smooth layout animation, and shape-aware SVG edge clipping.
---

# Orthel Layout Engine Guide

Orthel is a deterministic, zero-JSON-overhead Rust/WASM graph layout engine (`<= 50 KB` gzipped, MIT OR Apache-2.0) built for modern web canvases (React Flow, SVG, Canvas2D, WebGL/WebGPU).

## Packages

- `orthel` — Core WASM loader (`initOrthel`, `OrthelEngine`), binary `OTHL` v1 codec, topology-adaptive `algorithm: "auto"`, fixed-node obstacle-avoiding router (`routeFixedNodes`), smooth incremental layout animation (`interpolateLayout`), SVG utilities (`pointsToSvgPath`, `pointsToSplineSvgPath`, `extractJunctionPoints`, `insertEdgeBridges`, `clipEdgeToShape`), and Web Worker bridge (`OrthelWorkerClient`).
- `@orthel/elk-compat` — Drop-in ELK JSON adapter (`OrthelElk`) supporting `elk.direction`, `elk.port.side`, clockwise `elk.port.index`, nested compound children, and edge labels.
- `@orthel/react-flow` — React Flow v11/v12 adapter (`layoutReactFlow`, `routeReactFlowEdges`, `getOrthelEdgePath`) with automatic handle-to-port mapping, 60fps drag-time obstacle-avoiding routing, shape-aware edge clipping, and Mental-Map incremental layout preservation.

## Quick Start (`orthel`)

```ts
import { initOrthel, pointsToSvgPath, toPreviousLayout } from "orthel";
import wasmUrl from "orthel/wasm/orthel.wasm?url";

const engine = await initOrthel(fetch(wasmUrl));

const result = engine.layout(
  {
    nodes: [
      { id: 1, width: 160, height: 64 },
      { id: 2, width: 160, height: 64 },
      { id: 3, width: 160, height: 64 },
    ],
    edges: [
      { id: 10, sourceNode: 0, targetNode: 1 },
      { id: 11, sourceNode: 0, targetNode: 2 },
    ],
  },
  {
    direction: "right",
    algorithm: "auto", // selects "tree" | "layered" | "force" from graph topology
    nodeSpacing: 32,
    layerSpacing: 64,
  },
);

// Render orthogonal SVG paths with 8px rounded corners
for (const edge of result.edges) {
  const d = pointsToSvgPath(edge.points, 8);
}

// Preserve Mental-Map on the next incremental edit
const previousLayout = toPreviousLayout(result);
```

## Choosing a Layout Algorithm

Pass `algorithm` in `OrthelOptions`:

- `"layered"` (default) — Sugiyama layered orthogonal layout (Network Simplex layering, barycenter crossing minimization, Brandes–Köpf + shape-first bend refinement, orthogonal channel routing). Required for compound groups, fixed ports, edge labels, and layer hints.
- `"tree"` — Linear-time Reingold–Tilford tidy tree layout for pure directed trees/forests.
- `"force"` — Fruchterman–Reingold force-directed layout for cyclic / non-hierarchical meshes.
- `"auto"` — Runs `selectAutoAlgorithm(graph)` in $O(V + E)$ to pick `"tree"`, `"layered"`, or `"force"` automatically.

## High-FPS Interactive Node Dragging (`routeFixedNodes`)

When a user drags nodes on a canvas and you want edges to reroute around fixed-position boxes without moving any nodes:

```ts
import { routeFixedNodes } from "orthel";

const routes = routeFixedNodes(
  [
    { id: 1, x: 40, y: 80, width: 140, height: 60 },
    { id: 2, x: 240, y: 80, width: 140, height: 60 },
    { id: 3, x: 440, y: 80, width: 140, height: 60 },
  ],
  [{ id: 100, sourceNode: 1, targetNode: 3 }],
  { margin: 16, bendPenalty: 48, segmentSpacing: 10 },
);
```

## Shape-Aware SVG Edge Clipping (`clipEdgeToShape`)

Layout engines route to rectangular bounding boxes. For diamond decision nodes, ellipses, or stadium pills, clip endpoints cleanly to the exact geometric contour before rendering arrowheads:

```ts
import { clipEdgeToShape, pointsToSvgPath } from "orthel";

const clipped = clipEdgeToShape(edge.points, "diamond", targetNodeBox, "target");
const d = pointsToSvgPath(clipped, 8);
```

Supported shapes: `"rect" | "diamond" | "ellipse" | "pill"`.

## Port Ordering Convention

- Core `orthel` and `@orthel/react-flow`: `port.order` is **screen-ascending** (`NORTH`/`SOUTH` left → right; `EAST`/`WEST` top → bottom).
- `@orthel/elk-compat`: `elk.port.index` follows the **ELK clockwise specification** (`NORTH` left → right, `EAST` top → bottom, `SOUTH` right → left, `WEST` bottom → top) and is automatically converted by the adapter.

## Zero-GC Canvas2D / WebGL / WebGPU Mode

For 500+ node graphs, call `engine.layoutView(graph, options)` to read dense `Float32Array`/`Uint32Array` TypedArrays directly out of WASM linear memory without allocating per-point JS objects.
