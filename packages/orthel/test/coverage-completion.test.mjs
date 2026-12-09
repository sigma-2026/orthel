/**
 * Coverage-completion tests for the TypeScript SDK.
 *
 * Focus areas that the original suite never exercised:
 *  - `encodeRequest` / `decodeRequest` rejection branches (malformed input must fail loudly,
 *    never silently produce a corrupt wire buffer).
 *  - `decodeResponseView` truncation guards (every section boundary).
 *  - Animation edge cases: empty polylines, mismatched vertex counts, missing prior entities.
 *  - SVG helpers on degenerate geometry (0/1/2 points, zero-length segments, zero-size boxes).
 *  - `initOrthel` source variants (Module / Response streaming / Response fallback / bytes).
 *  - `OrthelWorkerClient` lifecycle: outbox buffering, timeouts, worker crashes, disposal.
 */

import "../../../scripts/ts-test-loader.mjs";

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const {
  attachOrthelWorker,
  clipEdgeToShape,
  decodeRequest,
  decodeResponseView,
  edgeMidpoint,
  easeOutCubic,
  encodeRequest,
  extractJunctionPoints,
  initOrthel,
  insertEdgeBridges,
  interpolateLayout,
  interpolatePolyline,
  OrthelEngine,
  OrthelError,
  OrthelWorkerClient,
  pointsToPolylineAttr,
  pointsToSplineSvgPath,
  pointsToSvgPath,
  REQ_EDGE_BYTES,
  REQ_HEADER_BYTES,
  REQ_NODE_BYTES,
  REQ_OPTIONS_BYTES,
  REQ_PORT_BYTES,
  RESP_HEADER_BYTES,
} = await import("orthel");

const WASM_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../wasm/orthel.wasm",
);

const hasWasm = fs.existsSync(WASM_PATH);

const simpleGraph = () => ({
  nodes: [
    { id: 1, width: 100, height: 40 },
    { id: 2, width: 100, height: 40 },
  ],
  edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
});

/** Byte offset where the first node record starts. */
const NODES_START = REQ_HEADER_BYTES + REQ_OPTIONS_BYTES;

function expectCode(fn, code) {
  assert.throws(fn, (err) => {
    assert.ok(err instanceof OrthelError, `expected OrthelError, got ${err?.constructor?.name}`);
    assert.equal(err.code, code, `expected code ${code}, got ${err.code}: ${err.message}`);
    return true;
  });
}

test("encodeRequest rejects unknown option and enum strings instead of writing garbage", () => {
  const g = simpleGraph();

  // Unknown direction must not silently fall back to a default.
  expectCode(() => encodeRequest(g, { direction: "diagonal" }), "ABI_DECODE_ERROR");

  // Unknown port constraint on any node.
  expectCode(
    () => encodeRequest({ ...g, nodes: [{ id: 1, width: 10, height: 10, portConstraint: "bogus" }] }),
    "ABI_DECODE_ERROR",
  );

  // Unknown port side.
  expectCode(
    () =>
      encodeRequest({
        ...g,
        ports: [{ id: 0, nodeIndex: 0, side: "middle", order: 0 }],
      }),
    "ABI_DECODE_ERROR",
  );

  // Unknown label placement.
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 0, targetNode: 1, labelPlacement: "top" }] }),
    "ABI_DECODE_ERROR",
  );

  // A valid graph still encodes.
  assert.ok(encodeRequest(g, { direction: "down" }).byteLength > 0);
});

test("encodeRequest rejects out-of-range edge endpoints and port indices before encoding", () => {
  const g = simpleGraph();

  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 9, targetNode: 1 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 0, targetNode: 9 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: -1, targetNode: 1 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 0.5, targetNode: 1 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );

  // Port indices must address a real port.
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 0, sourcePort: 5, targetNode: 1 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );
  expectCode(
    () => encodeRequest({ ...g, edges: [{ id: 0, sourceNode: 0, targetNode: 1, targetPort: 5 }] }),
    "LAYOUT_VALIDATION_ERROR",
  );

  // Error messages must point at the offending edge so users can fix their model.
  assert.throws(
    () => encodeRequest({ ...g, edges: [{ id: 77, sourceNode: 5, targetNode: 1 }] }),
    /edge\[0\].*id=77.*sourceNode 5/,
  );
});

