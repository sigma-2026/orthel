/**
 * Third coverage wave: ELK option parsing edge cases, ELK polyline trimming,
 * SVG contour clipping for pills, response truncation guards, and worker flush errors.
 */

import "../../../scripts/ts-test-loader.mjs";

import assert from "node:assert/strict";
import test from "node:test";

const {
  clipEdgeToShape,
  decodeResponseView,
  edgeMidpoint,
  extractJunctionPoints,
  OrthelWorkerClient,
} = await import("orthel");

const {
  mapElkLabelPlacement,
  mapElkPortConstraint,
  mapElkPortSide,
  parseElkMinSize,
  parseElkPadding,
  parseElkPaddingDetails,
} = await import("@orthel/elk-compat");

// ---------------------------------------------------------------------------
// ELK padding parsing
// ---------------------------------------------------------------------------

test("parseElkPadding accepts plain numbers and numeric strings", () => {
  assert.equal(parseElkPadding(undefined), undefined);
  assert.deepEqual(parseElkPaddingDetails(24), { uniform: 24 });
  // Negative padding is meaningless and must be rejected.
  assert.equal(parseElkPaddingDetails(-1), undefined);
  assert.equal(parseElkPaddingDetails(Number.NaN), undefined);

  assert.deepEqual(parseElkPaddingDetails("24"), { uniform: 24 });
  assert.deepEqual(parseElkPaddingDetails("  16.5  "), { uniform: 16.5 });
  assert.equal(parseElkPaddingDetails("-3"), undefined);
});

test("parseElkPadding parses named ELK sides and surfaces a distinct top value", () => {
  // Uniform named padding reports no distinct top.
  assert.deepEqual(parseElkPaddingDetails("[top=20,left=20,bottom=20,right=20]"), {
    uniform: 20,
  });

  // An asymmetric header padding must be reported separately: `top` differs from the average.
  const asymmetric = parseElkPaddingDetails("[top=48,left=20,bottom=20,right=20]");
  assert.ok(asymmetric, "asymmetric padding must parse");
  assert.equal(asymmetric.top, 48, "the header padding must be surfaced as `top`");
  // The uniform value is the average of the non-top sides.
  assert.equal(asymmetric.uniform, 20);

  // Only `top` given: the uniform value falls back to it, so no separate top is reported.
  assert.deepEqual(parseElkPaddingDetails("[top=12]"), { uniform: 12 });
});

test("parseElkPadding falls back to averaging positional numbers", () => {
  // Bracketed numbers without names are averaged.
  assert.deepEqual(parseElkPaddingDetails("[10,20,30,40]"), { uniform: 25 });
  // A negative average is rejected.
  assert.equal(parseElkPaddingDetails("[-10,-20]"), undefined);
  // No numbers at all.
  assert.equal(parseElkPaddingDetails("[]"), undefined);
  assert.equal(parseElkPaddingDetails("padding"), undefined);
});

test("parseElkMinSize handles numbers, tuples with and without parens, and rejects junk", () => {
  assert.equal(parseElkMinSize(undefined), undefined);
  assert.deepEqual(parseElkMinSize(100), { width: 100, height: 100 });
  // Non-positive numeric input is meaningless.
  assert.equal(parseElkMinSize(0), undefined);
  assert.equal(parseElkMinSize(-5), undefined);

  assert.deepEqual(parseElkMinSize("(120, 60)"), { width: 120, height: 60 });
  assert.deepEqual(parseElkMinSize("120,60"), { width: 120, height: 60 });
  assert.deepEqual(parseElkMinSize("120 60"), { width: 120, height: 60 });

  // A single number cannot describe a box.
  assert.equal(parseElkMinSize("120"), undefined);
  assert.equal(parseElkMinSize(""), undefined);
  assert.equal(parseElkMinSize("auto"), undefined);
});

test("ELK enum mappers are case-insensitive and fall back to safe defaults", () => {
  // Undefined input uses the documented default for each mapper.
  assert.equal(mapElkPortSide(undefined), "auto");
  assert.equal(mapElkPortConstraint(undefined), "fixedOrder");
  assert.equal(mapElkLabelPlacement(undefined), "center");

  // Numeric discriminants map through `String(...)`.
  assert.equal(typeof mapElkPortSide(1), "string");

  // Unrecognised names fall back rather than throwing.
  assert.equal(mapElkPortSide("diagonal"), "auto");
  assert.equal(mapElkPortConstraint("chaos"), "fixedOrder");
  assert.equal(mapElkLabelPlacement("corner"), "center");

  // Known names are case-insensitive.
  assert.equal(mapElkPortSide("NORTH"), mapElkPortSide("north"));
  assert.equal(mapElkPortConstraint("FIXEDSIDE"), mapElkPortConstraint("fixedSide"));
  assert.equal(mapElkLabelPlacement("HEAD"), mapElkLabelPlacement("head"));
});

