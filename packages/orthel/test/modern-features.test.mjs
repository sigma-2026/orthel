import "../../../scripts/ts-test-loader.mjs";

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const {
  analyzeGraphTopology,
  clipEdgeToShape,
  decodeRequest,
  encodeRequest,
  initOrthel,
  routeFixedNodes,
  selectAutoAlgorithm,
} = await import("orthel");

const __dirname = dirname(fileURLToPath(import.meta.url));
const WASM_PATH = resolve(__dirname, "../wasm/orthel.wasm");

test("selectAutoAlgorithm selects tree, layered, and force based on topology", () => {
  // 1. Pure directed binary tree -> "tree"
  const treeGraph = {
    nodes: [
      { id: 1, width: 100, height: 40 },
      { id: 2, width: 100, height: 40 },
      { id: 3, width: 100, height: 40 },
      { id: 4, width: 100, height: 40 },
      { id: 5, width: 100, height: 40 },
    ],
    edges: [
      { id: 1, sourceNode: 0, targetNode: 1 },
      { id: 2, sourceNode: 0, targetNode: 2 },
      { id: 3, sourceNode: 1, targetNode: 3 },
      { id: 4, sourceNode: 1, targetNode: 4 },
    ],
  };
  assert.equal(selectAutoAlgorithm(treeGraph), "tree");
  assert.equal(analyzeGraphTopology(treeGraph).isTreeOrForest, true);

  // 2. Diamond DAG (merge node has in-degree 2) -> "layered"
  const dagGraph = {
    nodes: [
      { id: 1, width: 100, height: 40 },
      { id: 2, width: 100, height: 40 },
      { id: 3, width: 100, height: 40 },
      { id: 4, width: 100, height: 40 },
    ],
    edges: [
      { id: 1, sourceNode: 0, targetNode: 1 },
      { id: 2, sourceNode: 0, targetNode: 2 },
      { id: 3, sourceNode: 1, targetNode: 3 },
      { id: 4, sourceNode: 2, targetNode: 3 },
    ],
  };
  assert.equal(selectAutoAlgorithm(dagGraph), "layered");

  // 3. Tree with explicit ports or groups -> "layered" (structured constraint)
  const groupedTree = {
    ...treeGraph,
    nodes: treeGraph.nodes.map((n, i) => ({ ...n, groupId: i < 3 ? 1 : undefined })),
    groups: [{ id: 1 }],
  };
  assert.equal(selectAutoAlgorithm(groupedTree), "layered");

  // 4. Dense cyclic mesh (6 nodes, 12 directed cycle edges) -> "force"
  const meshNodes = Array.from({ length: 6 }, (_, i) => ({ id: i + 1, width: 80, height: 40 }));
  const meshEdges = [];
  let eid = 1;
  for (let i = 0; i < 6; i++) {
    meshEdges.push({ id: eid++, sourceNode: i, targetNode: (i + 1) % 6 });
    meshEdges.push({ id: eid++, sourceNode: i, targetNode: (i + 2) % 6 });
  }
  const meshGraph = { nodes: meshNodes, edges: meshEdges };
  assert.equal(selectAutoAlgorithm(meshGraph), "force");
  assert.equal(analyzeGraphTopology(meshGraph).cyclicNodeRatio, 1);

  // 5. encodeRequest resolves algorithm: "auto" into concrete wire flags
  const encoded = encodeRequest(treeGraph, { algorithm: "auto" });
  const decoded = decodeRequest(encoded);
  assert.equal(decoded.options.algorithm, "tree");
});

