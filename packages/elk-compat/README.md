# `@orthel/elk-compat`

Thin, opt-in TypeScript adapter translating Top-15 ELK-shaped JSON graph options, recursive nested compound groups, fixed ports (`FIXED_ORDER` / `FIXED_SIDE` / `FIXED_POS` / `FIXED_RATIO`), hyperedges, and edge labels to [`orthel`](https://github.com/sigma-2026/orthel#readme) for migration of supported options.

## Install

For the source alpha, follow the [build and packaging guide](https://github.com/sigma-2026/orthel/blob/main/docs/RELEASE.md). After a registry release, select its explicit version:

```bash
pnpm add orthel@0.1.0-alpha.0 @orthel/elk-compat@0.1.0-alpha.0
```

## Layout an ELK-shaped graph

```ts
import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel } from "orthel";
import { ElkCompat } from "@orthel/elk-compat";

const engine = await initOrthel(fetch(orthelWasmUrl));
const elk = new ElkCompat(engine);

// Same async API shape as `new ELK().layout(graph)`
const laidOut = await elk.layout({
  id: "root",
  layoutOptions: {
    "elk.direction": "RIGHT",
    "elk.spacing.nodeNode": 32,
    "elk.layered.spacing.nodeNodeBetweenLayers": 64,
    "elk.padding": "[top=36,left=20,bottom=20,right=20]",
  },
  children: [
    { id: "n1", width: 140, height: 48 },
    { id: "n2", width: 140, height: 48 },
  ],
  edges: [{ id: "e1", sources: ["n1"], targets: ["n2"] }],
});
```

## Supported ELK Options (Top-15 Core)

- `elk.direction` (`RIGHT`, `DOWN`, `LEFT`, `UP`)
- `elk.algorithm` (`layered`, `mrtree`, `force`)
- `elk.layered.layering.strategy` (`NETWORK_SIMPLEX`, `LONGEST_PATH`)
- `elk.layered.nodePlacement.strategy` (`BRANDES_KOEPF`, `SIMPLE`)
- `elk.spacing.nodeNode`, `elk.layered.spacing.nodeNodeBetweenLayers`, `elk.spacing.edgeEdge`
- `elk.padding` (scalar or `[top=...,left=...,bottom=...,right=...]`)
- `elk.aspectRatio`, `elk.nodeSize.minimum`, `elk.layered.considerModelOrder.strategy`
- `elk.portConstraints` (`FREE`, `FIXED_SIDE`, `FIXED_ORDER`, `FIXED_POS`, `FIXED_RATIO`), `elk.port.side`, `elk.port.index`
- `elk.edgeLabels.placement` (`CENTER`, `HEAD`, `TAIL`)

For React Flow apps, consider migrating directly to **`@orthel/react-flow`** to skip ELK JSON construction and enable automatic Mental-Map stability — see the [5-Minute React Flow Migration Guide](https://github.com/sigma-2026/orthel/blob/main/docs/MIGRATION_REACT_FLOW.md).
