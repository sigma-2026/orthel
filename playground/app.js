import { bindFieldNotes, patchGuide, editSummary } from "./field-notes.js";
import { boundsOf, draw, esc, thumbnail } from "./drawing.js";
import { createResearchEditor } from "./research.js";
import {
  extractJunctionPoints,
  initOrthel,
  pointsToSplineSvgPath,
  pointsToSvgPath,
  toPreviousLayout,
} from "orthel";
import { ElkCompat } from "@orthel/elk-compat";
import { FlowLayoutSession } from "@orthel/react-flow";
import { INTEGRATION_SNIPPETS, SCENARIOS } from "./scenarios.js";

const $ = (id) => document.getElementById(id);

const els = {
  wasmBadge: $("wasm-badge"),
  coldBadge: $("cold-badge"),
  scenarioTabs: $("scenario-tabs"),
  bannerTitle: $("banner-title"),
  stage: $("canvas-stage"),
  svg: $("viewport-svg"),
  zoomLabel: $("zoom-label"),
  hudLayout: $("hud-layout"),
  hudCounts: $("hud-counts"),
  hudCrossings: $("hud-crossings"),
  hudBends: $("hud-bends"),
  hudDrift: $("hud-drift"),
  inspector: $("node-inspector"),
  direction: $("ctrl-direction"),
  algorithm: $("ctrl-algorithm"),
  edgeStyle: $("ctrl-edge-style"),
  layering: $("ctrl-layering"),
  placement: $("ctrl-placement"),
  stability: $("ctrl-stability"),
  stabilityVal: $("val-stability"),
  padTop: $("ctrl-pad-top"),
  padTopVal: $("val-pad-top"),
  aspect: $("ctrl-aspect"),
  aspectVal: $("val-aspect"),
  modelOrder: $("ctrl-model-order"),
  streamBtn: $("btn-stream"),
  resetBtn: $("btn-reset"),
  exportBtn: $("btn-export"),
  codeBlock: $("code-block"),
  copyCodeBtn: $("btn-copy-code"),
  jsonEditor: $("json-editor"),
  jsonStatus: $("json-status"),
  applyJsonBtn: $("btn-apply-json"),
  resetJsonBtn: $("btn-reset-json"),
};

let engine = null;
let elkCompat = null;
let wasmBytesLen = 0;

let activeScenarioId = "research";
let editor = null;
let revision = 0;
let currentModel = null;
let rfSession = null;
let nativePrevLayout = undefined;
let selectedNodeId = null;
let streamCounter = 1;
let lastRenderScene = null;

// Viewport pan/zoom state
const view = { x: 0, y: 0, scale: 1 };
let pointer = null;
function readControls() {
  const stabilityWeight = Number(els.stability.value);
  const groupPaddingTop = Number(els.padTop.value);
  const aspectRatio = Number(els.aspect.value);
  els.stabilityVal.textContent = stabilityWeight.toFixed(2);
  els.padTopVal.textContent = `${groupPaddingTop} px`;
  els.aspectVal.textContent =
    aspectRatio === 0 ? "Off" : aspectRatio.toFixed(1);
  return {
    direction: els.direction.value,
    algorithm: els.algorithm.value,
    edgeStyle: els.edgeStyle.value,
    layeringStrategy: els.layering.value,
    placementStrategy: els.placement.value,
    stabilityWeight,
    groupPaddingTop,
    aspectRatio,
    preserveModelOrder: els.modelOrder.checked,
  };
}

function applyControls(defaults) {
  els.direction.value = defaults.direction;
  els.algorithm.value = defaults.algorithm;
  els.edgeStyle.value = defaults.edgeStyle;
  els.layering.value = defaults.layeringStrategy;
  els.placement.value = defaults.placementStrategy;
  els.stability.value = String(defaults.stabilityWeight);
  els.padTop.value = String(defaults.groupPaddingTop);
  els.aspect.value = String(defaults.aspectRatio);
  els.modelOrder.checked = Boolean(defaults.preserveModelOrder);
  readControls();
}

function pathForPoints(points, style) {
  if (style === "spline") return pointsToSplineSvgPath(points, 0.5);
  if (style === "sharp") return pointsToSvgPath(points, 0);
  return pointsToSvgPath(points, 10);
}

function countSceneBends(edges) {
  let total = 0;
  for (const e of edges) {
    if (e.points && e.points.length > 2) {
      total += e.points.length - 2;
    }
  }
  return total;
}

