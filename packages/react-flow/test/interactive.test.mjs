import "../../../scripts/ts-test-loader.mjs";
import assert from "node:assert/strict";
import test from "node:test";
const { routeReactFlowEdges, FlowRoutingSession, createFlowStream } =
  await import("@orthel/react-flow");
const node = (id, x, y, w = 80, h = 60, extra = {}) => ({
  id,
  position: { x, y },
  width: w,
  height: h,
  ...extra,
});
const edge = (id, source, target, extra = {}) => ({
  id,
  source,
  target,
  ...extra,
});
const pts = (e) => e.data.orthelPoints;
function clear(points, boxes) {
  assert.ok(points.length >= 2);
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1],
      b = points[i];
    assert.ok(a.x === b.x || a.y === b.y);
    for (const {
      position: { x, y },
      width: w,
      height: h,
    } of boxes)
      assert.ok(
        !(
          Math.max(a.x, b.x) > x &&
          Math.min(a.x, b.x) < x + w &&
          Math.max(a.y, b.y) > y &&
          Math.min(a.y, b.y) < y + h
        ),
      );
  }
}
test("named fractional, ratio and measured handles survive nested routing and self-loops", () => {
  const nodes = [
    node("parent", 20, 30, 600, 350),
    node("s", 10, 10, 100, 100, {
      parentId: "parent",
      portConstraint: "fixedRatio",
      handles: [
        { id: "yes", side: "east", offsetY: 0.205 },
        { id: "no", side: "east", offsetY: 0.805 },
      ],
    }),
    node("t", 400, 50),
  ];
  const edges = [
    edge("yes", "s", "t", { sourceHandle: "yes" }),
    edge("no", "s", "t", { sourceHandle: "no" }),
    edge("loop", "s", "s", { sourceHandle: "yes", targetHandle: "no" }),
  ];
  const out = routeReactFlowEdges(nodes, edges, {
    getHandleBounds: (id, role) =>
      id === "t" && role === "target"
        ? { x: -4, y: 8, width: 8, height: 8, position: "left" }
        : undefined,
  });
  assert.deepEqual(pts(out[0])[0], { x: 130, y: 60.5 });
  assert.deepEqual(pts(out[1])[0], { x: 130, y: 120.5 });
  assert.deepEqual(pts(out[0]).at(-1), { x: 396, y: 62 });
  assert.deepEqual(pts(out[2]).at(-1), pts(out[1])[0]);
  for (const e of out) clear(pts(e), [node("s", 30, 40, 100, 100), nodes[2]]);
});
test("a nonincident moved obstacle invalidates an old route; distant edge and metadata survive", () => {
  const s = new FlowRoutingSession(),
    ns = [
      node("a", 0, 0),
      node("b", 400, 0),
      node("c", 0, 250),
      node("d", 400, 250),
      node("box", 190, 130),
    ];
  const es = [edge("ab", "a", "b"), edge("cd", "c", "d")];
  const first = s.route(ns, es);
  ns[4] = node("box", 190, 10);
  const next = s.route(ns, first);
  assert.notDeepEqual(pts(next[0]), pts(first[0]));
  clear(pts(next[0]), ns);
  assert.equal(next[1], first[1]);
  const meta = { ...es[1], data: { status: "done" } };
  const last = s.route([...ns].reverse(), [next[0], meta]);
  assert.equal(last[1].data.status, "done");
  assert.equal(pts(last[1]), pts(next[1]));
  assert.equal(last[0], next[0]);
  s.reset();
  assert.notEqual(s.route(ns, last)[0], last[0]);
});
test("blocked explicit port clears stale geometry and recovers when its obstacle leaves", () => {
  const ns = [node("a", 0, 0), node("b", 300, 0)],
    es = [edge("e", "a", "b")];
  const s = new FlowRoutingSession();
  const a = s.route(ns, es);
  const b = s.route([...ns, node("block", 70, 10, 40, 40)], a);
  assert.deepEqual(pts(b[0]), []);
  assert.equal(b[0].data.orthelPath, "");
  clear(pts(s.route(ns, b)[0]), ns);
});
test("AG-UI patches coalesce; additive branches pin old nodes; snapshots supersede queued work", () => {
  let scene = {
    nodes: [node("a", 0, 0), node("b", 200, 0)],
    edges: [edge("e", "a", "b")],
  };
  const modes = [],
    work = [];
  const stream = createFlowStream({
    read: () => scene,
    schedule: (f) => work.push(f),
    nonGeometricPath: (path) => path.endsWith("/data/status"),
    layout: (nodes, edges) => ({
      nodes,
      edges: routeReactFlowEdges(nodes, edges),
    }),
    publish: (result, mode) => {
      scene = result;
      modes.push(mode);
    },
  });
  stream.notify({ type: "STATE_SNAPSHOT" });
  work.shift()();
  const [a, b] = scene.nodes,
    oldEdge = scene.edges[0];
  const delta = (op, path, from) =>
    stream.notify({ type: "STATE_DELTA", delta: [{ op, path, from }] });
  delta("replace", "/nodes/0/data/status");
  assert.equal(work.length, 0);
  scene = {
    nodes: [...scene.nodes, node("d", 0, 0), node("c", 0, 0)],
    edges: [...scene.edges, edge("cd", "c", "d"), edge("bc", "b", "c")],
  };
  delta("add", "/nodes/-");
  delta("add", "/edges/-");
  assert.equal(work.length, 1);
  work.shift()();
  assert.deepEqual(modes, ["full", "append"]);
  assert.equal(scene.nodes[0], a);
  assert.equal(scene.nodes[1], b);
  assert.equal(scene.edges[0], oldEdge);
  assert.ok(scene.nodes[2].position.x > scene.nodes[3].position.x);
  delta("move", "/nodes/0/data/status", "/nodes/0/width");
  work.shift()();
  assert.equal(modes.at(-1), "full");
  delta("add", "/nodes/-");
  stream.notify({ type: "STATE_SNAPSHOT" });
  work.shift()();
  work.shift()();
  assert.deepEqual(modes, ["full", "append", "full", "full"]);
});