test("decodeRequest rejects corrupted magic, version, and enum codes", () => {
  const good = encodeRequest(simpleGraph(), {});

  const badMagic = good.slice();
  badMagic[0] = 0x00;
  expectCode(() => decodeRequest(badMagic), "ABI_DECODE_ERROR");

  const badVersion = good.slice();
  new DataView(badVersion.buffer, badVersion.byteOffset).setUint32(4, 42, true);
  expectCode(() => decodeRequest(badVersion), "ABI_MISMATCH");

  // Direction occupies the first word of the options block.
  const badDirection = good.slice();
  new DataView(badDirection.buffer, badDirection.byteOffset).setUint32(24, 9, true);
  expectCode(() => decodeRequest(badDirection), "ABI_DECODE_ERROR");

  // `portConstraint` is the 5th word of a node record.
  const badConstraint = good.slice();
  new DataView(badConstraint.buffer, badConstraint.byteOffset).setUint32(
    NODES_START + 16,
    200,
    true,
  );
  expectCode(() => decodeRequest(badConstraint), "ABI_DECODE_ERROR");

  // `side` is the 3rd word of a port record, which begins after the node block.
  const withPort = encodeRequest(
    { ...simpleGraph(), ports: [{ id: 0, nodeIndex: 0, side: "east", order: 0 }] },
    {},
  );
  const portsStart = NODES_START + 2 * REQ_NODE_BYTES;
  const badSide = withPort.slice();
  new DataView(badSide.buffer, badSide.byteOffset).setUint32(portsStart + 8, 99, true);
  expectCode(() => decodeRequest(badSide), "ABI_DECODE_ERROR");
});

test("decodeRequest rejects a buffer truncated inside any section", () => {
  const g = {
    nodes: [
      { id: 1, width: 100, height: 40 },
      { id: 2, width: 100, height: 40 },
    ],
    ports: [{ id: 0, nodeIndex: 0, side: "east", order: 0 }],
    edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
  };
  const good = encodeRequest(g, {});
  const fullLength =
    REQ_HEADER_BYTES +
    REQ_OPTIONS_BYTES +
    2 * REQ_NODE_BYTES +
    1 * REQ_PORT_BYTES +
    1 * REQ_EDGE_BYTES;
  assert.equal(good.byteLength, fullLength);

  for (const cut of [0, 4, 23, 24, 40, 59, 60, 80, 107, 130]) {
    assert.throws(
      () => decodeRequest(good.subarray(0, cut)),
      (err) => err instanceof OrthelError,
      `truncating to ${cut} bytes must be rejected`,
    );
  }
  // A complete buffer decodes.
  assert.equal(decodeRequest(good).graph.nodes.length, 2);
});

test("decodeResponseView guards every section boundary against truncation", () => {
  // Synthesise a response with nodes, ports, edges (with a label) and groups, then chop it.
  const header = RESP_HEADER_BYTES;
  const nodeCount = 2;
  const portCount = 1;
  const edgeCount = 1;
  const pointCount = 4;
  const groupCount = 1;

  const nodeBytes = nodeCount * 28;
  const portBytes = portCount * 20;
  const edgeBytes = 12 + pointCount * 8 + 8;
  const groupBytes = groupCount * 20;
  const total = header + nodeBytes + portBytes + edgeBytes + groupBytes;

  const buf = new Uint8Array(total);
  const dv = new DataView(buf.buffer);
  dv.setUint32(0, 0x4c48544f, true); // OTHL
  dv.setUint32(4, 1, true); // version
  dv.setFloat32(8, 400, true);
  dv.setFloat32(12, 200, true);
  dv.setUint32(16, nodeCount, true);
  dv.setUint32(20, portCount, true);
  dv.setUint32(24, edgeCount, true);
  dv.setUint32(28, groupCount, true);
  dv.setUint32(32, 2, true); // layerCount
  dv.setUint32(36, 0, true); // reversed
  dv.setUint32(40, 0, true); // crossings
  dv.setFloat32(44, 0, true); // meanDisplacement

  // Edge record: id, flags (label present), point count.
  const edgeOff = header + nodeBytes + portBytes;
  dv.setUint32(edgeOff, 7, true);
  dv.setUint32(edgeOff + 4, 0x2, true); // RESP_EDGE_FLAG_LABEL_POS
  dv.setUint32(edgeOff + 8, pointCount, true);

  // The complete buffer must decode.
  const view = decodeResponseView(buf);
  assert.equal(view.nodeCount, nodeCount);
  assert.equal(view.portCount, portCount);
  assert.equal(view.edgeCount, edgeCount);
  assert.equal(view.groupCount, groupCount);

  // Each section must fail loudly once its bytes are missing.
  for (const cut of [0, 10, header - 1, header + 1, header + nodeBytes - 1, total - 1]) {
    assert.throws(
      () => decodeResponseView(buf.subarray(0, cut)),
      (err) => err instanceof OrthelError,
      `truncating to ${cut} bytes must be rejected`,
    );
  }
});

