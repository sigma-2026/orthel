# orthel

[简体中文](README.zh-CN.md) · [Try the playground](https://sigma-2026.github.io/orthel/) · [Browse the Bench atlas](https://sigma-2026.github.io/orthel-bench/) · [MIT](LICENSE) · **Source alpha: 0.1.0-alpha.0**

Orthogonal graph layout for workflow editors. Drag a node and routes stay attached to its measured handles. Append a branch to a flat workflow and existing steps keep their positions. Use the Rust core natively, or run it in a browser through a small WebAssembly module.

[![Research agent: a planner branches to three tools and rejoins at the answer](assets/hero-banner.svg)](https://sigma-2026.github.io/orthel/)

| What the user does | API | What changes |
|---|---|---|
| Opens a graph or requests a new layout | `OrthelEngine.layout` / `FlowLayoutSession` | Places nodes and routes edges; previous positions can guide a new layout. |
| Drags a node on a React Flow canvas | `FlowRoutingSession.route` | Keeps positions and unaffected edge objects. A blocked handle can temporarily have no route. |
| Streams a new flat DAG branch | `createFlowStream` | Pins existing nodes on supported appends. Cycles, nested changes and geometry replacements use the host's full layout. |

Try one of eight workflows. In **Research agent**, drag a tool to measure how many routes keep their shape, or choose **Add node** to see how many existing steps stay in place. The [release pipeline](https://sigma-2026.github.io/orthel/?patch=release) fans out to three checks; the [review cycle](https://sigma-2026.github.io/orthel/?patch=review) sends changes back to drafting. [Field notes](https://sigma-2026.github.io/orthel/#field-notes) compare width, crossings and bends on the same DAG.

## Run the playground from source

Use Node 22, pnpm 8.15.3, Rust via rustup (the repository pins the toolchain), and Binaryen **134** (`wasm-opt --version`). On Linux CI we install the [checksum-verified Binaryen build](scripts/install-binaryen-linux.sh). The source checkout does not contain generated WASM.

```sh
git clone https://github.com/sigma-2026/orthel.git
cd orthel
pnpm install --frozen-lockfile
pnpm build
pnpm build:site
python3 -m http.server 4173 --directory dist-site
```

Open <http://localhost:4173>. To try the SDK before the first registry release, [build and install the local packages](docs/RELEASE.md#rehearse-the-packages). Maintainers can [rehearse or publish an alpha through GitHub Actions](docs/RELEASE.md#registry-alpha-releases). After installing the SDK in Node:

```js
import { initOrthel } from "orthel";

const engine = await initOrthel();
const { nodes, edges } = engine.layout({
  nodes: [{ id: 0, width: 100, height: 40 }, { id: 1, width: 100, height: 40 }],
  edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
});
console.log(nodes.length, edges[0].points); // 2 nodes and the routed polyline
```

## Measurements and limits

| Evidence | Result | Scope |
|---|---:|---|
| Baseline WASM | 151.15 KiB raw / 67.74 KiB gzip | Budget: 160 / 70 KiB; optional SIMD is a separate export. |
| Local drag routing | 3.4 ms P95 | Desktop Chromium, React Flow 13, 1,024 fixed nodes / 1,984 edges, 38 updates. Median 1,980 edge objects reused. This measures routing, not frame presentation. |
| Default bends | 96 of 118 graphs improved; 22 tied | Versus the preceding layout on synthetic DAGs. Total bends −4.0%; no graph gained crossings, node span or total line length. |
| Free attachment faces | Total bends −13.9% | Use only when the node has no required handle face. Full layout can take longer. |

![Actual same-scale before and after layout; red routes have fewer bends](docs/bends-default-before-after.svg)

[Measurements and methodology](docs/BENCHMARKS.md) · [DAG bend report](docs/DAG-BENDS-2026-12-09.zh-CN.md) · [Independent verification](https://github.com/sigma-2026/orthel-bench)

The quality refinement applies to ordinary DAG components up to 160 real nodes / 240 edges. Larger or constrained graphs still lay out. The measured editing paths do not establish a latency bound for every device. Keep the previous drawing available when trialing the alpha; see the [rollout guide](docs/RELEASE.md#production-trial).

## Choose an entry point

| Need | Start here |
|---|---|
| Rust or browser SDK architecture, binary protocol | [Architecture](docs/ARCHITECTURE.md) · [SDK](packages/orthel/README.md) |
| React Flow handles, drag sessions, Worker or Agent appends | [Adapter examples](packages/react-flow/README.md) · [Migration guide](docs/MIGRATION_REACT_FLOW.md) |
| Existing ELK-shaped JSON inputs | [Optional compatibility adapter](packages/elk-compat/README.md); supports a documented subset, without pixel-parity guarantees. |
| Contribute or report an issue | [Contributing](CONTRIBUTING.md) · [Clean-room policy](CLEAN_ROOM.md) · [Security](SECURITY.md) |

The Rust core and ABI have no third-party crate dependencies and support `no_std + alloc`. Project code is distributed under the [MIT License](LICENSE).