function syncJsonEditor() {
  if (!els.jsonEditor || !currentModel) return;
  let payload;
  if (currentModel.kind === "react-flow") {
    payload = { nodes: currentModel.nodes, edges: currentModel.edges };
  } else if (currentModel.kind === "elk-compat") {
    payload = currentModel.elkGraph;
  } else {
    payload = currentModel.graph;
  }
  els.jsonEditor.value = JSON.stringify(payload, null, 2);
  els.jsonStatus.classList.remove("error");
  els.jsonStatus.textContent = `Format: ${currentModel.kind}.`;
}

async function applyCustomJson() {
  const previous = {
    currentModel,
    rfSession,
    nativePrevLayout,
    selectedNodeId,
    editor,
  };
  try {
    const parsed = JSON.parse(els.jsonEditor.value);
    rfSession = null;
    nativePrevLayout = undefined;
    selectedNodeId = null;

    if (Array.isArray(parsed.children)) {
      currentModel = {
        kind: "elk-compat",
        customJson: true,
        meta: {},
        elkGraph: parsed,
      };
      els.jsonStatus.classList.remove("error");
      els.jsonStatus.textContent = `Applied ELK JSON (${parsed.children.length} top-level children).`;
    } else if (Array.isArray(parsed.nodes) && Array.isArray(parsed.edges)) {
      const isNative =
        parsed.nodes.length > 0 && typeof parsed.nodes[0].id === "number";
      if (isNative) {
        currentModel = {
          kind: "native",
          nodeMeta: parsed.nodes.map((n) => ({
            title: `Node ${n.id}`,
            subtitle: "",
            accent: "#38bdf8",
          })),
          groupMeta: {},
          graph: parsed,
        };
      } else {
        currentModel = {
          kind: "react-flow",
          nodes: parsed.nodes.map((n) => ({
            position: { x: 0, y: 0 },
            ...n,
          })),
          edges: parsed.edges,
        };
      }
      els.jsonStatus.classList.remove("error");
      els.jsonStatus.textContent = `Applied ${currentModel.kind} JSON (${parsed.nodes.length} nodes, ${parsed.edges.length} edges).`;
    } else {
      throw new Error(
        "Expected React Flow `{ nodes, edges }` or ELK `{ id, children, edges }` JSON.",
      );
    }
    currentModel.customJson = true;
    editor = null;
    await runCurrentLayout(true);
    updateGuide();
    els.bannerTitle.textContent = "Custom graph";
    $("folio").textContent = "GRAPH JSON";
    $("canvas-hint").textContent = "Drag to pan · Ctrl/⌘ + scroll to zoom";
    for (const b of els.scenarioTabs.querySelectorAll("button")) {
      b.classList.remove("active");
      b.setAttribute("aria-pressed", "false");
    }
    $("settings").close();
  } catch (err) {
    ({ currentModel, rfSession, nativePrevLayout, selectedNodeId, editor } =
      previous);
    els.jsonStatus.classList.add("error");
    els.jsonStatus.textContent = `JSON error: ${err.message}`;
  }
}