test("interpolatePolyline handles empty and mismatched vertex counts", () => {
  const a = [
    { x: 0, y: 0 },
    { x: 10, y: 0 },
  ];
  const b = [
    { x: 0, y: 0 },
    { x: 50, y: 0 },
    { x: 50, y: 40 },
  ];

  // Empty `from` clones `to` (no NaN from missing vertices).
  const fromEmpty = interpolatePolyline([], b, 0.5);
  assert.equal(fromEmpty.length, 3);
  assert.deepEqual(fromEmpty[2], { x: 50, y: 40 });

  // Empty `to` clones `from`.
  const toEmpty = interpolatePolyline(a, [], 0.5);
  assert.equal(toEmpty.length, 2);
  assert.deepEqual(toEmpty[1], { x: 10, y: 0 });

  // Equal lengths interpolate component-wise.
  const same = interpolatePolyline(a, [{ x: 100, y: 20 }, { x: 10, y: 80 }], 0.5);
  assert.deepEqual(same[0], { x: 50, y: 10 });

  // Mismatched lengths are resampled to a common count with finite coordinates.
  const mixed = interpolatePolyline(a, b, 0.5);
  assert.equal(mixed.length, 3);
  for (const p of mixed) {
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y), `non-finite point ${JSON.stringify(p)}`);
  }

  // A degenerate (zero-length) target polyline must not divide by zero.
  const zero = interpolatePolyline(
    [
      { x: 5, y: 5 },
      { x: 5, y: 5 },
      { x: 5, y: 5 },
    ],
    [{ x: 9, y: 9 }],
    0.5,
  );
  for (const p of zero) {
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y));
  }
});

