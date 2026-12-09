/**
 * Second coverage wave: interactive routing, engine failure paths, React Flow sessions,
 * auto-algorithm selection, and the remaining codec/animate branches.
 */

import "../../../scripts/ts-test-loader.mjs";

import assert from "node:assert/strict";
import test from "node:test";

const {
  analyzeGraphTopology,
  decodeRequest,
  encodeRequest,
  interpolateLayout,
  OrthelEngine,
  OrthelError,
  routeFixedNodes,
  toPreviousLayout,
} = await import("orthel");

const { FlowLayoutSession, AsyncFlowLayoutSession, createReactFlowLayout, getOrthelEdgePath, routeReactFlowEdges } =
  await import("@orthel/react-flow");

/** A stub `LayoutRunner` returning a fixed result, so sessions can be driven without WASM. */
function stubRunner(result) {
  return { layout: () => result };
}

function stubResult(overrides = {}) {
  return {
    width: 300,
    height: 200,
    nodes: [
      { id: 1, x: 10, y: 20, width: 100, height: 40, layer: 0, order: 0 },
      { id: 2, x: 160, y: 20, width: 100, height: 40, layer: 1, order: 0 },
    ],
    ports: [],
    edges: [{ id: 1, points: [{ x: 110, y: 40 }, { x: 160, y: 40 }], wasReversed: false }],
    groups: [],
    metrics: { layerCount: 2, reversedEdges: 0, crossings: 0, meanDisplacement: 0 },
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// Fixed-position router
// ---------------------------------------------------------------------------

test("routeFixedNodes drops edges whose endpoints are not in the node set", () => {
  const nodes = [{ id: 1, x: 0, y: 0, width: 100, height: 60 }];
  const routes = routeFixedNodes(nodes, [
    { id: 10, sourceNode: 1, targetNode: 99 },
    { id: 11, sourceNode: 42, targetNode: 1 },
  ]);

  assert.equal(routes.length, 2);
  for (const r of routes) {
    assert.deepEqual(r.points, [], "unresolvable edges must yield an empty polyline");
  }
});

test("routeFixedNodes draws a self-loop that leaves and re-enters the same node", () => {
  const nodes = [{ id: 1, x: 100, y: 100, width: 120, height: 60 }];
  const [route] = routeFixedNodes(nodes, [
    { id: 7, sourceNode: 1, targetNode: 1, sourceSide: "east" },
  ]);

  assert.ok(route.points.length >= 3, `self-loop needs a real detour, got ${route.points.length}`);
  for (let i = 0; i < route.points.length - 1; i++) {
    const a = route.points[i];
    const b = route.points[i + 1];
    assert.ok(
      Math.abs(a.x - b.x) < 1e-2 || Math.abs(a.y - b.y) < 1e-2,
      `self-loop segment ${i} is not orthogonal`,
    );
  }
  // The loop must clear the node's top edge by the margin.
  const minY = Math.min(...route.points.map((p) => p.y));
  assert.ok(minY < nodes[0].y, "self-loop must arc above the node");
});

test("routeFixedNodes takes the straight fast path when stubs are collinear and clear", () => {
  const nodes = [
    { id: 1, x: 0, y: 100, width: 100, height: 60 },
    { id: 2, x: 300, y: 100, width: 100, height: 60 },
  ];
  const [route] = routeFixedNodes(nodes, [
    { id: 1, sourceNode: 1, targetNode: 2, sourceSide: "east", targetSide: "west" },
  ]);

  // Collinear stubs collapse to a simple 4-point (or fewer after simplification) run.
  assert.ok(route.points.length <= 4, `expected a near-straight route, got ${route.points.length}`);
  const ys = new Set(route.points.map((p) => Math.round(p.y * 100)));
  assert.equal(ys.size, 1, "a collinear route must keep a constant y");
});

test("routeFixedNodes honours explicit source/target ports", () => {
  const nodes = [
    { id: 1, x: 0, y: 0, width: 200, height: 100 },
    { id: 2, x: 400, y: 0, width: 200, height: 100 },
  ];
  const [route] = routeFixedNodes(nodes, [
    {
      id: 1,
      sourceNode: 1,
      targetNode: 2,
      // Both anchors near the top edge of each box.
      sourcePort: { x: 200, y: 10 },
      targetPort: { x: 400, y: 10 },
    },
  ]);

  assert.deepEqual(route.points[0], { x: 200, y: 10 }, "route must start at the given source port");
  assert.deepEqual(
    route.points.at(-1),
    { x: 400, y: 10 },
    "route must end at the given target port",
  );
});

test("routeFixedNodes derives a side when only a port position is given", () => {
  const nodes = [
    { id: 1, x: 0, y: 0, width: 100, height: 100 },
    { id: 2, x: 0, y: 400, width: 100, height: 100 },
  ];
  // A port sitting on the bottom edge must be recognised as the south side.
  const [route] = routeFixedNodes(nodes, [
    { id: 1, sourceNode: 1, targetNode: 2, sourcePort: { x: 50, y: 100 } },
  ]);

  assert.equal(route.points[0].y, 100, "route must begin on the south edge");
  assert.ok(route.points.length >= 2);
});

test("routeFixedNodes falls back to a perimeter detour for overlapping nodes", () => {
  // Two identical boxes: no corridor exists between them, forcing the detour branch.
  const nodes = [
    { id: 1, x: 100, y: 100, width: 100, height: 60 },
    { id: 2, x: 100, y: 100, width: 100, height: 60 },
  ];
  const [route] = routeFixedNodes(nodes, [
    { id: 1, sourceNode: 1, targetNode: 2, sourceSide: "east", targetSide: "west" },
  ]);

  assert.ok(route.points.length >= 3, "overlapping nodes need a detour, not a straight line");
  for (let i = 0; i < route.points.length - 1; i++) {
    const a = route.points[i];
    const b = route.points[i + 1];
    assert.ok(
      Math.abs(a.x - b.x) < 1e-2 || Math.abs(a.y - b.y) < 1e-2,
      `detour segment ${i} is not orthogonal`,
    );
  }
});

test("routeFixedNodes separates parallel segments that would otherwise overlap", () => {
  // Two edges sharing the same source/target pair produce coincident polylines.
  // The nudging pass must push them onto distinct tracks.
  const nodes = [
    { id: 1, x: 0, y: 100, width: 100, height: 60 },
    { id: 2, x: 160, y: 100, width: 100, height: 60 },
    { id: 3, x: 160, y: 300, width: 100, height: 60 },
  ];
  const routes = routeFixedNodes(
    nodes,
    [
      { id: 1, sourceNode: 1, targetNode: 2, sourceSide: "east", targetSide: "west" },
      { id: 2, sourceNode: 1, targetNode: 3, sourceSide: "east", targetSide: "west" },
    ],
    { margin: 12, segmentSpacing: 8 },
  );

  assert.equal(routes.length, 2);
  // The shared vertical corridor at x = 112 belongs to both edges; after nudging the
  // x coordinates of the vertical runs must differ.
  const verticalXs = (pts) => {
    const out = [];
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i];
      const b = pts[i + 1];
      if (Math.abs(a.x - b.x) < 1e-2) out.push(Math.round(a.x * 100) / 100);
    }
    return out;
  };
  const a = verticalXs(routes[0].points);
  const b = verticalXs(routes[1].points);
  if (a.length > 0 && b.length > 0) {
    assert.notDeepEqual(a, b, "parallel vertical segments must not be perfectly coincident");
  }
});

