import "../../../scripts/ts-test-loader.mjs";

import test from "node:test";
import assert from "node:assert/strict";

const {
  decodeRequest,
  decodeResponse,
  decodeResponseView,
  edgeMidpoint,
  encodeRequest,
  extractJunctionPoints,
  OTHL_MAGIC,
  OTHL_VERSION,
  OrthelError,
  pointsToPolylineAttr,
  pointsToSplineSvgPath,
  pointsToSvgPath,
  REQ_EDGE_BYTES,
  REQ_HEADER_BYTES,
  REQ_NODE_BYTES,
  REQ_OPTIONS_BYTES,
  REQ_PORT_BYTES,
} = await import("orthel");

test("OTHL v1 request header & byte layout matches Rust orthel-abi spec", () => {
  const bytes = encodeRequest({
    nodes: [
      { id: 1, width: 120, height: 48 },
      { id: 2, width: 140, height: 56, groupId: 7 },
    ],
    ports: [
      { id: 10, nodeIndex: 0, side: "east", order: 0 },
      { id: 20, nodeIndex: 1, side: "west", order: 0 },
    ],
    edges: [{ id: 100, sourceNode: 0, sourcePort: 0, targetNode: 1, targetPort: 1 }],
  });

  const expectedLength =
    REQ_HEADER_BYTES +
    REQ_OPTIONS_BYTES +
    2 * REQ_NODE_BYTES +
    2 * REQ_PORT_BYTES +
    1 * REQ_EDGE_BYTES;
  assert.equal(expectedLength, 176);
  assert.equal(bytes.byteLength, 176);

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  assert.equal(view.getUint32(0, true), OTHL_MAGIC);
  assert.equal(view.getUint32(4, true), OTHL_VERSION);
  assert.equal(view.getUint32(8, true), 2); // nodes
  assert.equal(view.getUint32(12, true), 2); // ports
  assert.equal(view.getUint32(16, true), 1); // edges
  assert.equal(view.getUint32(20, true), 0); // prev nodes
  assert.equal(String.fromCharCode(bytes[0], bytes[1], bytes[2], bytes[3]), "OTHL");
});

test("decodeResponse rejects invalid magic and truncated buffers with structured OrthelError", () => {
  assert.throws(
    () => decodeResponse(new Uint8Array(8)),
    (err) => err instanceof OrthelError && err.code === "TRUNCATED_BUFFER",
  );

  const badMagic = new Uint8Array(48);
  assert.throws(
    () => decodeResponse(badMagic),
    (err) => err instanceof OrthelError && err.code === "INVALID_RESPONSE",
  );

  const badVersion = new Uint8Array(48);
  const view = new DataView(badVersion.buffer);
  view.setUint32(0, OTHL_MAGIC, true);
  view.setUint32(4, 99, true);
  assert.throws(
    () => decodeResponse(badVersion),
    (err) => err instanceof OrthelError && err.code === "ABI_MISMATCH",
  );

  assert.throws(
    () => decodeResponseView(new Uint8Array(8)),
    (err) => err instanceof OrthelError && err.code === "TRUNCATED_BUFFER",
  );
  assert.throws(
    () => decodeResponseView(badMagic),
    (err) => err instanceof OrthelError && err.code === "INVALID_RESPONSE",
  );
  assert.throws(
    () => decodeResponseView(badVersion),
    (err) => err instanceof OrthelError && err.code === "ABI_MISMATCH",
  );
});