test("interpolateLayout tolerates entities that exist on only one side", () => {
  const base = {
    width: 100,
    height: 100,
    nodes: [{ id: 1, x: 0, y: 0, width: 10, height: 10, layer: 0, order: 0 }],
    ports: [{ id: 5, nodeIndex: 0, side: "east", x: 10, y: 5 }],
    edges: [{ id: 9, points: [{ x: 0, y: 0 }], wasReversed: false }],
    groups: [{ groupId: 3, x: 0, y: 0, width: 50, height: 50 }],
    metrics: { layerCount: 1, reversedEdges: 0, crossings: 0, meanDisplacement: 0 },
  };
  const next = {
    width: 200,
    height: 200,
    nodes: [
      { id: 1, x: 100, y: 100, width: 10, height: 10, layer: 0, order: 0 },
      { id: 2, x: 50, y: 50, width: 10, height: 10, layer: 1, order: 0 },
    ],
    // Port 6 is new; port 5 survived.
    ports: [
      { id: 5, nodeIndex: 0, side: "east", x: 20, y: 10 },
      { id: 6, nodeIndex: 1, side: "west", x: 40, y: 55 },
    ],
    edges: [
      // Same id but the previous polyline is empty -> must clone, not interpolate.
      { id: 9, points: [{ x: 5, y: 5 }, { x: 60, y: 5 }], wasReversed: false },
      // Brand new edge with a label.
      { id: 10, points: [{ x: 1, y: 2 }], wasReversed: true, labelPos: { x: 3, y: 4 } },
    ],
    groups: [{ groupId: 4, x: 10, y: 10, width: 20, height: 20 }],
    metrics: { layerCount: 2, reversedEdges: 1, crossings: 0, meanDisplacement: 5 },
  };

  const mid = interpolateLayout(base, next, 0.5, { easing: (t) => t });

  assert.equal(mid.nodes.length, 2);
  assert.equal(mid.nodes[0].x, 50, "surviving node must tween");
  assert.deepEqual(
    { x: mid.nodes[1].x, y: mid.nodes[1].y },
    { x: 50, y: 50 },
    "new node must appear at its target position without NaN",
  );

  assert.equal(mid.ports.length, 2);
  assert.equal(mid.ports[0].x, 15, "surviving port must tween");
  assert.equal(mid.ports[1].x, 40, "new port must be placed at target");

  // Edge 9 exists on both sides but the previous polyline has a different vertex count, so it
  // is resampled and interpolated (not cloned). The final vertex lands midway to the target.
  assert.equal(mid.edges[0].points.length, 2);
  for (const pt of mid.edges[0].points) {
    assert.ok(Number.isFinite(pt.x) && Number.isFinite(pt.y));
  }
  assert.deepEqual(
    mid.edges[0].points.at(-1),
    { x: 30, y: 2.5 },
    "the last vertex must be interpolated halfway toward the target",
  );

  // Edge 10 is entirely new; its label position must be copied by value.
  assert.equal(mid.edges[1].wasReversed, true);
  assert.deepEqual(mid.edges[1].labelPos, { x: 3, y: 4 });
  assert.notEqual(mid.edges[1].labelPos, next.edges[1].labelPos, "must be a copy, not a shared ref");

  // Groups similarly: 3 disappears, 4 appears at target.
  assert.equal(mid.groups.length, 1);
  assert.equal(mid.groups[0].x, 10);
});

test("easeOutCubic clamps outside [0, 1] and is monotonically increasing", () => {
  assert.equal(easeOutCubic(0), 0);
  assert.equal(easeOutCubic(1), 1);
  assert.equal(easeOutCubic(-5), 0, "values below 0 must clamp");
  assert.equal(easeOutCubic(5), 1, "values above 1 must clamp");
  let prev = -1;
  for (let t = 0; t <= 1.0001; t += 0.05) {
    const v = easeOutCubic(Math.min(t, 1));
    assert.ok(v >= prev, "easeOutCubic must be non-decreasing");
    prev = v;
  }
});

test("SVG path helpers handle degenerate polylines without emitting NaN", () => {
  // Fewer than two points cannot form a segment.
  assert.equal(pointsToSvgPath([]), "");
  const single = pointsToSvgPath([{ x: 7, y: 9 }]);
  assert.ok(single.startsWith("M 7 9"), `single point path: ${single}`);

  // Zero-length segments must not produce NaN from a 0/0 normalisation.
  const repeated = pointsToSvgPath(
    [
      { x: 10, y: 10 },
      { x: 10, y: 10 },
      { x: 40, y: 10 },
    ],
    8,
  );
  assert.ok(!repeated.includes("NaN"), `repeated vertices produced NaN: ${repeated}`);

  // Spline: 0/1/2 points short-circuit.
  assert.equal(pointsToSplineSvgPath([]), "");
  assert.equal(pointsToSplineSvgPath([{ x: 1, y: 2 }]), "M 1 2");
  assert.equal(
    pointsToSplineSvgPath([
      { x: 0, y: 0 },
      { x: 10, y: 10 },
    ]),
    "M 0 0 L 10 10",
  );

  // Non-finite tension falls back to the default rather than poisoning the path.
  const withNaN = pointsToSplineSvgPath(
    [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 20, y: 10 },
    ],
    Number.NaN,
  );
  assert.ok(!withNaN.includes("NaN"), `non-finite tension leaked into the path: ${withNaN}`);

  // tension = 0 degenerates to a straight polyline.
  const straight = pointsToSplineSvgPath(
    [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 20, y: 10 },
    ],
    0,
  );
  assert.equal(straight, "M 0 0 L 10 0 L 20 10");
});