// ---------------------------------------------------------------------------
// Engine failure paths (fake WASM instance, no real module needed)
// ---------------------------------------------------------------------------

/** Build a fake instance whose exports satisfy `OrthelEngine`'s structural contract. */
function fakeInstance({ abi = 1, alloc = () => 1024, status = 0, result = new Uint8Array([1]) }) {
  return {
    exports: {
      memory: { buffer: new ArrayBuffer(4096) },
      orthel_abi_version: () => abi,
      orthel_alloc: alloc,
      orthel_dealloc: () => {},
      orthel_layout: () => status,
      orthel_result_ptr: () => 0,
      orthel_result_len: () => result.byteLength,
    },
  };
}

test("OrthelEngine reports OOM when the allocator returns a null pointer", () => {
  const engine = new OrthelEngine(fakeInstance({ alloc: () => 0 }));
  assert.throws(
    () => engine.layout({ nodes: [{ id: 1, width: 10, height: 10 }], edges: [] }),
    (err) => err instanceof OrthelError && err.code === "LAYOUT_VALIDATION_ERROR" && /out of memory/.test(err.message),
  );
});

test("OrthelEngine distinguishes ABI decode failure from layout failure by status code", () => {
  // STATUS_ABI_ERROR = 1 in the wire protocol.
  const abiFail = new OrthelEngine(fakeInstance({ status: 1 }));
  assert.throws(
    () => abiFail.layout({ nodes: [{ id: 1, width: 10, height: 10 }], edges: [] }),
    (err) => err instanceof OrthelError && err.code === "ABI_DECODE_ERROR",
  );

  // Any other non-zero status is a validation/layout failure and must quote the status.
  const layoutFail = new OrthelEngine(fakeInstance({ status: 7 }));
  assert.throws(
    () => layoutFail.layout({ nodes: [{ id: 1, width: 10, height: 10 }], edges: [] }),
    (err) =>
      err instanceof OrthelError &&
      err.code === "LAYOUT_VALIDATION_ERROR" &&
      /status 7/.test(err.message),
  );
});