test("encodeRequest <-> decodeRequest roundtrips placementStrategy, nested groups, and edge labels", () => {
  const graph = {
    nodes: [
      { id: 1, width: 120, height: 48, groupId: 3, portConstraint: "fixedSide", layerHint: 0 },
      { id: 2, width: 140, height: 56, groupId: 3 },
    ],
    ports: [{ id: 10, nodeIndex: 0, side: "east", order: 1, offsetX: 120, offsetY: 24 }],
    edges: [
      { id: 99, sourceNode: 0, sourcePort: 0, targetNode: 1, labelWidth: 64, labelHeight: 18 },
    ],
    groups: [
      { id: 1 },
      { id: 3, parentGroup: 1 },
    ],
  };
  const encoded = encodeRequest(graph, {
    direction: "down",
    stabilityWeight: 0.75,
    placementStrategy: "compact",
    layeringStrategy: "longestPath",
    algorithm: "tree",
  });
  const decoded = decodeRequest(encoded);
  assert.equal(decoded.options.direction, "down");
  assert.equal(decoded.options.placementStrategy, "compact");
  assert.equal(decoded.options.layeringStrategy, "longestPath");
  assert.equal(decoded.options.algorithm, "tree");
  assert.equal(decoded.graph.nodes[0].groupId, 3);
  assert.equal(decoded.graph.nodes[0].portConstraint, "fixedSide");
  assert.equal(decoded.graph.nodes[0].layerHint, 0);
  assert.equal(decoded.graph.edges[0].sourcePort, 0);
  assert.equal(decoded.graph.edges[0].labelWidth, 64);
  assert.equal(decoded.graph.edges[0].labelHeight, 18);
  assert.deepEqual(decoded.graph.groups, [
    { id: 1 },
    { id: 3, parentGroup: 1 },
  ]);
});

test("SVG helpers generate rounded paths, splines, junction points, polyline attrs, and midpoints", () => {
  const pts = [
    { x: 0, y: 0 },
    { x: 100, y: 0 },
    { x: 100, y: 100 },
  ];
  const path = pointsToSvgPath(pts, 10);
  assert.ok(path.startsWith("M 0 0 L 90 0 Q 100 0 100 10 L 100 100"));
  assert.equal(pointsToPolylineAttr(pts), "0,0 100,0 100,100");
  assert.deepEqual(edgeMidpoint(pts), { x: 100, y: 0 });

  const spline = pointsToSplineSvgPath(pts, 0.5);
  assert.ok(spline.startsWith("M 0 0 C "));
  assert.ok(spline.endsWith(" 100 100"));
  assert.equal(pointsToSplineSvgPath(pts, 0), "M 0 0 L 100 0 L 100 100");

  const jpts = extractJunctionPoints([
    [
      { x: 0, y: 50 },
      { x: 100, y: 50 },
      { x: 100, y: 0 },
    ],
    [
      { x: 0, y: 50 },
      { x: 100, y: 50 },
      { x: 100, y: 100 },
    ],
  ]);
  assert.deepEqual(jpts, [{ x: 100, y: 50 }]);
});

test("encodeRequest <-> decodeRequest roundtrips ext options, model order, fixedRatio, and labelPlacement", () => {
  const graph = {
    nodes: [
      { id: 1, width: 100, height: 80, groupId: 1, portConstraint: "fixedRatio" },
      { id: 2, width: 100, height: 80 },
    ],
    ports: [{ id: 10, nodeIndex: 0, side: "east", order: 0, offsetX: 0.25, offsetY: 0 }],
    edges: [
      {
        id: 1,
        sourceNode: 0,
        sourcePort: 0,
        targetNode: 1,
        labelWidth: 40,
        labelHeight: 16,
        labelPlacement: "head",
      },
      {
        id: 2,
        sourceNode: 0,
        targetNode: 1,
        labelWidth: 40,
        labelHeight: 16,
        labelPlacement: "tail",
      },
    ],
  };
  const encoded = encodeRequest(graph, {
    groupPadding: 16,
    groupPaddingTop: 44,
    aspectRatio: 1.75,
    preserveModelOrder: true,
  });
  const decoded = decodeRequest(encoded);
  assert.equal(decoded.options.groupPadding, 16);
  assert.equal(decoded.options.groupPaddingTop, 44);
  assert.equal(decoded.options.aspectRatio, 1.75);
  assert.equal(decoded.options.preserveModelOrder, true);
  assert.equal(decoded.graph.nodes[0].portConstraint, "fixedRatio");
  assert.equal(decoded.graph.edges[0].labelPlacement, "head");
  assert.equal(decoded.graph.edges[1].labelPlacement, "tail");
});
