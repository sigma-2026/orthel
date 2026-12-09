import "../../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const { attachOrthelWorker, initOrthel, OrthelWorkerClient } = await import("orthel");
const { AsyncFlowLayoutSession, FlowLayoutSession, StableIdRegistry } =
  await import("@orthel/react-flow");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../orthel/wasm/orthel.wasm",
);

test("StableIdRegistry assigns deterministic non-zero numeric IDs and clears cleanly", () => {
  const reg = new StableIdRegistry();
  const a = reg.getOrAllocate("node-a");
  const b = reg.getOrAllocate("node-b");
  assert.equal(a, 1);
  assert.equal(b, 2);
  assert.equal(reg.getOrAllocate("node-a"), 1);
  assert.equal(reg.size, 2);

  reg.clear();
  assert.equal(reg.size, 0);
  assert.equal(reg.getOrAllocate("node-b"), 1);
});

test(
  "FlowLayoutSession preserves Mental-Map ordering across incremental edits via real WASM",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const session = new FlowLayoutSession(engine);

    const baseNodes = [
      { id: "start", position: { x: 0, y: 0 }, measured: { width: 140, height: 48 } },
      { id: "branch-a", position: { x: 0, y: 0 }, width: 140, height: 48, parentId: "cluster-1" },
      { id: "branch-b", position: { x: 0, y: 0 }, width: 140, height: 48, parentId: "cluster-1" },
      { id: "end", position: { x: 0, y: 0 }, width: 140, height: 48 },
    ];
    const baseEdges = [
      { id: "e1", source: "start", target: "branch-a" },
      { id: "e2", source: "start", target: "branch-b" },
      { id: "e3", source: "branch-a", target: "end" },
      { id: "e4", source: "branch-b", target: "end" },
    ];

    const first = session.layout(baseNodes, baseEdges, { direction: "down", stabilityWeight: 0.85 });
    assert.equal(first.result.groups.length, 1);
    assert.ok(first.edges[0].data.orthelPoints.length >= 2);

    // Add a streaming node hanging off branch-a
    const second = session.layout(
      [...baseNodes, { id: "tool-call", position: { x: 0, y: 0 }, width: 140, height: 48 }],
      [...baseEdges, { id: "e5", source: "branch-a", target: "tool-call" }],
      { direction: "down", stabilityWeight: 0.85 },
    );

    assert.equal(second.result.nodes[1].order, first.result.nodes[1].order);
    assert.equal(second.result.nodes[2].order, first.result.nodes[2].order);

    session.reset();
    const fresh = session.layout(baseNodes, baseEdges, { direction: "down" });
    assert.equal(fresh.result.metrics.meanDisplacement, 0);
  },
);

test(
  "FlowLayoutSession maps sourceHandle/targetHandle and explicit node handles to OrthelPorts",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const session = new FlowLayoutSession(engine);

    const nodes = [
      {
        id: "router",
        position: { x: 0, y: 0 },
        width: 140,
        height: 60,
        handles: [
          { id: "out-top", side: "east", order: 0 },
          { id: "out-bot", side: "east", order: 1 },
        ],
      },
      { id: "left-tool", position: { x: 0, y: 0 }, width: 120, height: 44 },
      { id: "right-tool", position: { x: 0, y: 0 }, width: 120, height: 44 },
    ];
    const edges = [
      { id: "e1", source: "router", sourceHandle: "out-top", target: "left-tool", targetHandle: "in" },
      { id: "e2", source: "router", sourceHandle: "out-bot", target: "right-tool", targetHandle: "in" },
    ];

    const out = session.layout(nodes, edges, { direction: "right" });
    assert.equal(out.result.ports.length, 4);
    // out-top has lower y than out-bot on the East side of router
    assert.ok(out.result.ports[0].y < out.result.ports[1].y);
    assert.equal(out.result.ports[0].side, "east");
    assert.equal(out.result.ports[2].side, "west");
    assert.ok(out.edges[0].data.orthelPath.startsWith("M "));
    assert.ok(Number.isFinite(out.edges[0].data.orthelLabelPos.x));
  },
);

