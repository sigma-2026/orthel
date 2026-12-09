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
  release: "M2 16h6V6h13v10h9M8 16h13M8 16v10h13V16",
  review: "M2 18h25m-6-5 6 5-6 5M9 18V7h11v11",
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
// Short, single-stroke glyphs remain distinct at the zoom used by the mobile view.
const glyphs = {
  input: "M2 8h12m-4-4 4 4-4 4",
  plan: "M2 12V7h5V3m0 4h6v6",
  answer: "m2 8 4 4 8-8",
  search: "M10 10l4 4M11 6a5 5 0 1 1-10 0 5 5 0 1 1 10 0",
  read: "M3 2h7l3 3v9H3zM6 8h4m-4 3h4",
  calc: "M3 5h10m-8 5h2m3 0h2",
  tool: "m6 4-4 4 4 4m4-8 4 4-4 4",
};
function nodeSvg(n, selected, editable, compact) {
  const { x, y, width: w, height: h } = n;
  const terminal = n.tone === "terminal",
    agent = n.tone === "agent";
  const fill = terminal ? "#cdbaf1" : agent ? "#ff8762" : "#40394d";
  const fg = terminal || agent ? "#251e2c" : "#fff7ed";
  const muted = terminal || agent ? "#483a4c" : "#ded2e7";
  const border = selected
    ? "#fff5da"
    : terminal
      ? "#e1d1ff"
      : agent
        ? "#ffad8d"
        : "#9787a7";
  const title = String(n.title),
    subtitle = String(n.subtitle || "");
  const size = compact ? 12 : editable ? 18 : 14;
  const max = Math.max(2, Math.floor((w - (compact ? 8 : 18)) / (size * 0.58)));
  const visible = title.length > max ? title.slice(0, max - 1) + "…" : title;
  const two = !compact && h >= 39 && subtitle;
  const rx = compact ? 1.5 : 3;
  const body = `<rect class="node-body" x="${x}" y="${y}" width="${w}" height="${h}" rx="${rx}" fill="${fill}" stroke="${border}" stroke-width="${selected ? 2.8 : 1.2}"/>`;
  const type = two
    ? `<text x="${x + 11}" y="${y + h / 2 - (editable ? 8 : 5)}" fill="${muted}" font-family="ui-monospace,monospace" font-size="${editable ? 10 : 9.5}" letter-spacing=".6">${esc(subtitle.toUpperCase())}</text>`
    : "";
  const icon = editable
    ? `<path d="${glyphs[n.id] ?? glyphs.tool}" transform="translate(${x + w - 24} ${y + 10}) scale(.85)" fill="none" stroke="${fg}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"/>`
    : "";
  return `<g class="node-group" role="button" tabindex="0" aria-label="${esc(title)}" data-node-id="${esc(n.id)}"${editable ? ' data-editable=""' : ""}><title>${esc(title)}</title>${body}${type}${icon}<text x="${compact ? x + w / 2 : x + 11}" y="${y + h / 2 + (two ? size * 0.84 : size * 0.35)}" text-anchor="${compact ? "middle" : "start"}" font-size="${size}" font-weight="620" fill="${fg}">${esc(visible)}</text></g>`;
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
  const colors = { plain: "#b9a7cc", reverse: "#ffa57e", bus: "#e6c5fc" };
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
        (g.depth ? "#3c3449" : "#302b3a") +
        '" stroke="#8b7c98" stroke-dasharray="5 4"/><text x="' +
        (g.x + 12) +
        '" y="' +
        (g.y + 17) +
        '" font-size="12" font-weight="600" fill="#e7d9ef">' +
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
        (editable &&
        selected != null &&
        (selected === e.source || selected === e.target)
          ? "#ffae89"
          : colors[k]) +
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
      '<circle cx="' + p.x + '" cy="' + p.y + '" r="2.9" fill="#e5c8ff"/>',
    );
  for (const n of scene.nodes)
    out.push(nodeSvg(n, n.id === selected, editable, scene.nodes.length > 40));
  for (const p of scene.ports)
    out.push(
      '<circle cx="' +
        p.x +
        '" cy="' +
        p.y +
        '" r="3.2" fill="#fff" stroke="#2c2436" stroke-width="1.5" pointer-events="none"/>',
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
          '" rx="4" fill="#34303c" stroke="#89808b"/><text x="' +
          (x + w / 2) +
          '" y="' +
          (y + h / 2 + 3.5) +
          '" text-anchor="middle" font-size="10.5" fill="#f1e4ed">' +
          esc(e.label) +
          "</text></g>",
      );
    }
  out.push("</g>");
  return out.join("");
}