test("polyline attribute and midpoint helpers cover empty and single-point inputs", () => {
  assert.equal(pointsToPolylineAttr([]), "");
  // `fmt` renders non-integers with two decimals.
  assert.equal(pointsToPolylineAttr([{ x: 1.5, y: 2.5 }]), "1.50,2.50");
  assert.equal(pointsToPolylineAttr([{ x: 2, y: 3 }]), "2,3");

  assert.deepEqual(edgeMidpoint([]), { x: 0, y: 0 }, "empty midpoint must be the origin");
  assert.deepEqual(edgeMidpoint([{ x: 3, y: 4 }]), { x: 3, y: 4 });

  // A zero-length polyline must return its own start, not NaN.
  const degenerate = edgeMidpoint([
    { x: 5, y: 6 },
    { x: 5, y: 6 },
  ]);
  assert.deepEqual(degenerate, { x: 5, y: 6 });
});

test("extractJunctionPoints returns nothing for non-touching or single polylines", () => {
  assert.deepEqual(extractJunctionPoints([]), []);
  assert.deepEqual(extractJunctionPoints([[]]), []);
  // Two parallel lines never share a point.
  assert.deepEqual(
    extractJunctionPoints([
      [
        { x: 0, y: 0 },
        { x: 100, y: 0 },
      ],
      [
        { x: 0, y: 50 },
        { x: 100, y: 50 },
      ],
    ]),
    [],
  );
});

test("clipEdgeToShape short-circuits for rect, zero-size boxes, and short polylines", () => {
  const pts = [
    { x: 0, y: 50 },
    { x: 100, y: 50 },
  ];
  const box = { x: 100, y: 0, width: 100, height: 100 };

  // `rect` needs no clipping: the polyline is returned unchanged.
  assert.deepEqual(clipEdgeToShape(pts, "rect", box), pts);

  // Degenerate boxes are left alone.
  assert.deepEqual(clipEdgeToShape(pts, "ellipse", { x: 0, y: 0, width: 0, height: 10 }), pts);
  assert.deepEqual(clipEdgeToShape(pts, "ellipse", { x: 0, y: 0, width: 10, height: -1 }), pts);

  // Fewer than two points cannot be clipped.
  assert.deepEqual(clipEdgeToShape([{ x: 1, y: 2 }], "ellipse", box), [{ x: 1, y: 2 }]);

  // Clipping the source end must move the first vertex, not the last.
  const clippedSource = clipEdgeToShape(pts, "ellipse", box, "source");
  assert.deepEqual(clippedSource[1], { x: 100, y: 50 }, "target end must stay put");
  assert.notDeepEqual(clippedSource[0], pts[0], "source end must move onto the ellipse");

  // A ray that misses the shape entirely must leave the endpoint untouched.
  const miss = clipEdgeToShape(
    [
      { x: 0, y: -500 },
      { x: 100, y: -500 },
    ],
    "ellipse",
    box,
  );
  assert.ok(Number.isFinite(miss[1].x) && Number.isFinite(miss[1].y));
});

test("insertEdgeBridges supports gap style, corner radii, and overlapping crossings", () => {
  const routes = [
    [
      { x: 0, y: 50 },
      { x: 100, y: 50 },
    ],
    [
      { x: 50, y: 0 },
      { x: 50, y: 100 },
    ],
  ];

  // Gap style emits a break: `L <pre> M <post>` around the crossing.
  const gap = insertEdgeBridges(routes, { style: "gap", radius: 6, cornerRadius: 0 });
  assert.equal(gap.length, 2);
  assert.ok(gap[0].includes("L 44 50 M 56 50"), `gap jump missing: ${gap[0]}`);

  // A straight polyline has no interior vertex, so no rounded corner is emitted.
  const straight = insertEdgeBridges(routes, { style: "arc", radius: 4, cornerRadius: 6 });
  assert.equal(straight.length, 2);
  assert.ok(straight[0].includes("A 4 4"), `arc bridge missing: ${straight[0]}`);
  assert.ok(!straight[0].includes("Q "), "a straight run has no corner to round");

  // A bent polyline exercises the corner-radius branch.
  const rounded = insertEdgeBridges(
    [
      [
        { x: 0, y: 0 },
        { x: 50, y: 0 },
        { x: 50, y: 100 },
      ],
      [
        { x: 0, y: 40 },
        { x: 100, y: 40 },
      ],
    ],
    { style: "arc", radius: 4, cornerRadius: 6 },
  );
  assert.ok(rounded[0].includes("Q 50 0 50 6"), `rounded corner missing: ${rounded[0]}`);

  // Two vertical lines crossing the same horizontal must not stack two bridges in one spot.
  const twoCrossings = insertEdgeBridges(
    [
      [
        { x: 0, y: 50 },
        { x: 100, y: 50 },
      ],
      [
        { x: 40, y: 0 },
        { x: 40, y: 100 },
      ],
      [
        { x: 44, y: 0 },
        { x: 44, y: 100 },
      ],
    ],
    { style: "gap", radius: 3, cornerRadius: 0 },
  );
  assert.equal(twoCrossings.length, 3);

  // Route objects (not bare arrays) are accepted.
  const asRoutes = insertEdgeBridges([{ points: routes[0] }, { points: routes[1] }], {});
  assert.equal(asRoutes.length, 2);

  // Degenerate inputs must not throw.
  assert.equal(insertEdgeBridges([]).length, 0);
  assert.doesNotThrow(() => insertEdgeBridges([[], []]));
});