/** Normalize `@orthel/react-flow` output into the unified SVG scene model. */
function runReactFlowScenario(model, opts) {
  if (!rfSession) {
    rfSession = new FlowLayoutSession(engine);
  }
  const t0 = performance.now();
  const out = rfSession.layout(model.nodes, model.edges, {
    direction: opts.direction,
    algorithm: opts.algorithm,
    layeringStrategy: opts.layeringStrategy,
    placementStrategy: opts.placementStrategy,
    stabilityWeight: opts.stabilityWeight,
    padding: 36,
    groupPadding: 18,
    groupPaddingTop: opts.groupPaddingTop,
    aspectRatio: opts.aspectRatio,
    preserveModelOrder: opts.preserveModelOrder,
    nodeSpacing: 28,
    layerSpacing: 72,
  });
  const layoutMs = performance.now() - t0;

  const posById = new Map();
  const groups = [];
  const nodes = [];
  for (const n of out.nodes) {
    const isGroup = model.nodes.some((child) => child.parentId === n.id);
    if (isGroup) {
      posById.set(n.id, { x: n.position.x, y: n.position.y });
      groups.push({
        id: n.id,
        title: n.data?.title ?? n.id,
        accent: n.data?.accent ?? "#38bdf8",
        x: n.position.x,
        y: n.position.y,
        width: n.width ?? 0,
        height: n.height ?? 0,
        depth: 0,
      });
    }
  }
  for (const n of out.nodes) {
    const isGroup = model.nodes.some((child) => child.parentId === n.id);
    if (isGroup) continue;
    const parentPos = n.parentId
      ? (posById.get(n.parentId) ?? { x: 0, y: 0 })
      : { x: 0, y: 0 };
    nodes.push({
      id: n.id,
      title: n.data?.title ?? n.id,
      subtitle: n.data?.subtitle ?? "",
      accent: n.data?.accent ?? "#38bdf8",
      x: n.position.x + parentPos.x,
      y: n.position.y + parentPos.y,
      width: n.width ?? 140,
      height: n.height ?? 50,
      groupId: n.parentId ?? null,
    });
  }

  const rawById = new Map(model.edges.map((e) => [e.id, e]));
  const edges = out.edges.map((e) => {
    const raw = rawById.get(e.id);
    return {
      id: e.id,
      points: e.data?.orthelPoints ?? [],
      wasReversed: Boolean(e.data?.orthelWasReversed),
      label: raw?.label,
      labelPos: e.data?.orthelLabelPos,
      labelWidth: raw?.labelWidth ?? 0,
      labelHeight: raw?.labelHeight ?? 0,
      isHyper: false,
    };
  });

  const junctions = extractJunctionPoints(edges);
  return {
    width: out.result.width,
    height: out.result.height,
    nodes,
    groups,
    ports: out.result.ports,
    edges,
    junctions,
    metrics: out.result.metrics,
    layoutMs,
  };
}

/** Normalize `@orthel/elk-compat` output into the unified SVG scene model. */
async function runElkScenario(model) {
  const t0 = performance.now();
  const res = await elkCompat.layout(model.elkGraph);
  const layoutMs = performance.now() - t0;

  const groups = [];
  const nodes = [];
  const ports = [];
  const edges = [];
  const junctions = [];
  const meta = model.meta ?? {};

  const collectEdges = (rawEdges, ox, oy) => {
    for (const e of rawEdges ?? []) {
      const isHyper = e.sources.length > 1 || e.targets.length > 1;
      const firstLbl = e.labels?.[0];
      for (let s = 0; s < (e.sections?.length ?? 0); s++) {
        const sec = e.sections[s];
        const pts = [
          sec.startPoint,
          ...(sec.bendPoints ?? []),
          sec.endPoint,
        ].map((p) => ({ x: p.x + ox, y: p.y + oy }));
        edges.push({
          id: `${e.id}_${s}`,
          points: pts,
          wasReversed: false,
          label: s === 0 ? firstLbl?.text : undefined,
          labelPos:
            s === 0 &&
            firstLbl &&
            Number.isFinite(firstLbl.x) &&
            Number.isFinite(firstLbl.y)
              ? { x: firstLbl.x + ox, y: firstLbl.y + oy }
              : undefined,
          labelWidth: firstLbl?.width ?? 0,
          labelHeight: firstLbl?.height ?? 0,
          isHyper,
        });
      }
      for (const jp of e.junctionPoints ?? []) {
        junctions.push({ x: jp.x + ox, y: jp.y + oy });
      }
    }
  };

  const walk = (children, ox, oy, depth) => {
    for (const c of children ?? []) {
      const wx = (c.x ?? 0) + ox;
      const wy = (c.y ?? 0) + oy;
      const m = meta[c.id] ?? {};
      if (c.children && c.children.length > 0) {
        groups.push({
          id: c.id,
          title: m.title ?? c.id,
          accent: m.accent ?? (depth === 0 ? "#38bdf8" : "#a78bfa"),
          x: wx,
          y: wy,
          width: c.width ?? 0,
          height: c.height ?? 0,
          depth,
        });
        walk(c.children, wx, wy, depth + 1);
        collectEdges(c.edges, wx, wy);
      } else {
        nodes.push({
          id: c.id,
          title: c.labels?.[0]?.text ?? m.title ?? c.id,
          subtitle: m.subtitle ?? "",
          accent: m.accent ?? "#38bdf8",
          x: wx,
          y: wy,
          width: c.width ?? 120,
          height: c.height ?? 48,
          groupId: depth > 0 ? "nested" : null,
        });
        for (const p of c.ports ?? []) {
          ports.push({
            id: p.id,
            x: wx + (p.x ?? 0),
            y: wy + (p.y ?? 0),
          });
        }
      }
    }
  };

  walk(res.children, 0, 0, 0);
  collectEdges(res.edges, 0, 0);

  return {
    width: res.width ?? 800,
    height: res.height ?? 500,
    nodes,
    groups,
    ports,
    edges,
    junctions,
    metrics: { layerCount: "—", crossings: "—", meanDisplacement: 0 },
    layoutMs,
  };
}

