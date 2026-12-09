import "../../../scripts/ts-test-loader.mjs";
import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
const { initOrthel, toPreviousLayout } = await import("orthel");
test("compact forests shrink across flow axes, honor order and replay the chosen winner", async () => {
  const engine = await initOrthel(
    readFileSync(new URL("../wasm/orthel.wasm", import.meta.url)),
  );
  for (const direction of ["down", "up", "right", "left"]) {
    const h = direction === "right" || direction === "left";
    const g = {
      nodes: [40, 40, 40, 40, 300, 80].map((w, id) => ({
        id,
        width: h ? 40 : w,
        height: h ? w : 40,
      })),
      edges: [
        [0, 1],
        [0, 2],
        [0, 3],
        [1, 4],
        [2, 5],
      ].map(([sourceNode, targetNode], id) => ({ id, sourceNode, targetNode })),
    };
    const opts = { algorithm: "tree", direction };
    const compact = { ...opts, placementStrategy: "compact" };
    const a = engine.layout(g, opts),
      b = engine.layout(g, compact);
    assert.ok(h ? b.height < a.height : b.width < a.width);
    assert.deepEqual(
      engine.layout({ ...g, previousLayout: toPreviousLayout(b) }, compact)
        .nodes,
      b.nodes,
    );
    assert.deepEqual(
      engine.layout(g, { ...compact, preserveModelOrder: true }).nodes,
      a.nodes,
    );
    const withPort = {
      ...g,
      ports: [{ id: 7, nodeIndex: 0, side: "east", order: 0 }],
    };
    assert.deepEqual(
      engine.layout(withPort, compact).nodes,
      engine.layout(withPort, opts).nodes,
    );
  }
});