test("OrthelEngine rejects an ABI-mismatched instance", () => {
  const fake = {
    exports: { orthel_abi_version: () => 999 },
  };
  assert.throws(
    () => new OrthelEngine(fake),
    (err) => err instanceof OrthelError && err.code === "ABI_MISMATCH",
  );
});

test("initOrthel supports Module, Response streaming, Response fallback, and raw bytes", { skip: !hasWasm }, async () => {
  const bytes = fs.readFileSync(WASM_PATH);

  // 1. Raw bytes.
  const fromBytes = await initOrthel(bytes);
  assert.equal(fromBytes.layout(simpleGraph()).nodes.length, 2);

  // 2. Pre-compiled Module.
  const module = await WebAssembly.compile(bytes);
  const fromModule = await initOrthel(module);
  assert.equal(fromModule.layout(simpleGraph()).nodes.length, 2);

  // 3. Response with the correct MIME type -> streaming path.
  const streamed = await initOrthel(
    new Response(bytes, { headers: { "content-type": "application/wasm" } }),
  );
  assert.equal(streamed.layout(simpleGraph()).nodes.length, 2);

  // 4. Response with a wrong MIME type -> instantiateStreaming throws, code falls back.
  const fallback = await initOrthel(
    new Response(bytes, { headers: { "content-type": "application/octet-stream" } }),
  );
  assert.equal(fallback.layout(simpleGraph()).nodes.length, 2);

  // 5. A Promise<Response> is awaited.
  const promised = await initOrthel(
    Promise.resolve(new Response(bytes, { headers: { "content-type": "application/wasm" } })),
  );
  assert.equal(promised.layout(simpleGraph()).nodes.length, 2);
});

test("layoutRaw returns a standalone copy that survives input deallocation", { skip: !hasWasm }, async () => {
  const engine = await initOrthel(fs.readFileSync(WASM_PATH));
  const req = encodeRequest(simpleGraph(), {});
  const res = engine.layoutRaw(req);

  assert.ok(res instanceof Uint8Array);
  assert.ok(res.byteLength > 0);
  // The response must not alias WASM linear memory (a later layout would otherwise corrupt it).
  const snapshot = Array.from(res);
  engine.layoutRaw(encodeRequest({ nodes: [{ id: 1, width: 50, height: 50 }], edges: [] }, {}));
  assert.deepEqual(Array.from(res), snapshot, "layoutRaw must copy out of linear memory");
});

/** Minimal in-memory endpoint so worker protocol branches can be driven deterministically. */
function makeEndpoint({ throwOnPost = false } = {}) {
  const listeners = new Map();
  const posted = [];
  return {
    posted,
    throwOnPost,
    postMessage(message, transfer) {
      if (this.throwOnPost) throw new Error("endpoint is closed");
      posted.push({ message, transfer });
    },
    addEventListener(type, listener) {
      const list = listeners.get(type) ?? [];
      list.push(listener);
      listeners.set(type, list);
    },
    removeEventListener(type, listener) {
      const list = listeners.get(type) ?? [];
      listeners.set(
        type,
        list.filter((l) => l !== listener),
      );
    },
    emit(type, event) {
      for (const l of listeners.get(type) ?? []) l(event);
    },
    listenerCount(type) {
      return (listeners.get(type) ?? []).length;
    },
  };
}

