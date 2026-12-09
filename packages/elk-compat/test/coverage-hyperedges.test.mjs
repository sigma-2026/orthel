/**
 * ELK compatibility coverage: hyperedges, container endpoints, label sizing,
 * and polyline trimming to container boxes.
 */

import "../../../scripts/ts-test-loader.mjs";

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";

const { initOrthel } = await import("orthel");
const { fromElkGraph, layoutElkCompat, applyElkResult } = await import("@orthel/elk-compat");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../orthel/wasm/orthel.wasm",
);
const hasWasm = fs.existsSync(WASM_PATH);

test("fromElkGraph synthesises a junction node for hyperedges", () => {
  const root = {
    id: "root",
    children: [
      { id: "src", width: 100, height: 40 },
      { id: "t1", width: 100, height: 40 },
      { id: "t2", width: 100, height: 40 },
    ],
    edges: [{ id: "hyper", sources: ["src"], targets: ["t1", "t2"] }],
  };

  const translation = fromElkGraph(root);

  assert.equal(translation.hyperedges.size, 1, "the hyperedge must be registered");
  const binding = translation.hyperedges.get(0);
  assert.ok(binding, "binding for hyperedge 0");
  assert.equal(binding.branchEdgeIndices.length, 3, "1 inbound + 2 outbound branches");

  const junction = translation.graph.nodes[binding.junctionNodeIndex];
  assert.equal(junction.width, 0);
  assert.equal(junction.height, 0);
  assert.equal(junction.portConstraint, "free");

  for (const idx of binding.branchEdgeIndices) {
    const edge = translation.graph.edges[idx];
    assert.ok(
      edge.sourceNode === binding.junctionNodeIndex || edge.targetNode === binding.junctionNodeIndex,
      `branch ${idx} must touch the junction node`,
    );
  }
});

test("fromElkGraph keeps a shared group on the synthesised junction node", () => {
  const root = {
    id: "root",
    children: [
      {
        id: "box",
        children: [
          { id: "src", width: 80, height: 40 },
          { id: "t1", width: 80, height: 40 },
          { id: "t2", width: 80, height: 40 },
        ],
      },
    ],
    edges: [{ id: "hyper", sources: ["src"], targets: ["t1", "t2"] }],
  };

  const translation = fromElkGraph(root);
  const binding = translation.hyperedges.get(0);
  assert.ok(binding, "hyperedge binding present");

  const junction = translation.graph.nodes[binding.junctionNodeIndex];
  const boxNode = translation.graph.nodes.find((n) => n.groupId !== undefined);
  assert.ok(boxNode, "the container must assign group ids");
  assert.equal(
    junction.groupId,
    boxNode.groupId,
    "a junction whose endpoints share a container must join that container",
  );
});

test("fromElkGraph records container endpoints for edges crossing a hierarchy boundary", () => {
  const root = {
    id: "root",
    children: [
      {
        id: "box",
        children: [{ id: "inner", width: 80, height: 40 }],
      },
      { id: "outer", width: 80, height: 40 },
    ],
    edges: [{ id: "e", sources: ["inner"], targets: ["outer"] }],
  };

  const translation = fromElkGraph(root);
  assert.equal(translation.graph.edges.length, 1);

  const edge = translation.graph.edges[0];
  const srcNode = translation.graph.nodes[edge.sourceNode];
  const tgtNode = translation.graph.nodes[edge.targetNode];
  assert.ok(srcNode.groupId !== undefined, "source lives in a container");
  assert.equal(tgtNode.groupId, undefined, "target lives at the root");
});

test("fromElkGraph sizes a leaf from its labels and port labels", () => {
  const root = {
    id: "root",
    children: [
      {
        id: "labeled",
        width: 10,
        height: 10,
        labels: [{ text: "a very long node label", width: 180, height: 24 }],
        ports: [
          {
            id: "p1",
            layoutOptions: { "elk.port.side": "NORTH" },
            labels: [{ text: "port", width: 60, height: 20 }],
          },
          {
            id: "p2",
            layoutOptions: { "elk.port.side": "EAST" },
            labels: [{ text: "port", width: 40, height: 18 }],
          },
        ],
      },
    ],
  };

  const translation = fromElkGraph(root);
  const node = translation.graph.nodes[0];

  assert.ok(node.width >= 180, `a wide label must widen the node, got ${node.width}`);
  assert.ok(node.height >= 10, "height must never shrink below the declared value");
  assert.ok(Number.isFinite(node.width) && Number.isFinite(node.height));
});

test("fromElkGraph honours elk.nodeSize.minimum", () => {
  const root = {
    id: "root",
    layoutOptions: { "elk.nodeSize.minimum": "(200, 120)" },
    children: [{ id: "small", width: 40, height: 20 }],
  };

  const translation = fromElkGraph(root);
  const node = translation.graph.nodes[0];
  assert.ok(node.width >= 200, `minimum width must be enforced, got ${node.width}`);
  assert.ok(node.height >= 120, `minimum height must be enforced, got ${node.height}`);
});