test(
  "FlowLayoutSession sizes sub-flow parent containers and converts child coordinates to parent-relative",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const session = new FlowLayoutSession(engine);

    const nodes = [
      { id: "group-1", position: { x: 0, y: 0 } },
      { id: "a", parentId: "group-1", position: { x: 0, y: 0 }, width: 120, height: 44 },
      { id: "b", parentId: "group-1", position: { x: 0, y: 0 }, width: 120, height: 44 },
    ];
    const edges = [{ id: "e1", source: "a", target: "b" }];

    const out = session.layout(nodes, edges, { direction: "right", groupPadding: 20 });
    const grp = out.nodes.find((n) => n.id === "group-1");
    const a = out.nodes.find((n) => n.id === "a");
    const b = out.nodes.find((n) => n.id === "b");
    assert.ok(grp.width > 240);
    assert.ok(grp.height > 60);
    // Child coordinates are relative to parent group origin (>= 0 and inside group box)
    assert.ok(a.position.x >= 19 && a.position.y >= 19);
    assert.ok(b.position.x > a.position.x);
    assert.ok(b.position.x + 120 <= grp.width + 1e-2);

    // Nested 2-level sub-flows + explicit edge label placement
    const nestedOut = session.layout(
      [
        { id: "outer", position: { x: 0, y: 0 } },
        { id: "inner", parentId: "outer", position: { x: 0, y: 0 } },
        { id: "x", parentId: "inner", position: { x: 0, y: 0 }, width: 100, height: 40 },
        { id: "y", parentId: "inner", position: { x: 0, y: 0 }, width: 100, height: 40 },
      ],
      [{ id: "exy", source: "x", target: "y", labelWidth: 52, labelHeight: 16 }],
      { direction: "right", groupPadding: 16 },
    );
    const outer = nestedOut.nodes.find((n) => n.id === "outer");
    const inner = nestedOut.nodes.find((n) => n.id === "inner");
    assert.ok(outer.width > inner.width);
    assert.ok(outer.height > inner.height);
    assert.ok(inner.position.x >= 15 && inner.position.y >= 15);
    assert.ok(nestedOut.result.edges[0].labelPos !== undefined);
    assert.deepEqual(nestedOut.edges[0].data.orthelLabelPos, nestedOut.result.edges[0].labelPos);

    // Cross-hierarchy container-endpoint edge attached cleanly to container border
    const crossOut = session.layout(
      [
        { id: "grp-a", position: { x: 0, y: 0 } },
        { id: "n-a", parentId: "grp-a", position: { x: 0, y: 0 }, width: 100, height: 40 },
        { id: "grp-b", position: { x: 0, y: 0 } },
        { id: "n-b", parentId: "grp-b", position: { x: 0, y: 0 }, width: 100, height: 40 },
      ],
      [{ id: "e-grp", source: "grp-a", target: "grp-b" }],
      { direction: "right", groupPadding: 16 },
    );
    const pts = crossOut.edges[0].data.orthelPoints;
    const grpA = crossOut.nodes.find((n) => n.id === "grp-a");
    const grpB = crossOut.nodes.find((n) => n.id === "grp-b");
    assert.ok(pts.length >= 2);
    assert.ok(Math.abs(pts[0].x - (grpA.position.x + grpA.width)) < 1.0);
    assert.ok(Math.abs(pts[pts.length - 1].x - grpB.position.x) < 1.0);
  },
);

test(
  "AsyncFlowLayoutSession runs off-main-thread via OrthelWorkerClient",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const channel = new MessageChannel();
    const detach = attachOrthelWorker(engine, channel.port2);
    const client = new OrthelWorkerClient(channel.port1);
    channel.port1.start();
    channel.port2.start();

    try {
      const session = new AsyncFlowLayoutSession(client);
      const out = await session.layout(
        [
          { id: "n1", position: { x: 0, y: 0 }, width: 120, height: 48 },
          { id: "n2", position: { x: 0, y: 0 }, width: 120, height: 48 },
        ],
        [{ id: "e1", source: "n1", target: "n2" }],
      );
      assert.ok(out.nodes[0].position.x < out.nodes[1].position.x);
      assert.ok(out.edges[0].data.orthelPath.length > 0);
    } finally {
      client.dispose();
      detach();
      channel.port1.close();
      channel.port2.close();
    }
  },
);