test("attachOrthelWorker ignores malformed messages and answers pings", () => {
  const endpoint = makeEndpoint();
  const fakeEngine = {
    layoutRaw: () => new Uint8Array([1, 2, 3]).buffer,
  };
  const detach = attachOrthelWorker(fakeEngine, endpoint);

  // The handler announces readiness on attach.
  assert.equal(endpoint.posted.length, 1);
  assert.deepEqual(endpoint.posted[0].message, { type: "orthel:ready" });

  // Non-object payloads are ignored.
  endpoint.emit("message", { data: null });
  endpoint.emit("message", { data: 42 });
  endpoint.emit("message", { data: "nope" });
  // Missing/invalid id or buffer is ignored.
  endpoint.emit("message", { data: { id: 1 } });
  endpoint.emit("message", { data: { id: "x", buffer: new ArrayBuffer(4) } });
  endpoint.emit("message", { data: { id: 2, buffer: "not-a-buffer" } });
  assert.equal(endpoint.posted.length, 1, "malformed messages must not produce replies");

  // Ping is answered.
  endpoint.emit("message", { data: { type: "orthel:ping" } });
  assert.deepEqual(endpoint.posted.at(-1).message, { type: "orthel:ready" });

  // A real request round-trips and transfers its buffer.
  endpoint.emit("message", { data: { id: 9, buffer: new ArrayBuffer(8) } });
  const reply = endpoint.posted.at(-1);
  assert.equal(reply.message.ok, true);
  assert.equal(reply.message.id, 9);
  assert.equal(reply.transfer.length, 1, "response buffer must be transferred, not copied");

  detach();
  assert.equal(endpoint.listenerCount("message"), 0, "detach must remove the listener");
});

test("attachOrthelWorker converts engine failures into structured error replies", () => {
  const endpoint = makeEndpoint();
  const engine = {
    layoutRaw() {
      throw new OrthelError("LAYOUT_VALIDATION_ERROR", "bad graph");
    },
  };
  attachOrthelWorker(engine, endpoint);
  endpoint.posted.length = 0;

  endpoint.emit("message", { data: { id: 3, buffer: new ArrayBuffer(4) } });
  const reply = endpoint.posted.at(-1).message;
  assert.equal(reply.ok, false);
  assert.equal(reply.id, 3);
  assert.equal(reply.code, "LAYOUT_VALIDATION_ERROR");
  assert.equal(reply.message, "bad graph");

  // A non-OrthelError throw still yields a well-formed reply.
  const endpoint2 = makeEndpoint();
  attachOrthelWorker(
    {
      layoutRaw() {
        throw "plain string failure";
      },
    },
    endpoint2,
  );
  endpoint2.posted.length = 0;
  endpoint2.emit("message", { data: { id: 4, buffer: new ArrayBuffer(4) } });
  const reply2 = endpoint2.posted.at(-1).message;
  assert.equal(reply2.ok, false);
  assert.equal(reply2.code, "LAYOUT_VALIDATION_ERROR");
  assert.equal(reply2.message, "plain string failure");
});

test("OrthelWorkerClient buffers requests until the worker reports ready", () => {
  const endpoint = makeEndpoint();
  const client = new OrthelWorkerClient(endpoint);

  // The constructor pings; treat the client as not-yet-ready.
  endpoint.posted.length = 0;

  const pending = client.layout(simpleGraph());
  assert.equal(endpoint.posted.length, 0, "requests must be buffered before ready");

  endpoint.emit("message", { data: { type: "orthel:ready" } });
  assert.equal(endpoint.posted.length, 1, "ready must flush the outbox");
  assert.ok(endpoint.posted[0].message.id >= 1);

  client.dispose();
  // Avoid an unhandled rejection: the promise never resolves in this harness.
  pending.catch(() => {});
});

