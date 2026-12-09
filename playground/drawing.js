// SVG presentation is self-contained so a downloaded drawing has the same type and colours.
export const esc = (v) =>
  String(v ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
const previews = {
  research: "M3 16h8m0 0V6h9m-9 10h9m-9 0v10h9m0-20h3v20h-3m3-10h6",
  agent: "M3 19h6V8h9v11h10M9 19v7h13v-7",
  cloud: "M3 5h26v21H3zM7 11h9v11H7zM16 16h8m-3-3 3 3-3 3",
  lineage: "M2 7h7v9h14V7h7M2 25h7v-9m14 0v9h7",
  org: "M16 5v9M5 25V14h22v11m-11-11v11",
  stress: "M4 6h24M4 16h24M4 26h24M7 6v20m9-20v20m9-20v20",
};
export function thumbnail(id) {
  return (
    '<svg aria-hidden="true" viewBox="0 0 32 32"><path d="' +
    previews[id] +
    '" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>'
  );
}
const icons = {
  Input: "M3 8h11m-4-4 4 4-4 4",
  Agent: "m8 1 1.7 5.2L15 8l-5.3 1.8L8 15l-1.7-5.2L1 8l5.3-1.8z",
  Output: "m3 8 3.4 3.4L14 4",
  Tool: "m6 4-4 4 4 4m4-8 4 4-4 4",
};
function nodeSvg(n, selected, editable, compact) {
  const { x, y, width: w, height: h } = n;
  const dark = n.tone === "terminal",
    agent = n.tone === "agent";
  const fill = dark ? "#264738" : agent ? "#def3a7" : "#ffffff";
  const ink = dark ? "#ffffff" : "#20382e",
    muted = dark ? "#c6d9c5" : "#4e6455";
  const title = String(n.title),
    subtitle = String(n.subtitle || "");
  const size = compact ? 12 : editable ? 19 : 14;
  // Bound long user labels inside a node; the accessible name and inspector retain the full title.
  const max = Math.max(2, Math.floor((w - (compact ? 8 : 21)) / (size * 0.58)));
  const visible = title.length > max ? title.slice(0, max - 1) + "…" : title;
  const glyph = icons[subtitle];
  const two = !compact && h >= 39 && subtitle;
  const body =
    '<rect class="node-body" x="' +
    x +
    '" y="' +
    y +
    '" width="' +
    w +
    '" height="' +
    h +
    '" rx="' +
    (compact ? 5 : 9) +
    '" fill="' +
    fill +
    '" stroke="' +
    (selected ? "#3b7a3f" : dark ? "#264738" : agent ? "#96b96d" : "#a6b9a8") +
    '" stroke-width="' +
    (selected ? 3 : 1.35) +
    '"/>';
  return (
    '<g class="node-group" role="button" tabindex="0" aria-label="' +
    esc(title) +
    '" data-node-id="' +
    esc(n.id) +
    '"' +
    (editable ? ' data-editable=""' : "") +
    "><title>" +
    esc(title) +
    "</title>" +
    body +
    (two
      ? '<text x="' +
        (x + 13) +
        '" y="' +
        (y + h / 2 - (editable ? 8 : 5)) +
        '" fill="' +
        muted +
        '" font-size="' +
        (editable ? 11 : 10.5) +
        '">' +
        esc(subtitle) +
        "</text>"
      : "") +
    (editable && glyph
      ? '<path d="' +
        glyph +
        '" transform="translate(' +
        (x + w - 27) +
        " " +
        (y + 10) +
        ') scale(.85)" fill="none" stroke="' +
        muted +
        '" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>'
      : "") +
    '<text x="' +
    (compact ? x + w / 2 : x + 13) +
    '" y="' +
    (y + h / 2 + (two ? size * 0.86 : size * 0.35)) +
    '" text-anchor="' +
    (compact ? "middle" : "start") +
    '" font-size="' +
    size +
    '" font-weight="620" fill="' +
    ink +
    '">' +
    esc(visible) +
    "</text></g>"
  );
}
export function boundsOf(scene) {
  let x = Infinity,
    y = Infinity,
    r = -Infinity,
    b = -Infinity;
  function include(px, py) {
    x = Math.min(x, px);
    y = Math.min(y, py);
    r = Math.max(r, px);
    b = Math.max(b, py);
  }
  for (const n of [...scene.nodes, ...scene.groups]) {
    include(n.x, n.y);
    include(n.x + n.width, n.y + n.height);
  }
  for (const e of scene.edges) {
    for (const p of e.points) include(p.x, p.y);
    if (e.labelPos && e.label) {
      include(e.labelPos.x, e.labelPos.y);
      include(
        e.labelPos.x +
          Math.max(e.labelWidth || 0, String(e.label).length * 6 + 8),
        e.labelPos.y + Math.max(e.labelHeight || 0, 16),
      );
    }
  }
  return Number.isFinite(x)
    ? { x, y, w: Math.max(1, r - x), h: Math.max(1, b - y) }
    : { x: 0, y: 0, w: 100, h: 70 };
}
export function draw(scene, selected, editable, pathFor) {
  const out = ["<defs>"];
  const colors = { plain: "#657e6b", reverse: "#a15c2b", bus: "#397858" };
  for (const [k, c] of Object.entries(colors))
    out.push(
      '<marker id="arr-' +
        k +
        '" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="5" markerHeight="5" orient="auto"><path d="M1 1l8 4-8 4z" fill="' +
        c +
        '"/></marker>',
    );
  out.push(
    '</defs><g id="world-root" font-family="-apple-system,BlinkMacSystemFont,Segoe UI,Arial,sans-serif">',
  );
  for (const g of [...scene.groups].sort((a, b) => a.depth - b.depth))
    out.push(
      '<g><rect x="' +
        g.x +
        '" y="' +
        g.y +
        '" width="' +
        g.width +
        '" height="' +
        g.height +
        '" rx="10" fill="' +
        (g.depth ? "#e6eee1" : "#f1f5eb") +
        '" stroke="#b5c4af" stroke-dasharray="5 4"/><text x="' +
        (g.x + 12) +
        '" y="' +
        (g.y + 17) +
        '" font-size="12" font-weight="600" fill="#415a47">' +
        esc(g.title) +
        "</text></g>",
    );
  for (const e of scene.edges) {
    if (e.points.length < 2) continue;
    const k = e.wasReversed ? "reverse" : e.isHyper ? "bus" : "plain";
    out.push(
      '<path d="' +
        pathFor(e.points) +
        '" stroke="' +
        colors[k] +
        '" fill="none" stroke-width="' +
        (scene.nodes.length > 40 ? 1.3 : 2) +
        '" stroke-linecap="round" stroke-linejoin="round"' +
        (e.wasReversed ? ' stroke-dasharray="5 4"' : "") +
        (editable ? "" : ' marker-end="url(#arr-' + k + ')"') +
        "/>",
    );
  }
  for (const p of scene.junctions)
    out.push(
      '<circle cx="' + p.x + '" cy="' + p.y + '" r="2.9" fill="#42754f"/>',
    );
  for (const n of scene.nodes)
    out.push(nodeSvg(n, n.id === selected, editable, scene.nodes.length > 40));
  for (const p of scene.ports)
    out.push(
      '<circle cx="' +
        p.x +
        '" cy="' +
        p.y +
        '" r="3.2" fill="#fff" stroke="#487152" stroke-width="1.5" pointer-events="none"/>',
    );
  for (const e of scene.edges)
    if (e.label && e.labelPos) {
      const { x, y } = e.labelPos,
        w = Math.max(e.labelWidth || 0, String(e.label).length * 6 + 8),
        h = Math.max(e.labelHeight || 0, 16);
      out.push(
        '<g pointer-events="none"><rect x="' +
          x +
          '" y="' +
          y +
          '" width="' +
          w +
          '" height="' +
          h +
          '" rx="4" fill="#fffdf5" stroke="#d7d4c1"/><text x="' +
          (x + w / 2) +
          '" y="' +
          (y + h / 2 + 3.5) +
          '" text-anchor="middle" font-size="10.5" fill="#534e3d">' +
          esc(e.label) +
          "</text></g>",
      );
    }
  out.push("</g>");
  return out.join("");
}