/** Normalize native `OrthelEngine` output into the unified SVG scene model. */
function runNativeScenario(model, opts) {
  const t0 = performance.now();
  const res = engine.layout(
    { ...model.graph, previousLayout: nativePrevLayout },
    {
      direction: opts.direction,
      algorithm: opts.algorithm,
      layeringStrategy: opts.layeringStrategy,
      placementStrategy: opts.placementStrategy,
      stabilityWeight: opts.stabilityWeight,
      padding: 36,
      groupPadding: 18,
      groupPaddingTop: opts.groupPaddingTop,
      aspectRatio: opts.aspectRatio,
      preserveModelOrder: opts.preserveModelOrder,
      nodeSpacing: activeScenarioId === "stress" ? 16 : 28,
      layerSpacing: activeScenarioId === "stress" ? 48 : 68,
    },
  );
  const layoutMs = performance.now() - t0;
  nativePrevLayout = toPreviousLayout(res);

  const nodes = res.nodes.map((n, i) => {
    const m = model.nodeMeta[i] ?? {
      title: `Node ${n.id}`,
      subtitle: "",
      accent: "#38bdf8",
    };
    return {
      id: String(n.id),
      title: m.title,
      subtitle: m.subtitle,
      accent: m.accent,
      x: n.x,
      y: n.y,
      width: n.width,
      height: n.height,
      layer: n.layer,
      order: n.order,
    };
  });

  const groups = res.groups.map((g) => {
    const gm = model.groupMeta?.[g.groupId] ?? {
      title: `Group ${g.groupId}`,
      accent: "#38bdf8",
    };
    return {
      id: `grp_${g.groupId}`,
      title: gm.title,
      accent: gm.accent,
      x: g.x,
      y: g.y,
      width: g.width,
      height: g.height,
      depth: 0,
    };
  });

  const edges = res.edges.map((e) => ({
    id: `e_${e.id}`,
    points: e.points,
    wasReversed: e.wasReversed,
    label: undefined,
    labelPos: e.labelPos,
    labelWidth: 0,
    labelHeight: 0,
    isHyper: false,
  }));

  const junctions = extractJunctionPoints(res.edges);
  return {
    width: res.width,
    height: res.height,
    nodes,
    groups,
    ports: res.ports,
    edges,
    junctions,
    metrics: res.metrics,
    layoutMs,
  };
}

function renderScene(scene, opts) {
  lastRenderScene = scene;
  els.svg.innerHTML = draw(scene, selectedNodeId, !!editor, (points) =>
    pathForPoints(points, opts.edgeStyle),
  );
  applyViewportTransform();
  els.hudLayout.textContent = scene.layoutMs.toFixed(2) + " ms";
  els.hudCounts.textContent = `${scene.nodes.length} node${scene.nodes.length === 1 ? "" : "s"} · ${scene.edges.length} edge${scene.edges.length === 1 ? "" : "s"}`;
  els.hudCrossings.textContent = scene.metrics.crossings ?? "—";
  els.hudBends.textContent = countSceneBends(scene.edges);
  els.hudDrift.textContent =
    scene.metrics.meanDisplacement == null
      ? "—"
      : scene.metrics.meanDisplacement.toFixed(1) + " px";
  const n = scene.nodes.find((n) => n.id === selectedNodeId);
  els.inspector.hidden = !n;
  if (n)
    els.inspector.innerHTML =
      "<strong>" +
      esc(n.title) +
      "</strong>" +
      Math.round(n.x) +
      ", " +
      Math.round(n.y) +
      " · " +
      Math.round(n.width) +
      " × " +
      Math.round(n.height) +
      (n.groupId ? " · " + esc(n.groupId) : "");
}

function fitViewport(scene) {
  const rect = els.stage.getBoundingClientRect(),
    b = boundsOf(scene);
  const pad = rect.width < 580 ? 14 : Math.min(52, rect.width * 0.045);
  view.scale = Math.max(
    0.015,
    Math.min(1.55, (rect.width - 2 * pad) / b.w, (rect.height - 2 * pad) / b.h),
  );
  view.x = (rect.width - b.w * view.scale) / 2 - b.x * view.scale;
  view.y = (rect.height - b.h * view.scale) / 2 - b.y * view.scale;
  applyViewportTransform();
}
function zoom(
  scale,
  x = els.stage.clientWidth / 2,
  y = els.stage.clientHeight / 2,
) {
  const next = Math.min(5, Math.max(0.015, scale));
  view.x = x - ((x - view.x) * next) / view.scale;
  view.y = y - ((y - view.y) * next) / view.scale;
  view.scale = next;
  applyViewportTransform();
}

