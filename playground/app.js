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
  bannerDesc: $("banner-desc"),
  bannerChips: $("banner-chips"),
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

let activeScenarioId = "agent";
let currentModel = null;
let rfSession = null;
let nativePrevLayout = undefined;
let selectedNodeId = null;
let streamCounter = 1;
let lastRenderScene = null;

// Viewport pan/zoom state
const view = { x: 0, y: 0, scale: 1 };
let isPanning = false;
let panStart = { x: 0, y: 0, vx: 0, vy: 0 };

function readControls() {
  const stabilityWeight = Number(els.stability.value);
  const groupPaddingTop = Number(els.padTop.value);
  const aspectRatio = Number(els.aspect.value);
  els.stabilityVal.textContent = stabilityWeight.toFixed(2);
  els.padTopVal.textContent = `${groupPaddingTop} px`;
  els.aspectVal.textContent = aspectRatio === 0 ? "Off" : aspectRatio.toFixed(1);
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

function esc(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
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
  els.jsonStatus.textContent = `Showing ${currentModel.kind} JSON. Edit or paste React Flow { nodes, edges } or ELK { children, edges }.`;
}

function applyCustomJson() {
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
    runCurrentLayout(true);
  } catch (err) {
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
    const parentPos = n.parentId ? posById.get(n.parentId) ?? { x: 0, y: 0 } : { x: 0, y: 0 };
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
            s === 0 && firstLbl && Number.isFinite(firstLbl.x) && Number.isFinite(firstLbl.y)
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
    const m = model.nodeMeta[i] ?? { title: `Node ${n.id}`, subtitle: "", accent: "#38bdf8" };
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
  const compactMode = scene.nodes.length > 40;
  const parts = [];

  parts.push(`<defs>
    <marker id="arr" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1.2 L 9 5 L 0 8.8 z" fill="#64748b"/>
    </marker>
    <marker id="arr-rev" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1.2 L 9 5 L 0 8.8 z" fill="#fbbf24"/>
    </marker>
    <marker id="arr-hyper" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1.2 L 9 5 L 0 8.8 z" fill="#38bdf8"/>
    </marker>
  </defs>`);

  parts.push(`<g id="world-root" transform="translate(${view.x.toFixed(1)}, ${view.y.toFixed(1)}) scale(${view.scale.toFixed(3)})">`);

  // 1. Compound group containers (outermost first) with real Header Bars
  const sortedGroups = [...scene.groups].sort((a, b) => a.depth - b.depth);
  for (const g of sortedGroups) {
    const hdrH = Math.min(28, Math.max(22, opts.groupPaddingTop - 8));
    parts.push(`<g class="group-box">
      <rect x="${g.x}" y="${g.y}" width="${g.width}" height="${g.height}" rx="12"
        fill="${g.accent}" fill-opacity="${g.depth === 0 ? "0.06" : "0.09"}"
        stroke="${g.accent}" stroke-opacity="0.45" stroke-width="1.4" stroke-dasharray="6 4"/>
      <path d="M ${g.x + 12} ${g.y} H ${g.x + g.width - 12} Q ${g.x + g.width} ${g.y} ${g.x + g.width} ${g.y + 12} V ${g.y + hdrH} H ${g.x} V ${g.y + 12} Q ${g.x} ${g.y} ${g.x + 12} ${g.y} Z"
        fill="${g.accent}" fill-opacity="0.14"/>
      <circle cx="${g.x + 14}" cy="${g.y + hdrH / 2}" r="3.5" fill="${g.accent}"/>
      <text x="${g.x + 25}" y="${g.y + hdrH / 2 + 4}" fill="#e2e8f0" font-size="11.5" font-weight="600" font-family="Inter, system-ui, sans-serif">${esc(g.title)}</text>
    </g>`);
  }

  // 2. Orthogonal / Spline edges
  for (const e of scene.edges) {
    if (!e.points || e.points.length < 2) continue;
    const d = pathForPoints(e.points, opts.edgeStyle);
    const stroke = e.isHyper ? "#38bdf8" : e.wasReversed ? "#fbbf24" : "#64748b";
    const marker = e.isHyper ? "url(#arr-hyper)" : e.wasReversed ? "url(#arr-rev)" : "url(#arr)";
    const dash = e.wasReversed ? ' stroke-dasharray="5 4"' : "";
    parts.push(`<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${compactMode ? 1.25 : 1.9}" stroke-linecap="round" stroke-linejoin="round"${dash} marker-end="${marker}"/>`);
  }

  // 3. Shared orthogonal junctionPoints (hyperedges & co-sourced trunks)
  for (const jp of scene.junctions) {
    parts.push(`<circle cx="${jp.x}" cy="${jp.y}" r="5.5" fill="#38bdf8" fill-opacity="0.22"/>`);
    parts.push(`<circle cx="${jp.x}" cy="${jp.y}" r="3.2" fill="#38bdf8" stroke="#070b14" stroke-width="1.2"/>`);
  }

  // 4. Nodes (rich business cards)
  for (const n of scene.nodes) {
    const isSel = selectedNodeId === n.id;
    const cls = isSel ? "node-group selected" : "node-group";
    if (compactMode) {
      parts.push(`<g class="${cls}" data-node-id="${esc(n.id)}">
        <rect class="node-body" x="${n.x}" y="${n.y}" width="${n.width}" height="${n.height}" rx="6"
          fill="#111a2e" stroke="${n.accent}" stroke-opacity="0.7" stroke-width="1.2"/>
        <text x="${n.x + n.width / 2}" y="${n.y + n.height / 2 + 3.5}" text-anchor="middle" fill="#e2e8f0" font-size="10.5" font-weight="600">${esc(n.title)}</text>
      </g>`);
    } else {
      const hasSub = Boolean(n.subtitle);
      const titleY = hasSub ? n.y + n.height / 2 - 3 : n.y + n.height / 2 + 4;
      parts.push(`<g class="${cls}" data-node-id="${esc(n.id)}">
        <rect class="node-body" x="${n.x}" y="${n.y}" width="${n.width}" height="${n.height}" rx="9"
          fill="#0f172a" stroke="#334155" stroke-width="1.4"/>
        <rect x="${n.x}" y="${n.y}" width="4" height="${n.height}" rx="2" fill="${n.accent}"/>
        <text x="${n.x + 14}" y="${titleY}" fill="#f8fafc" font-size="12.5" font-weight="600" font-family="Inter, system-ui, sans-serif">${esc(n.title)}</text>
        ${
          hasSub
            ? `<text x="${n.x + 14}" y="${n.y + n.height / 2 + 13}" fill="#94a3b8" font-size="10.5" font-family="JetBrains Mono, ui-monospace, monospace">${esc(n.subtitle)}</text>`
            : ""
        }
      </g>`);
    }
  }

  // 5. Explicit port pins
  for (const p of scene.ports) {
    parts.push(`<circle cx="${p.x}" cy="${p.y}" r="4" fill="#38bdf8" stroke="#070b14" stroke-width="1.5"/>`);
  }

  // 6. Edge label pills (placed strictly without node/label collisions)
  for (const e of scene.edges) {
    if (!e.label || !e.labelPos) continue;
    const lw = Math.max(e.labelWidth || 0, e.label.length * 7 + 12);
    const lh = Math.max(e.labelHeight || 0, 18);
    const lx = e.labelPos.x;
    const ly = e.labelPos.y;
    const stroke = e.wasReversed ? "#fbbf24" : e.isHyper ? "#38bdf8" : "#475569";
    parts.push(`<g>
      <rect x="${lx}" y="${ly}" width="${lw}" height="${lh}" rx="5" fill="#0b1120" stroke="${stroke}" stroke-width="1"/>
      <text x="${lx + lw / 2}" y="${ly + lh / 2 + 3.5}" text-anchor="middle" fill="#e2e8f0" font-size="10.5" font-family="JetBrains Mono, ui-monospace, monospace">${esc(e.label)}</text>
    </g>`);
  }

  parts.push(`</g>`);
  els.svg.innerHTML = parts.join("");

  // Bind click-to-inspect on nodes
  for (const g of els.svg.querySelectorAll(".node-group")) {
    g.addEventListener("click", (ev) => {
      ev.stopPropagation();
      selectedNodeId = g.getAttribute("data-node-id");
      updateInspector(scene);
      renderScene(scene, opts);
    });
  }

  // Update telemetry HUD
  els.hudLayout.textContent = `${scene.layoutMs.toFixed(2)} ms`;
  els.hudCounts.textContent = `${scene.nodes.length}N / ${scene.edges.length}E`;
  els.hudCrossings.textContent =
    typeof scene.metrics.crossings === "number" ? String(scene.metrics.crossings) : "—";
  if (els.hudBends) {
    els.hudBends.textContent = String(countSceneBends(scene.edges));
  }
  els.hudDrift.textContent = `${(scene.metrics.meanDisplacement ?? 0).toFixed(1)} px`;
  updateInspector(scene);
}

function updateInspector(scene) {
  if (!selectedNodeId) {
    els.inspector.innerHTML = `Click any node on the canvas to inspect its placed coordinates, dimensions, and group.`;
    return;
  }
  const n = scene.nodes.find((item) => item.id === selectedNodeId);
  if (!n) {
    els.inspector.innerHTML = `Click any node on the canvas to inspect its placed coordinates, dimensions, and group.`;
    return;
  }
  els.inspector.innerHTML =
    `<strong>${esc(n.title)}</strong> (${esc(n.id)})<br>` +
    `pos: (${n.x.toFixed(1)}, ${n.y.toFixed(1)})<br>` +
    `size: ${n.width.toFixed(0)} × ${n.height.toFixed(0)} px` +
    (n.layer !== undefined ? `<br>layer: ${n.layer}, order: ${n.order}` : "") +
    (n.groupId ? `<br>group: ${esc(n.groupId)}` : "");
}

function fitViewport(scene) {
  const rect = els.stage.getBoundingClientRect();
  const padX = 64;
  const padTop = 104;
  const padBottom = 86;
  const availW = Math.max(200, rect.width - padX * 2);
  const availH = Math.max(160, rect.height - padTop - padBottom);
  const scale = Math.min(1.15, Math.max(0.2, Math.min(availW / Math.max(1, scene.width), availH / Math.max(1, scene.height))));
  view.scale = scale;
  view.x = (rect.width - scene.width * scale) / 2;
  view.y = padTop + (availH - scene.height * scale) / 2;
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
  if (currentModel.kind === "react-flow") {
    scene = runReactFlowScenario(currentModel, opts);
  } else if (currentModel.kind === "elk-compat") {
    scene = await runElkScenario(currentModel);
  } else {
    scene = runNativeScenario(currentModel, opts);
  }

  renderScene(scene, opts);
  if (shouldFit) fitViewport(scene);
}

async function selectScenario(id) {
  activeScenarioId = id;
  selectedNodeId = null;
  streamCounter = 1;
  rfSession = null;
  nativePrevLayout = undefined;

  const scenario = SCENARIOS[id];
  applyControls(scenario.defaults);
  currentModel = scenario.build(readControls());

  // Highlight active tab
  for (const btn of els.scenarioTabs.querySelectorAll(".tab-btn")) {
    btn.classList.toggle("active", btn.dataset.scenario === id);
  }

  // Update banner
  els.bannerTitle.textContent = scenario.title;
  els.bannerDesc.textContent = scenario.description;
  els.bannerChips.innerHTML = scenario.features
    .map((f) => `<span class="chip">${esc(f)}</span>`)
    .join("");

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

function addStreamNode() {
  if (!currentModel) return;
  const n = streamCounter++;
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
      data: { title: `Dynamic Tool #${n}`, subtitle: "live stream", accent: "#fb7185" },
    });
    if (parent) {
      currentModel.edges.push({ id: `e_stream_${n}`, source: parent.id, target: newId });
    }
  } else if (currentModel.kind === "elk-compat") {
    const newId = `svc_${n}`;
    const newNode = {
      id: newId,
      width: 148,
      height: 54,
      labels: [{ text: `Live Node #${n}`, width: 112, height: 18 }],
    };
    const firstLeaf = currentModel.elkGraph.children.find((c) => !c.children?.length);
    currentModel.streamedNodes = currentModel.streamedNodes ?? [];
    currentModel.streamedEdges = currentModel.streamedEdges ?? [];
    currentModel.streamedMeta = currentModel.streamedMeta ?? {};
    currentModel.streamedNodes.push(newNode);
    currentModel.streamedMeta[newId] = { subtitle: "streamed", accent: "#fb7185" };
    if (firstLeaf) {
      currentModel.streamedEdges.push({
        id: `e_stream_${n}`,
        sources: [firstLeaf.id],
        targets: [newId],
      });
    }
  } else {
    const idx = currentModel.graph.nodes.length;
    const parentIdx = Math.floor(Math.random() * idx);
    currentModel.graph.nodes.push({ id: 500 + n, width: 136, height: 48 });
    currentModel.nodeMeta.push({ title: `Live Node #${n}`, subtitle: "streamed", accent: "#fb7185" });
    currentModel.graph.edges.push({
      id: currentModel.graph.edges.length,
      sourceNode: parentIdx,
      targetNode: idx,
    });
  }
  syncJsonEditor();
  runCurrentLayout(false);
}