test("React Flow SSR handles with the same ID resolve separately by role", () => {
  const handles = [
    {
      id: "shared",
      type: "source",
      position: "right",
      x: 78,
      y: 6,
      width: 4,
      height: 8,
    },
    {
      id: "shared",
      type: "target",
      position: "left",
      x: -2,
      y: 36,
      width: 4,
      height: 8,
    },
  ];
  const ns = [
    node("a", 0, 0, 80, 60, { handles }),
    node("b", 250, 0, 80, 60, { handles }),
  ];
  const es = [
    edge("ab", "a", "b", { sourceHandle: "shared", targetHandle: "shared" }),
  ];
  const [result] = routeReactFlowEdges(ns, es);
  assert.deepEqual(pts(result)[0], { x: 82, y: 10 });
  assert.deepEqual(pts(result).at(-1), { x: 248, y: 40 });
});

test("drag preserves the interior corridor, including when a measured port has a narrow exit", () => {
  const s = new FlowRoutingSession();
  const base = [
    node("a", 0, 0, 80, 60, { sourcePosition: "right" }),
    node("b", 320, 0, 80, 60, { targetPosition: "left" }),
    node("box", 150, -20, 48, 110),
  ];
  const es = [edge("e", "a", "b")];
  const first = s.route(base, es),
    before = pts(first[0]);
  assert.ok(before.length >= 5);
  const moved = [{ ...base[0], position: { x: 1, y: 4 } }, ...base.slice(1)];
  const after = pts(s.route(moved, first)[0]);
  clear(after, moved);
  assert.deepEqual(after.slice(2, -2), before.slice(2, -2));
  assert.deepEqual(after[0], { x: 81, y: 34 });
  const narrow = [base[0], base[1], node("block", 85, 0, 10, 60)];
  const narrowPoints = pts(routeReactFlowEdges(narrow, es)[0]);
  clear(narrowPoints, narrow);
  assert.deepEqual(narrowPoints[0], { x: 80, y: 30 });
});

test("nested, centered node origins use the parent world top-left for measured anchors", () => {
  const ns = [
    node("p", 250, 250, 400, 400),
    node("a", 80, 80, 80, 40, { parentId: "p", sourcePosition: "right" }),
    node("b", 650, 130, 80, 40, { targetPosition: "left" }),
  ];
  const r = routeReactFlowEdges(ns, [edge("e", "a", "b")], {
    nodeOrigin: [0.5, 0.5],
  });
  assert.deepEqual(pts(r[0])[0], { x: 170, y: 130 });
  assert.deepEqual(pts(r[0]).at(-1), { x: 610, y: 130 });
});

test("a streamed branch can rejoin an existing step without moving either terminal", () => {
  for (const direction of ["right", "down", "left", "up"]) {
    const hz = direction === "left" || direction === "right",
      sign = direction === "left" || direction === "up" ? -1 : 1;
    const a = node("a", 0, 0),
      b = node("b", hz ? sign * 700 : 0, hz ? 0 : sign * 700);
    let scene = { nodes: [a, b], edges: [edge("base", "a", "b")] };
    const modes = [];
    const stream = createFlowStream({
      read: () => scene,
      schedule: (cb) => cb(),
      options: { direction, nodeOrigin: [0.5, 0.5] },
      layout: (nodes, edges) => ({
        nodes,
        edges: routeReactFlowEdges(nodes, edges, { nodeOrigin: [0.5, 0.5] }),
      }),
      publish: (s, mode) => {
        scene = s;
        modes.push(mode);
      },
    });
    stream.notify({ type: "STATE_SNAPSHOT" });
    scene = {
      nodes: [...scene.nodes, node("x", 0, 0), node("y", 0, 0)],
      edges: [
        ...scene.edges,
        edge("ax", "a", "x"),
        edge("xy", "x", "y"),
        edge("yb", "y", "b"),
      ],
    };
    stream.notify({
      type: "STATE_DELTA",
      delta: [
        { op: "add", path: "/nodes/-" },
        { op: "add", path: "/edges/-" },
      ],
    });
    assert.deepEqual(modes, ["full", "append"]);
    assert.equal(scene.nodes[0], a);
    assert.equal(scene.nodes[1], b);
    const p = (n) => (hz ? n.position.x : n.position.y) * sign;
    assert.ok(
      p(a) < p(scene.nodes[2]) &&
        p(scene.nodes[2]) < p(scene.nodes[3]) &&
        p(scene.nodes[3]) < p(b),
    );
    assert.ok(scene.edges.every((e) => pts(e).length >= 2));
  }
});