function applyViewportTransform() {
  const root = els.svg.querySelector("#world-root");
  if (root) {
    root.setAttribute(
      "transform",
      `translate(${view.x.toFixed(1)}, ${view.y.toFixed(1)}) scale(${view.scale.toFixed(3)})`,
    );
  }
  els.zoomLabel.textContent = `${Math.round(view.scale * 100)}%`;
}

async function runCurrentLayout(shouldFit = false) {
  if (!engine) return;
  const version = ++revision;
  const scenario = SCENARIOS[activeScenarioId];
  const opts = readControls();

  // Rebuild built-in elk-compat scenario options dynamically so every slider updates the ELK JSON live
  if (currentModel.kind === "elk-compat" && !currentModel.customJson) {
    const fresh = scenario.build(opts);
    // Preserve any streamed nodes/edges appended by the user
    if (currentModel.streamedNodes?.length) {
      fresh.elkGraph.children.push(...currentModel.streamedNodes);
      fresh.elkGraph.edges.push(...currentModel.streamedEdges);
      Object.assign(fresh.meta, currentModel.streamedMeta);
    }
    fresh.streamedNodes = currentModel.streamedNodes ?? [];
    fresh.streamedEdges = currentModel.streamedEdges ?? [];
    fresh.streamedMeta = currentModel.streamedMeta ?? {};
    currentModel = fresh;
  }

  let scene;
  if (activeScenarioId === "research" && !currentModel.customJson) {
    editor = createResearchEditor(engine, currentModel, opts);
    scene = editor.scene();
  } else if (currentModel.kind === "react-flow") {
    scene = runReactFlowScenario(currentModel, opts);
  } else if (currentModel.kind === "elk-compat") {
    scene = await runElkScenario(currentModel);
  } else {
    scene = runNativeScenario(currentModel, opts);
  }

  if (version !== revision) return;
  $("edit-readout").textContent = "";
  renderScene(scene, opts);
  if (shouldFit) fitViewport(scene);
}

function updateGuide() {
  const custom = !!currentModel?.customJson,
    [note, related, action] = patchGuide[activeScenarioId];
  $("patch-guide").textContent = custom
    ? "Explore your graph, inspect a node or change its layout direction."
    : note;
  $("try-patch").textContent = custom || !action ? "Rotate layout" : action;
  $("related-case").href =
    "https://sigma-2026.github.io/orthel-bench/" +
    (custom ? "" : "#case=" + related);
  $("related-case").textContent = custom
    ? "Open the atlas ↗"
    : "Related case ↗";
  $("edit-readout").textContent = "";
}
async function selectScenario(id) {
  if (!engine) return;
  editor = null;
  activeScenarioId = id;
  selectedNodeId = null;
  streamCounter = 1;
  rfSession = null;
  nativePrevLayout = undefined;

  const scenario = SCENARIOS[id];
  applyControls(
    id === "research" && matchMedia("(max-width:640px)").matches
      ? { ...scenario.defaults, direction: "down" }
      : scenario.defaults,
  );
  currentModel = scenario.build(readControls());
  updateGuide();

  // Highlight active tab
  for (const btn of els.scenarioTabs.querySelectorAll(".tab-btn")) {
    btn.classList.toggle("active", btn.dataset.scenario === id);
    btn.setAttribute("aria-pressed", String(btn.dataset.scenario === id));
  }
  const ids = Object.keys(SCENARIOS),
    index = String(ids.indexOf(id) + 1).padStart(2, "0");
  $("folio").textContent =
    "PATCH " + index + " / " + String(ids.length).padStart(2, "0");
  $("canvas-hint").textContent =
    id === "research"
      ? "Drag a step · Ctrl/⌘ + scroll to zoom"
      : "Drag to pan · Ctrl/⌘ + scroll to zoom";
  els.bannerTitle.textContent = scenario.title;

  // Sync code snippet tab to match scenario's package
  const snippetKey =
    currentModel.kind === "react-flow"
      ? "react-flow"
      : currentModel.kind === "elk-compat"
        ? "elk-compat"
        : "native";
  selectCodeTab(snippetKey);
  syncJsonEditor();

  await runCurrentLayout(true);
}