function exportSvg() {
  if (!lastRenderScene) return;
  const clone = els.svg.cloneNode(true);
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const w = Math.ceil(lastRenderScene.width + 64);
  const h = Math.ceil(lastRenderScene.height + 64);
  clone.setAttribute("width", String(w));
  clone.setAttribute("height", String(h));
  clone.setAttribute("viewBox", `-32 -32 ${w} ${h}`);
  const root = clone.querySelector("#world-root");
  if (root) root.removeAttribute("transform");
  const blob = new Blob([`<?xml version="1.0" encoding="UTF-8"?>\n${clone.outerHTML}`], {
    type: "image/svg+xml;charset=utf-8",
  });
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
  // Build scenario tabs
  els.scenarioTabs.innerHTML = Object.values(SCENARIOS)
    .map(
      (s) =>
        `<button class="tab-btn" data-scenario="${s.id}">${esc(s.tabLabel)} <span class="tab-pkg">${esc(s.pkgBadge)}</span></button>`,
    )
    .join("");
  for (const btn of els.scenarioTabs.querySelectorAll(".tab-btn")) {
    btn.addEventListener("click", () => selectScenario(btn.dataset.scenario));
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

  // Live controls
  for (const ctrl of [
    els.direction,
    els.algorithm,
    els.edgeStyle,
    els.layering,
    els.placement,
    els.modelOrder,
  ]) {
    ctrl.addEventListener("change", () => runCurrentLayout(false));
  }
  for (const slider of [els.stability, els.padTop, els.aspect]) {
    slider.addEventListener("input", () => runCurrentLayout(false));
  }

  els.streamBtn.addEventListener("click", addStreamNode);
  els.resetBtn.addEventListener("click", () => selectScenario(activeScenarioId));
  els.exportBtn.addEventListener("click", exportSvg);

  // Canvas pan & zoom
  els.stage.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    isPanning = true;
    els.stage.classList.add("panning");
    panStart = { x: e.clientX, y: e.clientY, vx: view.x, vy: view.y };
  });
  window.addEventListener("mousemove", (e) => {
    if (!isPanning) return;
    view.x = panStart.vx + (e.clientX - panStart.x);
    view.y = panStart.vy + (e.clientY - panStart.y);
    applyViewportTransform();
  });
  window.addEventListener("mouseup", () => {
    if (!isPanning) return;
    isPanning = false;
    els.stage.classList.remove("panning");
  });
  els.stage.addEventListener("click", () => {
    if (selectedNodeId && lastRenderScene) {
      selectedNodeId = null;
      renderScene(lastRenderScene, readControls());
    }
  });
  els.stage.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const rect = els.stage.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
      const nextScale = Math.min(2.5, Math.max(0.18, view.scale * factor));
      view.x = mx - ((mx - view.x) / view.scale) * nextScale;
      view.y = my - ((my - view.y) / view.scale) * nextScale;
      view.scale = nextScale;
      applyViewportTransform();
    },
    { passive: false },
  );

  $("btn-zoom-in").addEventListener("click", () => {
    view.scale = Math.min(2.5, view.scale * 1.2);
    applyViewportTransform();
  });
  $("btn-zoom-out").addEventListener("click", () => {
    view.scale = Math.max(0.18, view.scale / 1.2);
    applyViewportTransform();
  });
  $("btn-zoom-fit").addEventListener("click", () => {
    if (lastRenderScene) fitViewport(lastRenderScene);
  });
  $("btn-zoom-reset").addEventListener("click", () => {
    view.scale = 1;
    applyViewportTransform();
  });
}

async function boot() {
  bindEvents();
  const t0 = performance.now();
  const resp = await fetch("../packages/orthel/wasm/orthel.wasm");
  if (!resp.ok) {
    throw new Error(`Failed to fetch orthel.wasm (HTTP ${resp.status}). Serve from repo root.`);
  }
  const wasmBytes = await resp.arrayBuffer();
  wasmBytesLen = wasmBytes.byteLength;
  engine = await initOrthel(wasmBytes);
  elkCompat = new ElkCompat(engine);
  const coldMs = performance.now() - t0;

  els.wasmBadge.innerHTML = `WASM <strong>${(wasmBytesLen / 1024).toFixed(1)} KB</strong>`;
  els.coldBadge.innerHTML = `Cold Init <strong>${coldMs.toFixed(1)} ms</strong>`;

  await selectScenario("agent");
}

boot().catch((err) => {
  els.bannerTitle.textContent = "Failed to initialize orthel.wasm";
  els.bannerDesc.textContent = `${err.message} Run \`pnpm run playground\` from the repository root.`;
});