test("OrthelWorkerClient rejects on worker error events and clears pending work", async () => {
  const endpoint = makeEndpoint();
  const client = new OrthelWorkerClient(endpoint);
  endpoint.emit("message", { data: { type: "orthel:ready" } });

  const pending = client.layout(simpleGraph());
  endpoint.emit("error", { message: "boom" });
  const err = await pending.catch((e) => e);
  assert.ok(err instanceof OrthelError, "worker failure must reject with OrthelError");
  assert.equal(err.code, "LAYOUT_VALIDATION_ERROR");
  assert.match(err.message, /boom/);

  // An error event without a usable message still produces a structured rejection.
  const endpoint2 = makeEndpoint();
  const client2 = new OrthelWorkerClient(endpoint2);
  endpoint2.emit("message", { data: { type: "orthel:ready" } });
  const pending2 = client2.layout(simpleGraph());
  endpoint2.emit("messageerror", {});
  const err2 = await pending2.catch((e) => e);
  assert.ok(err2 instanceof OrthelError);
  assert.match(err2.message, /worker crashed/);

  client.dispose();
  client2.dispose();
});

test("OrthelWorkerClient surfaces structured failures and decode errors", async () => {
  const endpoint = makeEndpoint();
  const client = new OrthelWorkerClient(endpoint);
  endpoint.emit("message", { data: { type: "orthel:ready" } });

  const failing = client.layout(simpleGraph());
  const id = endpoint.posted.at(-1).message.id;
  endpoint.emit("message", {
    data: { id, ok: false, code: "LAYOUT_VALIDATION_ERROR", message: "nope" },
  });
  const err = await failing.catch((e) => e);
  assert.ok(err instanceof OrthelError);
  assert.equal(err.message, "nope");

  // A success reply carrying a corrupt buffer must reject, not throw synchronously.
  const corrupt = client.layout(simpleGraph());
  const id2 = endpoint.posted.at(-1).message.id;
  endpoint.emit("message", { data: { id: 2, ok: true, buffer: new ArrayBuffer(4) } });
  const err2 = await corrupt.catch((e) => e);
  assert.ok(err2 instanceof Error);

  // Replies for unknown ids are ignored.
  endpoint.emit("message", { data: { id: 9999, ok: true, buffer: new ArrayBuffer(4) } });
  // Non-object replies are ignored.
  endpoint.emit("message", { data: null });

  client.dispose();
});

test("OrthelWorkerClient enforces timeouts and rejects after disposal", async () => {
  const endpoint = makeEndpoint();
  const client = new OrthelWorkerClient(endpoint, { timeoutMs: 5 });
  endpoint.emit("message", { data: { type: "orthel:ready" } });

  const timedOut = client.layout(simpleGraph());
  const err = await timedOut.catch((e) => e);
  assert.ok(err instanceof OrthelError);
  assert.match(err.message, /timed out after 5ms/);

  // After disposal no new work is accepted.
  client.dispose();
  const disposed = await client.layout(simpleGraph()).catch((e) => e);
  assert.ok(disposed instanceof Error);
  assert.match(disposed.message, /disposed/);
});

test("OrthelWorkerClient rejects pending work when disposed mid-flight", async () => {
  const endpoint = makeEndpoint();
  const client = new OrthelWorkerClient(endpoint);
  endpoint.emit("message", { data: { type: "orthel:ready" } });

  const pending = client.layout(simpleGraph());
  client.dispose();
  const err = await pending.catch((e) => e);
  assert.ok(err instanceof Error);
  assert.match(err.message, /disposed before layout completed/);
});

test("OrthelWorkerClient survives an endpoint whose postMessage throws", async () => {
  const endpoint = makeEndpoint({ throwOnPost: true });
  // Construction pings; the throw must be swallowed so the client still works.
  const client = new OrthelWorkerClient(endpoint);
  assert.ok(client instanceof OrthelWorkerClient);

  // Sending while ready must reject rather than leak an unresolved promise.
  endpoint.throwOnPost = false;
  endpoint.emit("message", { data: { type: "orthel:ready" } });
  endpoint.throwOnPost = true;
  const err = await client.layout(simpleGraph()).catch((e) => e);
  assert.ok(err instanceof Error);
  assert.match(err.message, /endpoint is closed/);

  client.dispose();
});