test("OrthelEngine.layout executes algorithm: auto end-to-end via WASM", async () => {
  const bytes = await readFile(WASM_PATH);
  const engine = await initOrthel(bytes);
  const treeGraph = {
    nodes: [
      { id: 1, width: 120, height: 48 },
      { id: 2, width: 120, height: 48 },
      { id: 3, width: 120, height: 48 },
    ],
    edges: [
      { id: 10, sourceNode: 0, targetNode: 1 },
      { id: 11, sourceNode: 0, targetNode: 2 },
    ],
  };
  const res = engine.layout(treeGraph, { algorithm: "auto", direction: "down" });
  assert.equal(res.nodes.length, 3);
  assert.equal(res.edges.length, 2);
  assert.ok(res.width > 0 && res.height > 0);
});

test("routeFixedNodes routes orthogonally around intervening obstacle boxes", () => {
  const nodes = [
    { id: 1, x: 0, y: 100, width: 100, height: 60 },
    { id: 2, x: 180, y: 80, width: 100, height: 100 }, // directly blocks straight horizontal line
    { id: 3, x: 360, y: 100, width: 100, height: 60 },
  ];
  const routes = routeFixedNodes(nodes, [{ id: 10, sourceNode: 1, targetNode: 3 }], {
    margin: 16,
    bendPenalty: 48,
  });

  assert.equal(routes.length, 1);
  const pts = routes[0].points;
  assert.ok(pts.length >= 4, `expected detour polyline, got ${pts.length} points`);

  // Every segment must be strictly orthogonal (horizontal or vertical).
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    assert.ok(
      Math.abs(a.x - b.x) < 1e-2 || Math.abs(a.y - b.y) < 1e-2,
      `non-orthogonal segment (${a.x},${a.y}) -> (${b.x},${b.y})`,
    );
  }

  // No segment may penetrate the blocking middle obstacle (node 2).
  const blocker = nodes[1];
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const horiz = Math.abs(a.y - b.y) < 1e-2;
    if (horiz) {
      const lo = Math.min(a.x, b.x);
      const hi = Math.max(a.x, b.x);
      const hits =
        a.y > blocker.y + 0.5 &&
        a.y < blocker.y + blocker.height - 0.5 &&
        hi > blocker.x + 0.5 &&
        lo < blocker.x + blocker.width - 0.5;
      assert.equal(hits, false, `horizontal segment penetrated obstacle: y=${a.y}`);
    } else {
      const lo = Math.min(a.y, b.y);
      const hi = Math.max(a.y, b.y);
      const hits =
        a.x > blocker.x + 0.5 &&
        a.x < blocker.x + blocker.width - 0.5 &&
        hi > blocker.y + 0.5 &&
        lo < blocker.y + blocker.height - 0.5;
      assert.equal(hits, false, `vertical segment penetrated obstacle: x=${a.x}`);
    }
  }
});

test("clipEdgeToShape clips endpoints to exact diamond, ellipse, and pill contours", () => {
  const box = { x: 100, y: 100, width: 100, height: 100 };

  // Horizontal ray approaching diamond at y = 125 (25px above center y=150):
  // Diamond upper-left edge runs from (100, 150) to (150, 100) -> at y=125, x=125.
  const diamondPts = [
    { x: 0, y: 125 },
    { x: 100, y: 125 },
  ];
  const dClip = clipEdgeToShape(diamondPts, "diamond", box, "target");
  assert.ok(Math.abs(dClip[1].x - 125) < 1e-3, `expected x=125, got ${dClip[1].x}`);
  assert.ok(Math.abs(dClip[1].y - 125) < 1e-3);

  // Horizontal ray approaching circle (100x100 ellipse, r=50, center=(150,150)) at y=120 (dy=-30):
  // dx = -sqrt(50^2 - 30^2) = -40 -> x = 150 - 40 = 110.
  const ellipsePts = [
    { x: 0, y: 120 },
    { x: 100, y: 120 },
  ];
  const eClip = clipEdgeToShape(ellipsePts, "ellipse", box, "target");
  assert.ok(Math.abs(eClip[1].x - 110) < 1e-3, `expected x=110, got ${eClip[1].x}`);
  assert.ok(Math.abs(eClip[1].y - 120) < 1e-3);

  // Pill (width=160, height=60, r=30, left semicircle center=(130, 130)):
  // Ray at y=130 hits left apex at x=100; ray at y=112 (dy=-18) hits x = 130 - sqrt(30^2 - 18^2) = 130 - 24 = 106.
  const pillBox = { x: 100, y: 100, width: 160, height: 60 };
  const pillPts = [
    { x: 0, y: 112 },
    { x: 100, y: 112 },
  ];
  const pClip = clipEdgeToShape(pillPts, "pill", pillBox, "target");
  assert.ok(Math.abs(pClip[1].x - 106) < 1e-3, `expected x=106, got ${pClip[1].x}`);
  assert.ok(Math.abs(pClip[1].y - 112) < 1e-3);
});

