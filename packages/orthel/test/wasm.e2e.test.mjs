import "../../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const { initOrthel, toPreviousLayout, OrthelError } = await import("orthel");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../wasm/orthel.wasm",
);

function assertStrictlyOrthogonal(points) {
  assert.ok(points.length >= 2, "edge must have at least 2 points");
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i];
    const b = points[i + 1];
    const dx = Math.abs(a.x - b.x);
    const dy = Math.abs(a.y - b.y);
    assert.ok(dx < 1e-2 || dy < 1e-2, `non-orthogonal segment: (${a.x},${a.y}) -> (${b.x},${b.y})`);
  }
}

test(
  "E2E Rust/WASM <-> TypeScript layout contract (DAG, ports, groups, mental-map, validation)",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const wasmBytes = fs.readFileSync(WASM_PATH);
    const engine = await initOrthel(wasmBytes);

    const baseGraph = {
      nodes: [
        { id: 10, width: 120, height: 48, groupId: 1 },
        { id: 20, width: 140, height: 56, groupId: 1 },
        { id: 30, width: 140, height: 56 },
        { id: 40, width: 120, height: 48 },
      ],
      ports: [
        { id: 0, nodeIndex: 0, side: "east", order: 0 },
        { id: 1, nodeIndex: 1, side: "west", order: 0 },
        { id: 2, nodeIndex: 2, side: "west", order: 0 },
      ],
      edges: [
        { id: 100, sourceNode: 0, sourcePort: 0, targetNode: 1, targetPort: 1 },
        { id: 101, sourceNode: 0, sourcePort: 0, targetNode: 2, targetPort: 2 },
        { id: 102, sourceNode: 1, targetNode: 3 },
        { id: 103, sourceNode: 2, targetNode: 3 },
      ],
    };

    const first = engine.layout(baseGraph, { direction: "right", stabilityWeight: 0.8 });
    assert.equal(first.nodes.length, 4);
    assert.equal(first.ports.length, 3);
    assert.equal(first.edges.length, 4);
    assert.equal(first.groups.length, 1);
    assert.equal(first.metrics.layerCount, 3);
    assert.ok(first.nodes[0].x < first.nodes[1].x);
    assert.ok(first.nodes[1].x < first.nodes[3].x);

    for (const edge of first.edges) {
      assertStrictlyOrthogonal(edge.points);
    }

    // Incremental update using toPreviousLayout
    const next = engine.layout(
      {
        ...baseGraph,
        nodes: [...baseGraph.nodes, { id: 50, width: 120, height: 48 }],
        edges: [...baseGraph.edges, { id: 104, sourceNode: 1, targetNode: 4 }],
        previousLayout: toPreviousLayout(first),
      },
      { direction: "right", stabilityWeight: 0.8 },
    );
    assert.equal(next.nodes.length, 5);
    assert.equal(next.nodes[1].order, first.nodes[1].order);
    assert.equal(next.nodes[2].order, first.nodes[2].order);

    // Invalid graph raises structured LAYOUT_VALIDATION_ERROR
    assert.throws(
      () =>
        engine.layout({
          nodes: [{ id: 1, width: -10, height: 40 }],
          edges: [],
        }),
      (err) => err instanceof OrthelError && err.code === "LAYOUT_VALIDATION_ERROR",
    );
  },
);