async function addStreamNode() {
  if (!currentModel) return;
  const n = streamCounter++;
  if (editor) {
    const before = lastRenderScene;
    editor.append(n);
    const scene = editor.scene();
    renderScene(scene, readControls());
    $("edit-readout").textContent = editSummary(before, scene, "append");
    const b = boundsOf(scene),
      w = els.stage.clientWidth,
      h = els.stage.clientHeight;
    if (
      view.x + b.x * view.scale < 6 ||
      view.y + b.y * view.scale < 6 ||
      view.x + (b.x + b.w) * view.scale > w - 6 ||
      view.y + (b.y + b.h) * view.scale > h - 6
    )
      fitViewport(scene);
    syncJsonEditor();
    return;
  }
  if (currentModel.kind === "react-flow") {
    const leafNodes = currentModel.nodes.filter(
      (item) => !currentModel.nodes.some((c) => c.parentId === item.id),
    );
    const parent = leafNodes[Math.floor(Math.random() * leafNodes.length)];
    const newId = `stream_${n}`;
    currentModel.nodes.push({
      id: newId,
      position: { x: 0, y: 0 },
      width: 146,
      height: 52,
      ...(parent?.parentId ? { parentId: parent.parentId } : {}),
      data: {
        title: `Dynamic Tool #${n}`,
        subtitle: "live stream",
        accent: "#fb7185",
      },
    });
    if (parent) {
      currentModel.edges.push({
        id: `e_stream_${n}`,
        source: parent.id,
        target: newId,
      });
    }
  } else if (currentModel.kind === "elk-compat") {
    const newId = `svc_${n}`;
    const newNode = {
      id: newId,
      width: 148,
      height: 54,
      labels: [{ text: `Live Node #${n}`, width: 112, height: 18 }],
    };
    const firstLeaf = currentModel.elkGraph.children.find(
      (c) => !c.children?.length,
    );
    currentModel.streamedNodes = currentModel.streamedNodes ?? [];
    currentModel.streamedEdges = currentModel.streamedEdges ?? [];
    currentModel.streamedMeta = currentModel.streamedMeta ?? {};
    (currentModel.customJson
      ? currentModel.elkGraph.children
      : currentModel.streamedNodes
    ).push(newNode);
    currentModel.streamedMeta[newId] = {
      subtitle: "streamed",
      accent: "#fb7185",
    };
    if (firstLeaf) {
      const edges = currentModel.customJson
        ? (currentModel.elkGraph.edges ??= [])
        : currentModel.streamedEdges;
      edges.push({
        id: `e_stream_${n}`,
        sources: [firstLeaf.id],
        targets: [newId],
      });
    }
  } else {
    const idx = currentModel.graph.nodes.length;
    const parentIdx = Math.floor(Math.random() * idx);
    currentModel.graph.nodes.push({ id: 500 + n, width: 136, height: 48 });
    currentModel.nodeMeta.push({
      title: `Live Node #${n}`,
      subtitle: "streamed",
      accent: "#fb7185",
    });
    if (idx)
      currentModel.graph.edges.push({
        id: currentModel.graph.edges.length,
        sourceNode: parentIdx,
        targetNode: idx,
      });
  }
  await runCurrentLayout(true);
  syncJsonEditor();
}

function exportSvg() {
  if (!lastRenderScene) return;
  const clone = els.svg.cloneNode(true);
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const b = boundsOf(lastRenderScene);
  const w = Math.ceil(b.w + 40),
    h = Math.ceil(b.h + 40);
  clone.setAttribute("width", String(w));
  clone.setAttribute("height", String(h));
  clone.setAttribute("viewBox", `${b.x - 20} ${b.y - 20} ${w} ${h}`);
  clone
    .querySelectorAll("[tabindex]")
    .forEach((n) => n.removeAttribute("tabindex"));
  const root = clone.querySelector("#world-root");
  if (root) root.removeAttribute("transform");
  const background = document.createElementNS(
    "http://www.w3.org/2000/svg",
    "rect",
  );
  for (const [key, value] of Object.entries({
    x: b.x - 20,
    y: b.y - 20,
    width: w,
    height: h,
    fill: "#24212d",
  }))
    background.setAttribute(key, String(value));
  clone.prepend(background);
  const blob = new Blob(
    [`<?xml version="1.0" encoding="UTF-8"?>\n${clone.outerHTML}`],
    {
      type: "image/svg+xml;charset=utf-8",
    },
  );
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = `orthel-${activeScenarioId}.svg`;
  a.click();
  URL.revokeObjectURL(url);
}