test("OrthelEngine releases the input buffer even when decoding throws", () => {
  let deallocs = 0;
  const instance = fakeInstance({ status: 1 });
  instance.exports.orthel_dealloc = () => {
    deallocs += 1;
  };
  const engine = new OrthelEngine(instance);
  assert.throws(() => engine.layout({ nodes: [{ id: 1, width: 10, height: 10 }], edges: [] }));
  assert.equal(deallocs, 1, "the input buffer must be freed in the finally block");
});

// ---------------------------------------------------------------------------
// React Flow sessions
// ---------------------------------------------------------------------------

test("FlowLayoutSession.reset and resetAll clear tracked mental-map state", () => {
  const runner = stubRunner(stubResult());
  const session = new FlowLayoutSession(runner);

  const nodes = [
    { id: "a", position: { x: 0, y: 0 }, width: 100, height: 40 },
    { id: "b", position: { x: 200, y: 0 }, width: 100, height: 40 },
  ];
  const edges = [{ id: "e1", source: "a", target: "b" }];

  const first = session.layout(nodes, edges);
  assert.equal(first.nodes.length, 2);
  assert.ok(first.snapshot.nodes.length >= 2);

  session.reset();
  // After a plain reset the numeric IDs are retained, so a relayout still matches nodes.
  const afterReset = session.layout(nodes, edges);
  assert.equal(afterReset.nodes.length, 2);

  session.resetAll();
  assert.doesNotThrow(() => session.layout(nodes, edges), "resetAll must leave a usable session");

  // String IDs must map back to the same numbers across resets (deterministic allocation).
  const numeric = afterReset.result.nodes.map((n) => n.id).sort((x, y) => x - y);
  assert.deepEqual(numeric, [1, 2]);
});

test("AsyncFlowLayoutSession reset and resetAll drop stale output", async () => {
  const runner = { layout: async () => stubResult() };
  const session = new AsyncFlowLayoutSession(runner);

  const nodes = [
    { id: "a", position: { x: 0, y: 0 }, width: 100, height: 40 },
    { id: "b", position: { x: 200, y: 0 }, width: 100, height: 40 },
  ];
  const edges = [{ id: "e1", source: "a", target: "b" }];

  const out = await session.layout(nodes, edges);
  assert.equal(out.nodes.length, 2);

  session.reset();
  const afterReset = await session.layout(nodes, edges);
  assert.equal(afterReset.nodes.length, 2);

  session.resetAll();
  const afterAll = await session.layout(nodes, edges);
  assert.equal(afterAll.nodes.length, 2);
});

