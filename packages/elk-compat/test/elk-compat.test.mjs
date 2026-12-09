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

test("mapElkOptions translates supported ELK keys without leaking root padding to groups", () => {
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
    crossingSweeps: 12,
    placementStrategy: "compact",
    layeringStrategy: "longestPath",
    algorithm: "tree",
  });

  const translated = fromElkGraph({
    id: "root",
    layoutOptions: { "elk.edgeRouting": "ORTHOGONAL", "elk.spacing.edgeNode": 20 },
    children: [{ id: "a", width: 80, height: 40 }],
  });
  assert.equal(translated.warnings.length, 2);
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

    // 1. Asymmetric top padding (header clearance) on compound container
    const asymOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "hdr_group",
          layoutOptions: { "elk.padding": "[top=48,left=16,bottom=16,right=16]" },
          children: [{ id: "h1", width: 100, height: 40 }],
        },
      ],
    });
    const hdrGroup = asymOut.children[0];
    assert.ok(hdrGroup.children[0].y >= 47.5, `expected top clearance >= 48, got ${hdrGroup.children[0].y}`);
    assert.ok(Math.abs(hdrGroup.children[0].x - 16) < 0.5);

    // 2. 2D shelf packing with elk.aspectRatio
    const packed = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT", "elk.aspectRatio": 2.0 },
      children: Array.from({ length: 6 }, (_, i) => ({
        id: `iso_${i}`,
        width: 100,
        height: 40,
      })),
    });
    const uniqueX = new Set(packed.children.map((c) => Math.round(c.x)));
    const uniqueY = new Set(packed.children.map((c) => Math.round(c.y)));
    assert.ok(uniqueX.size >= 2 && uniqueY.size >= 2, "expected 2D shelf packing across rows & cols");

    // 3. Model order preservation (elk.layered.considerModelOrder.strategy)
    const modelOrderOut = await elk.layout({
      id: "root",
      layoutOptions: {
        "elk.direction": "RIGHT",
        "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
      },
      children: [
        { id: "s", width: 80, height: 40 },
        { id: "a", width: 80, height: 40 },
        { id: "b", width: 80, height: 40 },
        { id: "c", width: 80, height: 40 },
        { id: "d", width: 80, height: 40 },
      ],
      edges: [
        { id: "e0", sources: ["s"], targets: ["a"] },
        { id: "e0b", sources: ["s"], targets: ["b"] },
        { id: "e1", sources: ["a"], targets: ["d"] },
        { id: "e2", sources: ["b"], targets: ["c"] },
      ],
    });
    const byId = new Map(modelOrderOut.children.map((c) => [c.id, c]));
    assert.ok(byId.get("a").y < byId.get("b").y);
    assert.ok(byId.get("c").y < byId.get("d").y);

    // 4. FIXED_RATIO port constraint + HEAD/TAIL edge label placement
    const portLabelOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT", "elk.layered.spacing.nodeNodeBetweenLayers": 140 },
      children: [
        {
          id: "src",
          width: 100,
          height: 80,
          layoutOptions: { "elk.portConstraints": "FIXED_RATIO" },
          ports: [{ id: "p_ratio", x: 0.25, layoutOptions: { "elk.port.side": "EAST" } }],
        },
        { id: "dst", width: 100, height: 80 },
      ],
      edges: [
        {
          id: "e_tail",
          sources: ["p_ratio"],
          targets: ["dst"],
          labels: [
            { text: "tail", width: 32, height: 14, layoutOptions: { "elk.edgeLabels.placement": "TAIL" } },
          ],
        },
        {
          id: "e_head",
          sources: ["src"],
          targets: ["dst"],
          labels: [
            { text: "head", width: 32, height: 14, layoutOptions: { "elk.edgeLabels.placement": "HEAD" } },
          ],
        },
      ],
    });
    assert.ok(Math.abs(portLabelOut.children[0].ports[0].y - 20) < 0.5);
    assert.ok(portLabelOut.edges[0].labels[0].x < portLabelOut.edges[1].labels[0].x);

    // 5. Hyperedge (2 sources -> 2 targets) + junctionPoints
    const hyperOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        { id: "s1", width: 80, height: 40 },
        { id: "s2", width: 80, height: 40 },
        { id: "t1", width: 80, height: 40 },
        { id: "t2", width: 80, height: 40 },
      ],
      edges: [{ id: "hyp1", sources: ["s1", "s2"], targets: ["t1", "t2"] }],
    });
    assert.equal(hyperOut.edges[0].sections.length, 4);
    assert.equal(hyperOut.edges[0].junctionPoints.length, 1);

    // 6. Node label sizing + elk.nodeSize.minimum
    const labelSized = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT", "elk.nodeSize.minimum": "(150, 64)" },
      children: [
        {
          id: "n_lbl",
          width: 40,
          height: 20,
          labels: [{ text: "Very Long Service Title", width: 200, height: 24 }],
        },
      ],
    });
    assert.ok(labelSized.children[0].width >= 216);
    assert.ok(labelSized.children[0].height >= 64);

    // 7. ELK clockwise port.index order: EAST top->bottom, WEST bottom->top, SOUTH right->left
    const cwOut = await elk.layout({
      id: "root",
      layoutOptions: { "elk.direction": "RIGHT" },
      children: [
        {
          id: "cw_node",
          width: 160,
          height: 120,
          layoutOptions: { "elk.portConstraints": "FIXED_ORDER" },
          ports: [
            { id: "e0", layoutOptions: { "elk.port.side": "EAST", "elk.port.index": 0 } },
            { id: "e1", layoutOptions: { "elk.port.side": "EAST", "elk.port.index": 1 } },
            { id: "w0", layoutOptions: { "elk.port.side": "WEST", "elk.port.index": 0 } },
            { id: "w1", layoutOptions: { "elk.port.side": "WEST", "elk.port.index": 1 } },
            { id: "s0", layoutOptions: { "elk.port.side": "SOUTH", "elk.port.index": 0 } },
            { id: "s1", layoutOptions: { "elk.port.side": "SOUTH", "elk.port.index": 1 } },
          ],
        },
      ],
      edges: [],
    });
    const cwPorts = new Map(cwOut.children[0].ports.map((p) => [p.id, p]));
    assert.ok(cwPorts.get("e0").y < cwPorts.get("e1").y, "EAST index increases top->bottom");
    assert.ok(cwPorts.get("w0").y > cwPorts.get("w1").y, "WEST index increases bottom->top");
    assert.ok(cwPorts.get("s0").x > cwPorts.get("s1").x, "SOUTH index increases right->left");
  },
);