test(
  "createReactFlowLayout, layoutReactFlow, dagre rankdir aliases, handle positions, and getOrthelEdgePath",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const { createReactFlowLayout, getOrthelEdgePath, layoutReactFlow } =
      await import("@orthel/react-flow");

    const layouter = await createReactFlowLayout(fs.readFileSync(WASM_PATH), {
      direction: "LR",
      stabilityWeight: 0.8,
    });

    const nodes = [
      { id: "a", position: { x: 0, y: 0 }, width: 150, height: 50 },
      { id: "b", position: { x: 0, y: 0 }, width: 150, height: 50 },
    ];
    const edges = [{ id: "e1", source: "a", target: "b", labelWidth: 40, labelHeight: 16 }];

    const lr = layouter.layout(nodes, edges);
    assert.ok(lr.nodes[0].position.x < lr.nodes[1].position.x);
    assert.equal(lr.nodes[0].sourcePosition, "right");
    assert.equal(lr.nodes[0].targetPosition, "left");

    const edgeInfo = getOrthelEdgePath(lr.edges[0]);
    assert.ok(edgeInfo !== null);
    assert.ok(edgeInfo.path.startsWith("M "));
    assert.ok(Number.isFinite(edgeInfo.labelX) && Number.isFinite(edgeInfo.labelY));
    assert.equal(edgeInfo.wasReversed, false);
    assert.equal(getOrthelEdgePath({ data: {} }), null);

    // TB alias maps to vertical top-to-bottom layout with bottom/top handle positions
    const tb = layoutReactFlow(layouter.engine, nodes, edges, { direction: "TB" });
    assert.ok(tb.nodes[0].position.y < tb.nodes[1].position.y);
    assert.equal(tb.nodes[0].sourcePosition, "bottom");
    assert.equal(tb.nodes[0].targetPosition, "top");

    // Passing assignHandlePositions: false preserves caller's existing handle positions untouched
    const noHandles = layoutReactFlow(layouter.session, nodes, edges, {
      direction: "RL",
      assignHandlePositions: false,
    });
    assert.equal(noHandles.nodes[0].sourcePosition, undefined);
    assert.ok(noHandles.nodes[0].position.x > noHandles.nodes[1].position.x);

    // Zero-config createReactFlowLayout(options) without explicit WASM source
    const zeroConfig = await createReactFlowLayout({ direction: "LR" });
    const zeroOut = zeroConfig.layout(nodes, edges);
    assert.ok(zeroOut.nodes[0].position.x < zeroOut.nodes[1].position.x);

    // Container-to-container edge routes from source container exit leaf to target container entry leaf
    const { buildFlowGraph, StableIdRegistry } = await import("@orthel/react-flow");
    const tr = buildFlowGraph(
      [
        { id: "g1", position: { x: 0, y: 0 } },
        { id: "n1", parentId: "g1", position: { x: 0, y: 0 }, width: 80, height: 40 },
        { id: "n2", parentId: "g1", position: { x: 0, y: 0 }, width: 80, height: 40 },
        { id: "g2", position: { x: 0, y: 0 } },
        { id: "n3", parentId: "g2", position: { x: 0, y: 0 }, width: 80, height: 40 },
        { id: "n4", parentId: "g2", position: { x: 0, y: 0 }, width: 80, height: 40 },
      ],
      [
        { id: "e-in-1", source: "n1", target: "n2" },
        { id: "e-in-2", source: "n3", target: "n4" },
        { id: "e-cross", source: "g1", target: "g2" },
      ],
      new StableIdRegistry(),
    );
    assert.equal(tr.graph.edges[2].sourceNode, 1); // n2 (exit leaf of g1)
    assert.equal(tr.graph.edges[2].targetNode, 2); // n3 (entry leaf of g2)
  },
);