test("resetting a canvas rejects a worker result from the previous document", async () => {
  const { AsyncFlowLayoutSession } = await import("@orthel/react-flow");
  let resolve;
  const session = new AsyncFlowLayoutSession({
    layout: () =>
      new Promise((done) => {
        resolve = done;
      }),
  });
  const pending = session.layout([node("stale", 0, 0)], []);
  session.resetAll();
  resolve({
    nodes: [],
    edges: [],
    ports: [],
    groups: [],
    metrics: {},
    width: 0,
    height: 0,
  });
  await assert.rejects(pending, { name: "AbortError" });
});

test("repeated branches beside a tight join pin old boxes and reuse their wires; a new cycle uses full layout", () => {
  let scene = {
    nodes: [node("s", 0, 0), node("t", 144, 0)],
    edges: [edge("st", "s", "t")],
  };
  const modes = [];
  const stream = createFlowStream({
    read: () => scene,
    schedule: (f) => f(),
    layout: (nodes, edges) => ({
      nodes,
      edges: routeReactFlowEdges(nodes, edges),
    }),
    publish: (value, mode) => {
      scene = value;
      modes.push(mode);
    },
  });
  stream.notify({ type: "STATE_SNAPSHOT" });
  const delta = () =>
    stream.notify({
      type: "STATE_DELTA",
      delta: [{ op: "add", path: "/edges/-" }],
    });
  for (let i = 0; i < 16; i++) {
    const old = scene,
      id = "step" + i;
    scene = {
      nodes: [...old.nodes, node(id, 0, 0)],
      edges: [...old.edges, edge("from" + i, "s", id), edge("to" + i, id, "t")],
    };
    delta();
    assert.equal(modes.at(-1), "append");
    old.nodes.forEach((n, i) => assert.equal(scene.nodes[i], n));
    old.edges.forEach((e, i) => assert.equal(scene.edges[i], e));
    for (const e of scene.edges) clear(pts(e), scene.nodes);
  }
  scene = { ...scene, edges: [...scene.edges, edge("feedback", "t", "s")] };
  delta();
  assert.equal(modes.at(-1), "full");
});

test("outboard measured handles leave and enter on their declared sides even when collinear", () => {
  // The west-facing target socket protrudes past the source socket. A straight
  // segment would connect their centers but approach both from the wrong side.
  const ns = [node("a", 0, 0), node("b", 190, 0)];
  const bounds = (id, role) =>
    id === "a" && role === "source"
      ? { x: 126, y: 28, width: 4, height: 4, position: "right" }
      : id === "b" && role === "target"
        ? { x: -70, y: 28, width: 4, height: 4, position: "left" }
        : undefined;
  const route = pts(
    routeReactFlowEdges(ns, [edge("e", "a", "b")], {
      getHandleBounds: bounds,
    })[0],
  );
  clear(route, ns);
  assert.deepEqual(route[0], { x: 130, y: 30 });
  assert.deepEqual(route.at(-1), { x: 120, y: 30 });
  assert.ok(route[1].x > 130 && route[1].y === 30);
  assert.ok(route.at(-2).x < 120 && route.at(-2).y === 30);
});

test("unnamed and role-specific handles resolve to the same port for initial layout and dragging", async () => {
  const { StableIdRegistry, buildFlowGraph } = await import(
    "@orthel/react-flow"
  );
  const ns = [
    node("a", 0, 0, 80, 60, {
      handles: [{ side: "south" }, { type: "source", side: "east" }],
    }),
    node("b", 300, 0, 80, 60, { handles: [{ side: "west" }] }),
  ];
  const es = [edge("wire", "a", "b")];
  const { graph } = buildFlowGraph(ns, es, new StableIdRegistry());
  const e = graph.edges[0];
  assert.equal(graph.ports[e.sourcePort].side, "east");
  assert.equal(graph.ports[e.targetPort].side, "west");
  const route = pts(routeReactFlowEdges(ns, es)[0]);
  assert.deepEqual(route[0], { x: 80, y: 30 });
  assert.deepEqual(route.at(-1), { x: 300, y: 30 });
});