test("fromElkGraph warns on heterogeneous container padding and multi-label edges, and picks exit/entry leaves", () => {
  const translated = fromElkGraph({
    id: "root",
    layoutOptions: { "elk.direction": "RIGHT" },
    children: [
      {
        id: "gA",
        layoutOptions: { "elk.padding": "[top=20,left=12,bottom=12,right=12]" },
        children: [
          { id: "a1", width: 80, height: 40 },
          { id: "a2", width: 80, height: 40 },
        ],
        edges: [{ id: "intraA", sources: ["a1"], targets: ["a2"] }],
      },
      {
        id: "gB",
        layoutOptions: { "elk.padding": "[top=52,left=28,bottom=28,right=28]" },
        children: [
          { id: "b1", width: 80, height: 40 },
          { id: "b2", width: 80, height: 40 },
        ],
        edges: [{ id: "intraB", sources: ["b1"], targets: ["b2"] }],
      },
    ],
    edges: [
      {
        id: "cross",
        sources: ["gA"],
        targets: ["gB"],
        labels: [
          { text: "primary", width: 40, height: 14 },
          { text: "secondary", width: 40, height: 14 },
        ],
      },
    ],
  });

  // Uses max container padding across containers and warns about heterogeneous values
  assert.equal(translated.options.groupPadding, 28);
  assert.equal(translated.options.groupPaddingTop, 52);
  assert.ok(translated.warnings.some((w) => w.includes("different elk.padding")));
  assert.ok(translated.warnings.some((w) => w.includes("2 labels")));

  // Cross-container edge routes from gA's exit leaf (a2) to gB's entry leaf (b1)
  const crossEdge = translated.graph.edges.find(
    (_, idx) => translated.allRawEdges[translated.edgeOriginalIndices[idx]]?.id === "cross",
  );
  assert.equal(crossEdge.sourceNode, translated.nodeIndexById.get("a2"));
  assert.equal(crossEdge.targetNode, translated.nodeIndexById.get("b1"));
});