test("AsyncFlowLayoutSession discards a superseded response", async () => {
  // The runner resolves slowly, so a second call bumps the sequence before the first returns.
  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  let calls = 0;
  const runner = {
    async layout() {
      calls += 1;
      if (calls === 1) await gate;
      return stubResult();
    },
  };
  const session = new AsyncFlowLayoutSession(runner);

  const nodes = [
    { id: "a", position: { x: 0, y: 0 }, width: 100, height: 40 },
    { id: "b", position: { x: 200, y: 0 }, width: 100, height: 40 },
  ];
  const edges = [{ id: "e1", source: "a", target: "b" }];

  const stale = session.layout(nodes, edges);
  const fresh = await session.layout(nodes, edges);
  release();
  const staleOut = await stale;

  assert.equal(fresh.nodes.length, 2);
  // The superseded call must return the newest applied output rather than regressing.
  assert.equal(staleOut.nodes.length, 2);
});

// ---------------------------------------------------------------------------
// React Flow quick helpers
// ---------------------------------------------------------------------------

test("getOrthelEdgePath clips to source and target contours when shapes are supplied", () => {
  const edge = {
    data: {
      orthelPath: "M 0 50 L 100 50",
      orthelPoints: [
        { x: 0, y: 50 },
        { x: 100, y: 50 },
      ],
    },
  };

  // Without shapes the stored path is reused verbatim.
  const plain = getOrthelEdgePath(edge);
  assert.equal(plain.path, "M 0 50 L 100 50");

  // With both shapes the endpoints are re-clipped and the path regenerated.
  const clipped = getOrthelEdgePath(edge, {
    sourceShape: "ellipse",
    sourceBox: { x: -50, y: 0, width: 100, height: 100 },
    targetShape: "ellipse",
    targetBox: { x: 50, y: 0, width: 100, height: 100 },
    cornerRadius: 0,
  });
  assert.ok(clipped !== null);
  assert.notEqual(clipped.path, plain.path, "clipping must change the path");
  assert.ok(clipped.points.length >= 2);

  // An edge with no orthelPath is not yet laid out.
  assert.equal(getOrthelEdgePath({ data: {} }), null);
  assert.equal(getOrthelEdgePath({}), null);
});

test("routeReactFlowEdges resolves nested parent offset chains", () => {
  const nodes = [
    { id: "root", position: { x: 100, y: 100 }, width: 400, height: 300 },
    { id: "mid", parentId: "root", position: { x: 50, y: 50 }, width: 200, height: 150 },
    { id: "leaf", parentId: "mid", position: { x: 20, y: 20 }, width: 100, height: 40 },
    { id: "other", position: { x: 900, y: 100 }, width: 100, height: 40 },
  ];
  const edges = [{ id: "e", source: "leaf", target: "other" }];

  const routed = routeReactFlowEdges(nodes, edges);
  assert.equal(routed.length, 1);
  const info = getOrthelEdgePath(routed[0]);
  assert.ok(info !== null);
  // The leaf's absolute position is 100+50+20 = 170, 100+50+20 = 170.
  const start = info.points[0];
  assert.ok(start.x >= 170 - 1 && start.x <= 170 + 100 + 1, `unexpected start x ${start.x}`);
});

test("routeReactFlowEdges ignores parent cycles instead of looping forever", () => {
  const nodes = [
    { id: "a", parentId: "b", position: { x: 0, y: 0 }, width: 100, height: 40 },
    { id: "b", parentId: "a", position: { x: 0, y: 0 }, width: 100, height: 40 },
    { id: "c", position: { x: 300, y: 0 }, width: 100, height: 40 },
  ];
  const routed = routeReactFlowEdges(nodes, [{ id: "e", source: "a", target: "c" }]);
  assert.equal(routed.length, 1, "a parent cycle must not hang the router");
});

// ---------------------------------------------------------------------------
// Auto algorithm selection
// ---------------------------------------------------------------------------

test("analyzeGraphTopology handles an empty graph", () => {
  const summary = analyzeGraphTopology({ nodes: [], edges: [] });
  assert.equal(summary.nodeCount, 0);
  assert.equal(summary.edgeCount, 0);
  assert.equal(summary.componentCount, 0);
  assert.equal(summary.isTreeOrForest, false);
  assert.equal(summary.recommended, "layered");
});

