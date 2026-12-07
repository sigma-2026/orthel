import "../../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const { attachOrthelWorker, initOrthel, OrthelWorkerClient, OrthelError } = await import("orthel");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../wasm/orthel.wasm",
);

test(
  "OrthelWorkerClient executes zero-copy Transferable ArrayBuffer layout over MessageChannel",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const channel = new MessageChannel();

    const detach = attachOrthelWorker(engine, channel.port2);
    const client = new OrthelWorkerClient(channel.port1);
    channel.port1.start();
    channel.port2.start();

    try {
      const result = await client.layout(
        {
          nodes: [
            { id: 1, width: 120, height: 48 },
            { id: 2, width: 120, height: 48 },
            { id: 3, width: 120, height: 48 },
          ],
          edges: [
            { id: 0, sourceNode: 0, targetNode: 1 },
            { id: 1, sourceNode: 1, targetNode: 2 },
            { id: 2, sourceNode: 0, targetNode: 2 },
          ],
        },
        { direction: "right" },
      );

      assert.equal(result.nodes.length, 3);
      assert.equal(result.edges.length, 3);
      assert.ok(result.nodes[0].x < result.nodes[1].x);
      assert.ok(result.nodes[1].x < result.nodes[2].x);

      // Validation error propagates cleanly across worker boundary
      await assert.rejects(
        () => client.layout({ nodes: [{ id: 1, width: -5, height: 40 }], edges: [] }),
        (err) => err instanceof OrthelError && err.code === "LAYOUT_VALIDATION_ERROR",
      );
    } finally {
      client.dispose();
      detach();
      channel.port1.close();
      channel.port2.close();
    }
  },
);