// ---------------------------------------------------------------------------
// SVG: pill clipping and junction directions
// ---------------------------------------------------------------------------

test("clipEdgeToShape handles the pill contour on both caps", () => {
  // A wide, short pill: the left/right caps are semicircles of radius r = height / 2.
  const pill = { x: 100, y: 100, width: 200, height: 60 };

  // Horizontal ray entering the left cap above the centre line.
  const left = clipEdgeToShape(
    [
      { x: 0, y: 112 },
      { x: 100, y: 112 },
    ],
    "pill",
    pill,
  );
  assert.ok(left[1].x > pill.x, "the clipped endpoint must move onto the cap");
  assert.ok(left[1].x < pill.x + 50, "the clipped endpoint must stay within the cap radius");
  assert.equal(left[1].y, 112, "the ray's y must be preserved");

  // Horizontal ray hitting the right cap.
  const right = clipEdgeToShape(
    [
      { x: 400, y: 112 },
      { x: 300, y: 112 },
    ],
    "pill",
    pill,
  );
  assert.ok(right[1].x < pill.x + pill.width, "the right cap must pull the endpoint inwards");
  assert.ok(right[1].x > pill.x + pill.width - 50);

  // A vertical ray through the straight mid-section hits the flat top edge.
  const top = clipEdgeToShape(
    [
      { x: 200, y: 0 },
      { x: 200, y: 100 },
    ],
    "pill",
    pill,
  );
  assert.equal(top[1].y, pill.y, "a vertical ray through the body must stop at the top edge");
});

test("clipEdgeToShape returns the input untouched when the ray misses every contour", () => {
  const box = { x: 100, y: 100, width: 100, height: 100 };
  const miss = [
    { x: 0, y: 1000 },
    { x: 100, y: 1000 },
  ];
  for (const shape of ["diamond", "ellipse", "pill"]) {
    const out = clipEdgeToShape(miss, shape, box);
    assert.equal(out.length, 2, `${shape} must not drop points`);
    for (const p of out) {
      assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y), `${shape} produced NaN`);
    }
  }
});

test("extractJunctionPoints reports only vertices where three or more branches meet", () => {
  // A T-junction: the horizontal segment ENDS on the vertical segment's interior. The shared
  // vertex at (50, 50) has three directions (W, N, S), so it is a junction.
  const tJunction = extractJunctionPoints([
    [
      { x: 0, y: 50 },
      { x: 50, y: 50 },
    ],
    [
      { x: 50, y: 0 },
      { x: 50, y: 100 },
    ],
  ]);
  assert.deepEqual(tJunction, [{ x: 50, y: 50 }], "a 3-branch vertex is a junction");

  // An X-crossing where neither polyline has a vertex at the intersection is NOT reported:
  // the function works on polyline vertices, not on geometric intersections.
  const crossing = extractJunctionPoints([
    [
      { x: 0, y: 50 },
      { x: 100, y: 50 },
    ],
    [
      { x: 50, y: 0 },
      { x: 50, y: 100 },
    ],
  ]);
  assert.deepEqual(crossing, [], "a body-only crossing has no shared vertex to report");

  // Two collinear halves meeting end-to-end are not a junction (only 2 directions).
  const collinear = extractJunctionPoints([
    [
      { x: 0, y: 10 },
      { x: 50, y: 10 },
    ],
    [
      { x: 50, y: 10 },
      { x: 100, y: 10 },
    ],
  ]);
  assert.deepEqual(collinear, [], "a straight pass-through is not a junction");

  // Three routes sharing one vertex still collapse to a single entry.
  const triple = extractJunctionPoints([
    [
      { x: 0, y: 50 },
      { x: 50, y: 50 },
    ],
    [
      { x: 50, y: 0 },
      { x: 50, y: 50 },
    ],
    [
      { x: 50, y: 50 },
      { x: 50, y: 100 },
    ],
  ]);
  assert.deepEqual(triple, [{ x: 50, y: 50 }], "coincident junctions must dedupe");
});

test("edgeMidpoint interpolates inside a segment rather than snapping to a vertex", () => {
  // The midpoint of this polyline falls strictly inside the long second segment.
  const mid = edgeMidpoint([
    { x: 0, y: 0 },
    { x: 10, y: 0 },
    { x: 100, y: 0 },
  ]);
  assert.equal(mid.y, 0);
  assert.ok(mid.x > 10 && mid.x < 100, `midpoint must lie inside the long segment, got ${mid.x}`);

  // A symmetric two-segment path puts the midpoint exactly on the shared vertex.
  assert.deepEqual(
    edgeMidpoint([
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
    ]),
    { x: 10, y: 0 },
  );
});