test("insertEdgeBridges generates SVG arc and gap line-jumps at orthogonal crossings", async () => {
  const { insertEdgeBridges } = await import("orthel");
  const routes = [
    [{ x: 0, y: 50 }, { x: 100, y: 50 }],
    [{ x: 50, y: 0 }, { x: 50, y: 100 }],
  ];

  const arcPaths = insertEdgeBridges(routes, { style: "arc", radius: 6, cornerRadius: 0 });
  assert.equal(arcPaths.length, 2);
  assert.ok(arcPaths[0].includes("A 6 6 0 0 1 56 50"), `expected arc bridge in ${arcPaths[0]}`);
  assert.ok(!arcPaths[1].includes("A "), "vertical wire should remain uninterrupted");

  const gapPaths = insertEdgeBridges(routes, { style: "gap", radius: 5, cornerRadius: 0 });
  assert.ok(gapPaths[0].includes("L 45 50 M 55 50"), `expected gap bridge in ${gapPaths[0]}`);
});

test("interpolateLayout smoothly tweens nodes and resamples differing edge polylines", async () => {
  const { interpolateLayout } = await import("orthel");
  const prev = {
    width: 200,
    height: 100,
    nodes: [{ id: 1, x: 0, y: 0, width: 100, height: 40, layer: 0, order: 0 }],
    ports: [],
    edges: [{ id: 10, points: [{ x: 0, y: 0 }, { x: 100, y: 0 }], wasReversed: false }],
    groups: [],
    metrics: { layerCount: 1, reversedEdges: 0, crossings: 0, meanDisplacement: 0 },
  };
  const next = {
    width: 400,
    height: 200,
    nodes: [{ id: 1, x: 100, y: 50, width: 100, height: 40, layer: 0, order: 0 }],
    ports: [],
    edges: [
      {
        id: 10,
        points: [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 50, y: 100 }, { x: 100, y: 100 }],
        wasReversed: false,
      },
    ],
    groups: [],
    metrics: { layerCount: 1, reversedEdges: 0, crossings: 0, meanDisplacement: 50 },
  };

  const mid = interpolateLayout(prev, next, 0.5, { easing: (t) => t });
  assert.equal(mid.width, 300);
  assert.equal(mid.nodes[0].x, 50);
  assert.equal(mid.nodes[0].y, 25);
  assert.equal(mid.edges[0].points.length, 4);
  assert.equal(mid.edges[0].points[3].x, 100);
  assert.equal(mid.edges[0].points[3].y, 50);
});

test("routeReactFlowEdges reroutes React Flow edges around obstacles without moving nodes", async () => {
  const { routeReactFlowEdges, getOrthelEdgePath } = await import("@orthel/react-flow");
  const rfNodes = [
    { id: "a", position: { x: 0, y: 100 }, width: 100, height: 60 },
    { id: "blocker", position: { x: 180, y: 80 }, width: 100, height: 100 },
    { id: "b", position: { x: 360, y: 100 }, width: 100, height: 60 },
  ];
  const rfEdges = [{ id: "e1", source: "a", target: "b" }];
  const routed = routeReactFlowEdges(rfNodes, rfEdges, { margin: 16 });
  const info = getOrthelEdgePath(routed[0]);
  assert.ok(info !== null);
  assert.ok(info.points.length >= 4);
  assert.ok(info.path.startsWith("M "));
});

