import "../../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const { initOrthel } = await import("orthel");
const { ElkCompat, mapElkOptions, fromElkGraph, layoutElkCompat } =
  await import("@orthel/elk-compat");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../orthel/wasm/orthel.wasm",
);

test("mapElkOptions translates Top-15 ELK keys including bracket padding and strategy", () => {
  const opts = mapElkOptions({
    "elk.direction": "DOWN",
    "elk.spacing.nodeNode": "40",
    "elk.layered.spacing.nodeNodeBetweenLayers": 80,
    "elk.spacing.edgeEdge": 16,
    "elk.padding": "[top=20,left=20,bottom=20,right=20]",
    "elk.layered.thoroughness": 12,
    "elk.layered.nodePlacement.strategy": "SIMPLE",
    "elk.layered.layering.strategy": "LONGEST_PATH",
    "elk.algorithm": "mrtree",
  });

  assert.deepEqual(opts, {
    direction: "down",
    nodeSpacing: 40,
    layerSpacing: 80,
    edgeSpacing: 16,
    padding: 20,
    groupPadding: 20,
    crossingSweeps: 12,
    placementStrategy: "compact",
    layeringStrategy: "longestPath",
    algorithm: "tree",
  });
});

test("fromElkGraph + layoutElkCompat preserves edge alignment when dangling edges are skipped", () => {
  const root = {
    id: "root",
    layoutOptions: { "elk.direction": "RIGHT" },
    children: [
      { id: "a", width: 100, height: 40 },
      { id: "b", width: 100, height: 40 },
    ],
    edges: [
      { id: "e_dangling", sources: ["missing"], targets: ["b"] },
      { id: "e_valid", sources: ["a"], targets: ["b"] },
    ],
  };

  const translated = fromElkGraph(root);
  assert.equal(translated.graph.edges.length, 1);
  assert.deepEqual(translated.edgeOriginalIndices, [1]);

  const mockRunner = {
    layout(graph) {
      return {
        width: 300,
        height: 100,
        nodes: graph.nodes.map((n, i) => ({
          id: n.id,
          x: i * 160,
          y: 20,
          width: n.width,
          height: n.height,
          layer: i,
          order: 0,
        })),
        ports: [],
        edges: [
          {
            id: 1,
            wasReversed: false,
            points: [
              { x: 100, y: 40 },
              { x: 160, y: 40 },
            ],
          },
        ],
        groups: [],
        metrics: { layerCount: 2, reversedEdges: 0, crossings: 0, meanDisplacement: 0 },
      };
    },
  };

  const out = layoutElkCompat(mockRunner, root);
  assert.equal(out.edges[0].sections, undefined);
  assert.equal(out.edges[1].sections.length, 1);
  assert.deepEqual(out.edges[1].sections[0].startPoint, { x: 100, y: 40 });
});

test(
  "layoutElkCompat runs end-to-end against compiled orthel.wasm",
  { skip: !fs.existsSync(WASM_PATH) },
  async () => {
    const engine = await initOrthel(fs.readFileSync(WASM_PATH));
    const out = layoutElkCompat(engine, {
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "n1",
          width: 120,
          height: 50,
          ports: [{ id: "p1", layoutOptions: { "elk.port.side": "EAST", "elk.port.index": 0 } }],
        },
        {
          id: "n2",
          width: 120,
          height: 50,
          ports: [{ id: "p2", layoutOptions: { "elk.port.side": "WEST", "elk.port.index": 0 } }],
        },
      ],
      edges: [{ id: "e1", sources: ["p1"], targets: ["p2"] }],
    });

    assert.ok(out.children[0].x < out.children[1].x);
    assert.equal(out.edges[0].sections.length, 1);
    assert.equal(out.children[0].ports[0].x, 120);

    // Compound group container + async ElkCompat facade
    const elk = new ElkCompat(engine);
    const compound = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "cluster",
          children: [
            { id: "c1", width: 100, height: 40 },
            { id: "c2", width: 100, height: 40 },
          ],
          edges: [{ id: "ce1", sources: ["c1"], targets: ["c2"] }],
        },
      ],
    });
    const cluster = compound.children[0];
    assert.ok(cluster.width > 200);
    assert.ok(cluster.children[0].x >= 0);
    assert.ok(cluster.children[1].x > cluster.children[0].x);
    assert.equal(cluster.edges[0].sections.length, 1);

    // Multi-level nested compound containers + edge labels
    const nested = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "outer",
          children: [
            {
              id: "inner",
              children: [
                { id: "a", width: 100, height: 40 },
                { id: "b", width: 100, height: 40 },
              ],
              edges: [
                {
                  id: "e_lbl",
                  sources: ["a"],
                  targets: ["b"],
                  labels: [{ text: "ok", width: 48, height: 16 }],
                },
              ],
            },
          ],
        },
      ],
    });
    const outer = nested.children[0];
    const inner = outer.children[0];
    assert.ok(outer.width > inner.width);
    assert.ok(outer.height > inner.height);
    assert.ok(inner.x >= 0 && inner.y >= 0);
    assert.ok(Number.isFinite(inner.edges[0].labels[0].x));
    assert.ok(Number.isFinite(inner.edges[0].labels[0].y));

    // Cross-hierarchy container-to-container edge clipped cleanly to group borders
    const containerEdgeOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "gA",
          children: [{ id: "a1", width: 100, height: 40 }],
        },
        {
          id: "gB",
          children: [{ id: "b1", width: 100, height: 40 }],
        },
      ],
      edges: [{ id: "e_grp", sources: ["gA"], targets: ["gB"] }],
    });
    const gA = containerEdgeOut.children[0];
    const gB = containerEdgeOut.children[1];
    const sec = containerEdgeOut.edges[0].sections[0];
    assert.ok(sec !== undefined);
    // Start point must lie on gA's border and end point on gB's border
    assert.ok(Math.abs(sec.startPoint.x - (gA.x + gA.width)) < 1.0 || Math.abs(sec.startPoint.x - gA.x) < 1.0);
    assert.ok(Math.abs(sec.endPoint.x - gB.x) < 1.0 || Math.abs(sec.endPoint.x - (gB.x + gB.width)) < 1.0);

    // Multi-algorithm mapping (tree + force) via elk.algorithm
    const treeOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.algorithm": "mrtree", "elk.direction": "DOWN" },
      children: [
        { id: "r", width: 100, height: 40 },
        { id: "c1", width: 100, height: 40 },
        { id: "c2", width: 100, height: 40 },
      ],
      edges: [
        { id: "e1", sources: ["r"], targets: ["c1"] },
        { id: "e2", sources: ["r"], targets: ["c2"] },
      ],
    });
    assert.ok(treeOut.children[0].y < treeOut.children[1].y);
    assert.equal(treeOut.edges[0].sections.length, 1);

    const forceOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.algorithm": "force" },
      children: [
        { id: "f1", width: 100, height: 40 },
        { id: "f2", width: 100, height: 40 },
      ],
      edges: [{ id: "ef", sources: ["f1"], targets: ["f2"] }],
    });
    assert.equal(forceOut.edges[0].sections.length, 1);
  },
);