// ---------------------------------------------------------------------------
// Response decoding: truncation guards for ports, edges and groups
// ---------------------------------------------------------------------------

/** Build a syntactically valid OTHL response with the given section counts. */
function buildResponse({ nodes = 0, ports = 0, edges = [], groups = 0 }) {
  const nodeBytes = nodes * 28;
  const portBytes = ports * 20;
  const edgeBytes = edges.reduce((sum, ptCount) => sum + 12 + ptCount * 8, 0);
  const groupBytes = groups * 20;
  const total = 48 + nodeBytes + portBytes + edgeBytes + groupBytes;

  const buf = new Uint8Array(total);
  const dv = new DataView(buf.buffer);
  dv.setUint32(0, 0x4c48544f, true);
  dv.setUint32(4, 1, true);
  dv.setFloat32(8, 500, true);
  dv.setFloat32(12, 300, true);
  dv.setUint32(16, nodes, true);
  dv.setUint32(20, ports, true);
  dv.setUint32(24, edges.length, true);
  dv.setUint32(28, groups, true);
  dv.setUint32(32, 3, true);
  dv.setUint32(36, 1, true);
  dv.setUint32(40, 2, true);
  dv.setFloat32(44, 7.5, true);

  let off = 48 + nodeBytes + portBytes;
  for (const ptCount of edges) {
    dv.setUint32(off, 1, true);
    dv.setUint32(off + 4, 0, true);
    dv.setUint32(off + 8, ptCount, true);
    off += 12 + ptCount * 8;
  }
  return buf;
}

test("decodeResponseView rejects a response whose port section is short", () => {
  const good = buildResponse({ nodes: 1, ports: 2 });
  const view = decodeResponseView(good);
  assert.equal(view.portCount, 2);

  // Chop one port record: the guard must fire with a TRUNCATED_BUFFER error.
  assert.throws(
    () => decodeResponseView(good.subarray(0, 48 + 28 + 20)),
    (err) => err.message.includes("unexpected end") || err.code === "TRUNCATED_BUFFER",
  );
});

test("decodeResponseView rejects a response whose edge payload is short", () => {
  const good = buildResponse({ nodes: 1, edges: [4] });
  assert.equal(decodeResponseView(good).edgePointOffsets[1], 4);

  // Truncate inside the edge point payload.
  assert.throws(() => decodeResponseView(good.subarray(0, good.length - 8)));
});

test("decodeResponseView rejects a truncated group section", () => {
  const good = buildResponse({ groups: 2 });
  assert.equal(decodeResponseView(good).groupCount, 2);
  assert.throws(() => decodeResponseView(good.subarray(0, good.length - 4)));
});

test("decodeResponseView exposes metrics and edge flags from the wire", () => {
  const buf = buildResponse({ edges: [2] });
  const dv = new DataView(buf.buffer);
  // Mark the single edge as reversed.
  dv.setUint32(48 + 4, 0x1, true);
  const view = decodeResponseView(buf);

  assert.equal(view.metrics.layerCount, 3);
  assert.equal(view.metrics.reversedEdges, 1);
  assert.equal(view.metrics.crossings, 2);
  assert.equal(view.metrics.meanDisplacement, 7.5);
  assert.equal(view.width, 500);
  assert.equal(view.height, 300);
  assert.equal(view.edgeCount, 1);
});

// ---------------------------------------------------------------------------
// Worker: outbox flush failure path
// ---------------------------------------------------------------------------

test("OrthelWorkerClient rejects buffered work when the flush itself throws", async () => {
  const listeners = new Map();
  let closed = true;
  const endpoint = {
    postMessage() {
      if (closed) throw new Error("port closed");
    },
    addEventListener(type, fn) {
      listeners.set(type, [...(listeners.get(type) ?? []), fn]);
    },
    removeEventListener() {},
  };

  const client = new OrthelWorkerClient(endpoint);
  // The ready handshake is what triggers `#flushOutbox`; until then work is buffered.
  const pending = client.layout({
    nodes: [
      { id: 1, width: 10, height: 10 },
      { id: 2, width: 10, height: 10 },
    ],
    edges: [{ id: 0, sourceNode: 0, targetNode: 1 }],
  });

  // Opening the port is not required: flushing must surface `port closed` as a rejection
  // rather than leaving the promise pending forever.
  for (const fn of listeners.get("message") ?? []) {
    fn({ data: { type: "orthel:ready" } });
  }

  const err = await pending.catch((e) => e);
  assert.ok(err instanceof Error);
  assert.match(err.message, /port closed/);

  closed = false;
  client.dispose();
});
