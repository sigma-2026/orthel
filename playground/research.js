// The editable example uses the public adapters, with SVG node positions in layout units.
import {
  createFlowStream,
  FlowLayoutSession,
  FlowRoutingSession,
} from "@orthel/react-flow";

export function researchGraph() {
  const steps = [
    ["input", "Question", "Input", "terminal"],
    ["plan", "Plan", "Agent", "agent"],
    ["search", "Search web", "Tool", "tool"],
    ["read", "Read files", "Tool", "tool"],
    ["calc", "Calculate", "Tool", "tool"],
    ["answer", "Answer", "Output", "terminal"],
  ];
  const nodes = steps.map(([id, title, subtitle, tone]) => ({
    id,
    width: 155,
    height: 66,
    position: { x: 0, y: 0 },
    data: { title, subtitle, tone },
  }));
  const edges = [
    ["input", "plan"],
    ["plan", "search"],
    ["plan", "read"],
    ["plan", "calc"],
    ["search", "answer"],
    ["read", "answer"],
    ["calc", "answer"],
  ].map(([source, target]) => ({ id: source + "-" + target, source, target }));
  return { kind: "react-flow", nodes, edges };
}

export function createResearchEditor(engine, model, options) {
  const layout = new FlowLayoutSession(engine),
    router = new FlowRoutingSession();
  const settings = {
    ...options,
    padding: 18,
    layerSpacing: 54,
    nodeSpacing: 30,
  };
  let metrics, duration, started;
  const outputSide = {
    right: "east",
    left: "west",
    down: "south",
    up: "north",
  }[settings.direction];
  const opposite = {
    east: "west",
    west: "east",
    north: "south",
    south: "north",
  };
  function withHandles(n) {
    const handles = [];
    for (const type of ["source", "target"]) {
      if (
        (type === "source" && n.id === "answer") ||
        (type === "target" && n.id === "input")
      )
        continue;
      const multi = type === "source" ? n.id === "plan" : n.id === "answer";
      const side = type === "source" ? outputSide : opposite[outputSide];
      const along = side === "east" || side === "west";
      for (const slot of multi ? [0, 1, 2] : [1]) {
        const frac = (slot + 1) / 4;
        handles.push({
          type,
          side,
          id: type + slot,
          order: slot,
          offsetX: along ? (side === "east" ? n.width : 0) : n.width * frac,
          offsetY: along ? n.height * frac : side === "south" ? n.height : 0,
        });
      }
    }
    return { ...n, portConstraint: "fixedPosition", handles };
  }
  function withEndpoints(e) {
    const slot = (id) => (id === "search" ? 0 : id === "calc" ? 2 : 1);
    return {
      ...e,
      sourceHandle: "source" + (e.source === "plan" ? slot(e.target) : 1),
      targetHandle: "target" + (e.target === "answer" ? slot(e.source) : 1),
    };
  }
  model.nodes = model.nodes.map(withHandles);
  model.edges = model.edges.map(withEndpoints);
  const stream = createFlowStream({
    read: () => model,
    schedule: (cb) => cb(),
    options: settings,
    layout(nodes, edges) {
      const out = layout.layout(nodes, edges, settings);
      metrics = out.result.metrics;
      return out;
    },
    publish({ nodes, edges }, mode) {
      Object.assign(model, { nodes, edges });
      router.seed(nodes, edges, settings);
      if (mode === "append") metrics = { meanDisplacement: 0 };
      duration = performance.now() - started;
    },
  });
  function refresh() {
    started = performance.now();
    stream.notify({ type: "STATE_SNAPSHOT" });
  }
  refresh();
  return {
    append(n) {
      const id = "branch-" + n;
      model.nodes = [
        ...model.nodes,
        withHandles({
          id,
          width: 155,
          height: 66,
          position: { x: 0, y: 0 },
          data: { title: "Tool " + n, subtitle: "Tool", tone: "tool" },
        }),
      ];
      model.edges = [
        ...model.edges,
        withEndpoints({ id: "plan-" + id, source: "plan", target: id }),
        withEndpoints({ id: id + "-answer", source: id, target: "answer" }),
      ];
      started = performance.now();
      stream.notify({
        type: "STATE_DELTA",
        delta: [
          { op: "add", path: "/nodes/-" },
          { op: "add", path: "/edges/-" },
        ],
      });
    },
    move(id, x, y) {
      started = performance.now();
      model.nodes = model.nodes.map((n) =>
        n.id === id ? { ...n, position: { x, y } } : n,
      );
      model.edges = router.route(model.nodes, model.edges, settings);
      duration = performance.now() - started;
      metrics = {};
    },
    scene() {
      const nodes = model.nodes.map((n) => ({
        ...n.position,
        id: n.id,
        width: n.width,
        height: n.height,
        ...n.data,
      }));
      const edges = model.edges.map((e) => ({
        id: e.id,
        source: e.source,
        target: e.target,
        points: e.data.orthelPoints,
      }));
      const ports = model.nodes.flatMap((n) =>
        n.handles.map((h) => ({
          x: n.position.x + h.offsetX,
          y: n.position.y + h.offsetY,
        })),
      );
      return {
        nodes,
        edges,
        ports,
        groups: [],
        junctions: [],
        metrics,
        layoutMs: duration,
      };
    },
  };
}
