#!/usr/bin/env node
/**
 * Automated Performance, Quality & Mental-Map Churn Benchmark Harness for `orthel`.
 *
 * Measures:
 * 1. WASM binary size (Raw & Gzipped) + cold WebAssembly compile/instantiate latency.
 * 2. End-to-end TS -> OTHL v1 -> WASM -> TS layout latency across 10 / 50 / 200 / 500 nodes.
 * 3. Layout quality metrics (crossings, total orthogonal bends, total edge length).
 * 4. Mental-Map incremental churn (`stabilityWeight: 0.0` vs `0.80`) on a 50-node workflow edit.
 */

import "../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

const { initOrthel, toPreviousLayout } = await import("orthel");

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const WASM_PATH = path.join(ROOT, "packages/orthel/wasm/orthel.wasm");

if (!fs.existsSync(WASM_PATH)) {
  console.error("[bench] orthel.wasm not found. Run `bash scripts/build-wasm.sh` first.");
  process.exit(1);
}

function makeRng(seed) {
  let state = BigInt(seed);
  return () => {
    state ^= (state << 13n) & 0xffffffffffffffffn;
    state ^= state >> 7n;
    state ^= (state << 17n) & 0xffffffffffffffffn;
    return Number(state & 0xffffffffn) / 0x100000000;
  };
}

function generateLayeredWorkflow(nodeCount, seed = 42) {
  const rand = makeRng(seed);
  const nodes = [];
  const edges = [];
  for (let i = 0; i < nodeCount; i++) {
    nodes.push({
      id: i + 1,
      width: 120 + Math.floor(rand() * 60),
      height: 44 + Math.floor(rand() * 24),
    });
  }
  let eid = 0;
  for (let i = 0; i < nodeCount; i++) {
    const fanout = 1 + Math.floor(rand() * 2);
    for (let k = 0; k < fanout; k++) {
      const jump = 1 + Math.floor(rand() * Math.min(6, Math.max(1, nodeCount - i - 1)));
      const target = i + jump;
      if (target < nodeCount) {
        edges.push({ id: eid++, sourceNode: i, targetNode: target });
      }
    }
  }
  return { nodes, edges };
}

function measureEdgeMetrics(result) {
  let bends = 0;
  let totalLength = 0;
  for (const e of result.edges) {
    bends += Math.max(0, e.points.length - 2);
    for (let i = 0; i < e.points.length - 1; i++) {
      const a = e.points[i];
      const b = e.points[i + 1];
      totalLength += Math.abs(b.x - a.x) + Math.abs(b.y - a.y);
    }
  }
  return { bends, totalLength };
}

const rawBytes = fs.readFileSync(WASM_PATH);
const gzipBytes = zlib.gzipSync(rawBytes, { level: 9 });

const t0 = performance.now();
const engine = await initOrthel(rawBytes);
const coldInitMs = performance.now() - t0;

console.log("=== orthel Benchmark Report ===");
console.log(
  `WASM Artifact : ${(rawBytes.byteLength / 1024).toFixed(2)} KB raw / ${(gzipBytes.byteLength / 1024).toFixed(2)} KB gzip`,
);
console.log(`Cold Compile  : ${coldInitMs.toFixed(2)} ms\n`);

console.log("| Nodes | Edges | Avg Time (ms) | Layers | Crossings | Total Bends | Edge Length |");
console.log("|------:|------:|--------------:|-------:|----------:|------------:|------------:|");

for (const n of [10, 50, 200, 500]) {
  const graph = generateLayeredWorkflow(n, 1000 + n);
  // Warmup
  const sample = engine.layout(graph, { direction: "right" });
  const runs = n <= 50 ? 20 : n <= 200 ? 10 : 5;
  const start = performance.now();
  for (let r = 0; r < runs; r++) {
    engine.layout(graph, { direction: "right" });
  }
  const avgMs = (performance.now() - start) / runs;
  const { bends, totalLength } = measureEdgeMetrics(sample);

  console.log(
    `| ${String(n).padStart(5)} | ${String(graph.edges.length).padStart(5)} | ${avgMs
      .toFixed(2)
      .padStart(13)} | ${String(sample.metrics.layerCount).padStart(6)} | ${String(
      sample.metrics.crossings,
    ).padStart(9)} | ${String(bends).padStart(11)} | ${totalLength.toFixed(0).padStart(11)} |`,
  );
}

// Mental-Map Incremental Churn Comparison on a 50-node graph
const base50 = generateLayeredWorkflow(50, 2026);
const initial = engine.layout(base50, { direction: "down", stabilityWeight: 0.0 });
const mutated = {
  nodes: [...base50.nodes, { id: 999, width: 140, height: 48 }],
  edges: [...base50.edges, { id: 999, sourceNode: 12, targetNode: 50 }],
  previousLayout: toPreviousLayout(initial),
};
const stateless = engine.layout(mutated, { direction: "down", stabilityWeight: 0.0 });
const mentalMap = engine.layout(mutated, { direction: "down", stabilityWeight: 0.8 });

console.log("\n=== Incremental Mental-Map Churn (50 -> 51 nodes) ===");
console.log(
  `Stateless (stabilityWeight=0.00): meanDisplacement = ${stateless.metrics.meanDisplacement.toFixed(2)} px`,
);
console.log(
  `MentalMap (stabilityWeight=0.80): meanDisplacement = ${mentalMap.metrics.meanDisplacement.toFixed(2)} px`,
);