function selectCodeTab(key) {
  els.codeBlock.textContent = INTEGRATION_SNIPPETS[key] ?? "";
  for (const btn of document.querySelectorAll(".code-tab")) {
    btn.classList.toggle("active", btn.dataset.code === key);
  }
}

function bindEvents() {
  bindFieldNotes();
  $("try-patch").addEventListener("click", () => {
    if (!lastRenderScene) return;
    if (editor) {
      selectedNodeId = selectedNodeId === "plan" ? null : "plan";
      renderScene(lastRenderScene, readControls());
      $("edit-readout").textContent = selectedNodeId
        ? lastRenderScene.edges.filter(
            (e) => e.source === "plan" || e.target === "plan",
          ).length + " routes meet at Plan."
        : "";
    } else {
      const dirs = ["right", "down", "left", "up"];
      els.direction.value = dirs[(dirs.indexOf(els.direction.value) + 1) % 4];
      els.direction.dispatchEvent(new Event("change"));
    }
  });
  // Build scenario tabs
  els.scenarioTabs.innerHTML = Object.values(SCENARIOS)
    .map(
      (s, i) =>
        `<button class="tab-btn" data-scenario="${s.id}"><small aria-hidden="true">${String(i + 1).padStart(2, "0")}</small><span>${esc(s.title)}</span>${thumbnail(s.id)}</button>`,
    )
    .join("");
  for (const btn of els.scenarioTabs.querySelectorAll(".tab-btn")) {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.scenario;
      const url = new URL(location.href);
      url.searchParams.set("patch", id);
      url.hash = "";
      history.replaceState(null, "", url);
      await selectScenario(id);
      if (matchMedia("(max-width:860px)").matches)
        document.querySelector(".console").scrollIntoView({ block: "start" });
    });
  }

  // Sidebar top tabs (Controls vs Code vs JSON)
  for (const btn of document.querySelectorAll(".sidebar-tab")) {
    btn.addEventListener("click", () => {
      const target = btn.dataset.pane;
      for (const b of document.querySelectorAll(".sidebar-tab")) {
        b.classList.toggle("active", b === btn);
      }
      for (const p of document.querySelectorAll(".sidebar-pane")) {
        p.classList.toggle("active", p.id === target);
      }
      if (target === "pane-json") syncJsonEditor();
    });
  }

  const dialog = $("settings");
  $("open-settings").addEventListener("click", () => dialog.showModal());
  $("close-settings").addEventListener("click", () => dialog.close());
  dialog.addEventListener("click", (e) => {
    const b = dialog.getBoundingClientRect();
    if (
      e.target === dialog &&
      (e.clientX < b.left ||
        e.clientX > b.right ||
        e.clientY < b.top ||
        e.clientY > b.bottom)
    )
      dialog.close();
  });
  // Code tabs + copy
  for (const btn of document.querySelectorAll(".code-tab")) {
    btn.addEventListener("click", () => selectCodeTab(btn.dataset.code));
  }
  els.copyCodeBtn.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.codeBlock.textContent);
      els.copyCodeBtn.textContent = "Copied!";
      setTimeout(() => (els.copyCodeBtn.textContent = "Copy"), 1200);
    } catch {
      els.copyCodeBtn.textContent = "Select & Copy";
    }
  });

  // Live JSON editor actions
  els.applyJsonBtn?.addEventListener("click", applyCustomJson);
  els.resetJsonBtn?.addEventListener("click", syncJsonEditor);

  els.edgeStyle.addEventListener("change", () => {
    if (lastRenderScene) renderScene(lastRenderScene, readControls());
  });
  // Live controls
  for (const ctrl of [
    els.direction,
    els.algorithm,
    els.layering,
    els.placement,
    els.modelOrder,
  ]) {
    ctrl.addEventListener("change", () => runCurrentLayout(true));
  }
  for (const slider of [els.stability, els.padTop, els.aspect]) {
    slider.addEventListener("input", () => runCurrentLayout(false));
  }

  els.streamBtn.addEventListener("click", addStreamNode);
  els.resetBtn.addEventListener("click", () =>
    selectScenario(activeScenarioId),
  );
  els.exportBtn.addEventListener("click", exportSvg);

  // Capture on the outer SVG: its child nodes are replaced while editing.
  els.svg.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || pointer || !lastRenderScene) return;
    const id = e.target.closest("[data-node-id]")?.dataset.nodeId;
    const n = lastRenderScene.nodes.find((n) => n.id === id);
    pointer = {
      before: editor && n ? lastRenderScene : null,
      pid: e.pointerId,
      id,
      n,
      x: e.clientX,
      y: e.clientY,
      vx: view.x,
      vy: view.y,
      moved: false,
    };
    els.svg.setPointerCapture(e.pointerId);
  });
  els.svg.addEventListener("pointermove", (e) => {
    if (pointer?.pid !== e.pointerId) return;
    const dx = e.clientX - pointer.x,
      dy = e.clientY - pointer.y;
    if (!pointer.moved && Math.hypot(dx, dy) < 3) return;
    pointer.moved = true;
    els.stage.classList.add("panning");
    if (editor && pointer.n) {
      editor.move(
        pointer.id,
        pointer.n.x + dx / view.scale,
        pointer.n.y + dy / view.scale,
      );
      renderScene(editor.scene(), readControls());
    } else {
      view.x = pointer.vx + dx;
      view.y = pointer.vy + dy;
      applyViewportTransform();
    }
  });
  function endPointer(e) {
    if (pointer?.pid !== e.pointerId) return;
    if (pointer.moved && pointer.before && editor)
      $("edit-readout").textContent = editSummary(
        pointer.before,
        lastRenderScene,
        "drag",
      );
    if (!pointer.moved && e.type === "pointerup") {
      $("edit-readout").textContent = "";
      selectedNodeId = pointer.id === selectedNodeId ? null : pointer.id;
      renderScene(lastRenderScene, readControls());
    }
    pointer = null;
    els.stage.classList.remove("panning");
  }
  els.svg.addEventListener("pointerup", endPointer);
  els.svg.addEventListener("lostpointercapture", endPointer);
  els.svg.addEventListener("pointercancel", endPointer);
  els.svg.addEventListener("keydown", (e) => {
    const n = e.target.closest("[data-node-id]");
    if (n && (e.key === "Enter" || e.key === " ")) {
      $("edit-readout").textContent = "";
      e.preventDefault();
      selectedNodeId =
        selectedNodeId === n.dataset.nodeId ? null : n.dataset.nodeId;
      const id = n.dataset.nodeId;
      renderScene(lastRenderScene, readControls());
      els.svg.querySelector('[data-node-id="' + CSS.escape(id) + '"]')?.focus();
    }
  });
  els.svg.addEventListener(
    "wheel",
    (e) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const r = els.stage.getBoundingClientRect();
      zoom(
        view.scale * (e.deltaY < 0 ? 1.12 : 1 / 1.12),
        e.clientX - r.left,
        e.clientY - r.top,
      );
    },
    { passive: false },
  );
  $("btn-zoom-in").onclick = () => zoom(view.scale * 1.2);
  $("btn-zoom-out").onclick = () => zoom(view.scale / 1.2);
  $("btn-zoom-reset").onclick = () => zoom(1);
  $("btn-zoom-fit").onclick = () =>
    lastRenderScene && fitViewport(lastRenderScene);
  new ResizeObserver(() => {
    if (lastRenderScene) fitViewport(lastRenderScene);
  }).observe(els.stage);
}

async function boot() {
  bindEvents();
  const t0 = performance.now();
  const resp = await fetch("../packages/orthel/wasm/orthel.wasm");
  if (!resp.ok) {
    throw new Error(
      `Failed to fetch orthel.wasm (HTTP ${resp.status}). Serve from repo root.`,
    );
  }
  const wasmBytes = await resp.arrayBuffer();
  wasmBytesLen = wasmBytes.byteLength;
  engine = await initOrthel(wasmBytes);
  elkCompat = new ElkCompat(engine);
  const coldMs = performance.now() - t0;

  els.wasmBadge.textContent = (wasmBytesLen / 1024).toFixed(1) + " KiB";
  els.coldBadge.textContent = coldMs.toFixed(1) + " ms";
  const requested = new URLSearchParams(location.search).get("patch");
  await selectScenario(
    Object.hasOwn(SCENARIOS, requested) ? requested : "research",
  );
  els.streamBtn.disabled = false;
}

boot().catch((err) => {
  $("engine-error").hidden = false;
  $("engine-error").textContent =
    "Could not load the playground: " + err.message;
});