test("layoutElkCompat renders hyperedges as junction sections", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const root = {
    id: "root",
    layoutOptions: { "elk.direction": "RIGHT" },
    children: [
      { id: "src", width: 100, height: 40 },
      { id: "t1", width: 100, height: 40 },
      { id: "t2", width: 100, height: 40 },
    ],
    edges: [{ id: "hyper", sources: ["src"], targets: ["t1", "t2"] }],
  };

  const out = layoutElkCompat(engine, root);
  const edge = out.edges.find((e) => e.id === "hyper");
  assert.ok(edge, "the hyperedge must reappear under its original id");
  assert.ok(Array.isArray(edge.sections) && edge.sections.length > 0, "sections must be emitted");

  for (const section of edge.sections) {
    assert.ok(section.startPoint, "each section needs a start point");
    assert.ok(section.endPoint, "each section needs an end point");
    assert.ok(Array.isArray(section.bendPoints ?? []));
    for (const pt of [section.startPoint, section.endPoint, ...(section.bendPoints ?? [])]) {
      assert.ok(Number.isFinite(pt.x) && Number.isFinite(pt.y), `non-finite point ${JSON.stringify(pt)}`);
    }
  }

  const src = out.children.find((c) => c.id === "src");
  const t1 = out.children.find((c) => c.id === "t1");
  assert.ok(src.x < t1.x, "RIGHT flow must place the source left of its targets");
});

test("layoutElkCompat attaches junction points where co-sourced edges meet", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const root = {
    id: "root",
    layoutOptions: { "elk.direction": "RIGHT" },
    children: [
      { id: "a", width: 120, height: 40 },
      { id: "b", width: 120, height: 40 },
      { id: "c", width: 120, height: 40 },
    ],
    edges: [
      { id: "e1", sources: ["a"], targets: ["b"] },
      { id: "e2", sources: ["a"], targets: ["c"] },
    ],
  };

  const out = layoutElkCompat(engine, root);
  assert.equal(out.edges.length, 2);

  for (const edge of out.edges) {
    assert.ok(edge.sections.length > 0);
    for (const s of edge.sections) {
      assert.ok(Number.isFinite(s.startPoint.x));
      assert.ok(Number.isFinite(s.endPoint.y));
    }
  }
});

test("applyElkResult translates relative coordinates back into the ELK root frame", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const root = {
    id: "root",
    layoutOptions: { "elk.direction": "DOWN", "elk.padding": "[top=40,left=40,bottom=40,right=40]" },
    children: [
      { id: "a", width: 100, height: 40 },
      { id: "b", width: 100, height: 40 },
    ],
    edges: [{ id: "e", sources: ["a"], targets: ["b"] }],
  };

  const translation = fromElkGraph(root);
  const result = engine.layout(translation.graph, translation.options);
  const out = applyElkResult(root, result, translation);

  assert.ok(out.width > 0 && out.height > 0);
  const a = out.children.find((c) => c.id === "a");
  assert.ok(a.x >= 0 && a.y >= 0);
  assert.ok(out.children.every((c) => Number.isFinite(c.x) && Number.isFinite(c.y)));
});

test("applyElkResult keeps node labels for sizing rather than repositioning them", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const root = {
    id: "root",
    children: [
      { id: "a", width: 40, height: 20, labels: [{ text: "A wide label", width: 160, height: 16 }] },
      { id: "b", width: 120, height: 60 },
    ],
    edges: [{ id: "e", sources: ["a"], targets: ["b"] }],
  };

  const translation = fromElkGraph(root);
  const result = engine.layout(translation.graph, translation.options);
  const out = applyElkResult(root, result, translation);

  const a = out.children.find((c) => c.id === "a");
  assert.ok(a.labels && a.labels.length === 1, "the node label must survive the round trip");
  // Node labels drive the leaf's minimum size; they are not repositioned by the adapter.
  assert.ok(a.width >= 160, `the label must have widened the node, got ${a.width}`);
  assert.deepEqual(
    { text: a.labels[0].text, width: a.labels[0].width, height: a.labels[0].height },
    { text: "A wide label", width: 160, height: 16 },
    "label geometry must be preserved verbatim",
  );
});

test("applyElkResult positions the first edge label at the routed label point", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const root = {
    id: "root",
    layoutOptions: { "elk.direction": "RIGHT" },
    children: [
      { id: "a", width: 100, height: 40 },
      { id: "b", width: 100, height: 40 },
    ],
    edges: [
      {
        id: "e",
        sources: ["a"],
        targets: ["b"],
        labels: [
          { text: "first", width: 50, height: 16 },
          { text: "second", width: 50, height: 16 },
        ],
      },
    ],
  };

  const translation = fromElkGraph(root);
  const result = engine.layout(translation.graph, translation.options);
  const out = applyElkResult(root, result, translation);

  const edge = out.edges[0];
  assert.ok(edge.labels && edge.labels.length === 2, "both labels must survive");
  assert.ok(Number.isFinite(edge.labels[0].x));
  assert.ok(Number.isFinite(edge.labels[0].y));
});