test("initOrthel() zero-config resolves bundled orthel.wasm automatically", async () => {
  const engine = await initOrthel();
  const res = engine.layout({
    nodes: [
      { id: 0, width: 100, height: 40 },
      { id: 1, width: 100, height: 40 },
    ],
    edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
  });
  assert.equal(res.nodes.length, 2);
  assert.ok(res.nodes[0].x < res.nodes[1].x);
});

test("OrthelEngine surfaces structured OrthelError.detail from WASM validation failures", async () => {
  const { OrthelError, WASM_ERROR_DETAIL } = await import("orthel");
  const engine = await initOrthel();

  // 1. Cyclic group hierarchy -> INVALID_GROUP_HIERARCHY
  assert.throws(
    () =>
      engine.layout({
        nodes: [{ id: 0, width: 80, height: 40, groupId: 1 }],
        edges: [],
        groups: [
          { id: 1, parentGroup: 2 },
          { id: 2, parentGroup: 1 },
        ],
      }),
    (err) => {
      assert.ok(err instanceof OrthelError);
      assert.equal(err.code, "LAYOUT_VALIDATION_ERROR");
      assert.ok(err.message.includes("group 1"));
      assert.equal(err.detail?.code, WASM_ERROR_DETAIL.INVALID_GROUP_HIERARCHY);
      assert.equal(err.detail?.kind, "INVALID_GROUP_HIERARCHY");
      assert.equal(err.detail?.targetId, 1);
      return true;
    },
  );

  // 2. Negative node dimension encoded via raw OTHL -> INVALID_NODE_DIMENSIONS
  const { encodeRequest } = await import("orthel");
  const validBytes = encodeRequest({
    nodes: [{ id: 0, width: 80, height: 40 }],
    edges: [],
  });
  // Overwrite node[0].width (offset 24+36+4 = 64) with -5.0f32
  new DataView(validBytes.buffer, validBytes.byteOffset, validBytes.byteLength).setFloat32(
    64,
    -5.0,
    true,
  );
  assert.throws(
    () => engine.layoutRaw(validBytes),
    (err) => {
      assert.ok(err instanceof OrthelError);
      assert.equal(err.detail?.code, WASM_ERROR_DETAIL.INVALID_NODE_DIMENSIONS);
      assert.equal(err.detail?.index, 0);
      assert.ok(err.message.includes("node 0"));
      return true;
    },
  );
});

test("routeFixedNodes handles 60-node obstacle grid accurately and fast", () => {
  const nodes = [];
  for (let r = 0; r < 6; r++) {
    for (let c = 0; c < 10; c++) {
      nodes.push({
        id: r * 10 + c + 1,
        x: c * 140,
        y: r * 100,
        width: 90,
        height: 48,
      });
    }
  }
  const edges = [];
  for (let i = 0; i < 40; i++) {
    edges.push({
      id: i + 1,
      sourceNode: (i % 20) + 1,
      targetNode: 59 - (i % 20) + 1,
    });
  }
  const t0 = performance.now();
  const routes = routeFixedNodes(nodes, edges, { margin: 12 });
  const dt = performance.now() - t0;
  assert.equal(routes.length, 40);
  for (const r of routes) {
    assert.ok(r.points.length >= 2);
    for (let i = 0; i < r.points.length - 1; i++) {
      const a = r.points[i];
      const b = r.points[i + 1];
      assert.ok(Math.abs(a.x - b.x) < 1e-2 || Math.abs(a.y - b.y) < 1e-2);
    }
  }
  assert.ok(dt < 250, `expected 60-node 40-edge fixed routing < 250ms, took ${dt.toFixed(1)}ms`);
});