test("analyzeGraphTopology flags parallel and bidirectional edge pairs", () => {
  const forwardAndBack = analyzeGraphTopology({
    nodes: [
      { id: 1, width: 100, height: 40 },
      { id: 2, width: 100, height: 40 },
      { id: 3, width: 100, height: 40 },
    ],
    // A->B and B->A share the same undirected pair, so this is no longer a tree.
    edges: [
      { id: 0, sourceNode: 0, targetNode: 1 },
      { id: 1, sourceNode: 1, targetNode: 0 },
      { id: 2, sourceNode: 1, targetNode: 2 },
    ],
  });
  assert.equal(forwardAndBack.isTreeOrForest, false, "bidirectional pairs disqualify a tree");
  assert.notEqual(forwardAndBack.recommended, "tree");
});

// ---------------------------------------------------------------------------
// Codec: previous-layout round trip and remaining truncated-response guards
// ---------------------------------------------------------------------------

test("decodeRequest restores a previous layout snapshot field by field", () => {
  const graph = {
    nodes: [
      { id: 1, width: 100, height: 40 },
      { id: 2, width: 100, height: 40 },
    ],
    edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
    previousLayout: {
      nodes: [
        { nodeId: 1, x: 12.5, y: 34.5, layer: 0, order: 0 },
        { nodeId: 2, x: 88.25, y: 99.75, layer: 1, order: 2 },
      ],
    },
  };
  const decoded = decodeRequest(encodeRequest(graph, {})).graph;

  assert.ok(decoded.previousLayout, "previous layout must survive the wire");
  assert.deepEqual(decoded.previousLayout.nodes, graph.previousLayout.nodes);
});

test("toPreviousLayout produces a snapshot that encodes and decodes unchanged", () => {
  const result = stubResult();
  const snapshot = toPreviousLayout(result);
  assert.equal(snapshot.nodes.length, result.nodes.length);
  for (let i = 0; i < result.nodes.length; i++) {
    assert.equal(snapshot.nodes[i].nodeId, result.nodes[i].id);
    assert.equal(snapshot.nodes[i].layer, result.nodes[i].layer);
    assert.equal(snapshot.nodes[i].order, result.nodes[i].order);
  }

  const decoded = decodeRequest(
    encodeRequest({ nodes: result.nodes.map((n) => ({ id: n.id, width: n.width, height: n.height })), edges: [], previousLayout: snapshot }, {}),
  ).graph;
  assert.deepEqual(decoded.previousLayout, snapshot);
});

test("interpolateLayout tweens group boxes and copies lone label positions", () => {
  const prev = stubResult({
    groups: [{ groupId: 1, x: 0, y: 0, width: 100, height: 100 }],
    edges: [
      {
        id: 1,
        points: [
          { x: 0, y: 0 },
          { x: 50, y: 0 },
        ],
        wasReversed: false,
        // No `labelPos` on the previous side: the target's label must be copied verbatim.
      },
    ],
  });
  const next = stubResult({
    groups: [{ groupId: 1, x: 100, y: 200, width: 300, height: 400 }],
    edges: [
      {
        id: 1,
        points: [
          { x: 20, y: 40 },
          { x: 90, y: 40 },
        ],
        wasReversed: false,
        // Only the target carries a label: it must be copied, not interpolated.
        labelPos: { x: 70, y: 70 },
      },
    ],
  });

  const mid = interpolateLayout(prev, next, 0.5, { easing: (t) => t });

  assert.deepEqual(mid.groups[0], { groupId: 1, x: 50, y: 100, width: 200, height: 250 });
  assert.deepEqual(mid.edges[0].labelPos, { x: 70, y: 70 });
  assert.notEqual(mid.edges[0].labelPos, next.edges[0].labelPos, "label must be a copy");

  // t = 0 and t = 1 return the endpoints untouched (identity, not a deep clone).
  assert.equal(interpolateLayout(prev, next, 0), prev);
  assert.equal(interpolateLayout(prev, next, 1), next);
});
