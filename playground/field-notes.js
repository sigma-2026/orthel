// The three plates are archived outputs, each comparing the same input at the same scale.
const studies = [
  {
    name: "Crossings & width",
    file: "dag-before-after.svg",
    value: "2,066 → 1,584 px",
    note: "The drawing gets narrower and crossings drop from 21 to 19. The tradeoff on this graph: eight extra bends.",
    doc: "DAG-AND-EDITING-2026-12-09.zh-CN.md",
  },
  {
    name: "Fewer bends",
    file: "bends-default-before-after.svg",
    value: "56 → 52 bends",
    note: "A later routing pass removes four turns. The node span stays at 1,584 px and the crossing count stays at 19.",
    doc: "DAG-BENDS-2026-12-09.zh-CN.md",
  },
  {
    name: "Free ports",
    file: "bends-free-before-after.svg",
    value: "56 → 48 bends",
    note: "Letting endpoints choose their side removes eight turns on this graph. Use fixed ports when a handle carries meaning.",
    doc: "DAG-BENDS-2026-12-09.zh-CN.md",
  },
];
export const patchGuide = {
  research: [
    "Drag a tool or append a branch to see what stays in place.",
    "real-ai-rag-pipeline",
    "Trace Plan",
  ],
  agent: [
    "Follow retrieval and tool execution through two nested workflows.",
    "real-ai-rag-pipeline",
  ],
  cloud: [
    "Inspect the subnet boundaries and the services they contain.",
    "real-microservices-grouped",
  ],
  lineage: [
    "Trace an event from its sources through transformation and storage.",
    "real-etl-data-lineage",
  ],
  release: [
    "Parallel checks fan out, then join at a single deployment gate.",
    "real-cicd-release-dag",
  ],
  review: [
    "A change request loops back to drafting. The approval path continues forward.",
    "cyclic-state-machine",
  ],
  org: [
    "A top-down tree keeps each team under its reporting line.",
    "tree-unbalanced-org",
  ],
  stress: [
    "Explore twelve layers of services, with cross-tier dependencies.",
    "stress-scale-2000",
  ],
};

export function bindFieldNotes() {
  const $ = (id) => document.getElementById(id);
  const tabs = $("study-tabs"),
    img = $("study-img");
  const filesBase = new URL(img.getAttribute("src"), document.baseURI);
  studies.forEach((study, index) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = study.name;
    b.addEventListener("click", () => select(index));
    tabs.append(b);
  });
  function select(index) {
    const s = studies[index],
      url = new URL(s.file, filesBase).href;
    img.src = url;
    img.alt = s.name + ": " + s.value + ". " + s.note;
    $("study-zoom").href = url;
    $("study-value").textContent = s.value;
    $("study-note").textContent = s.note;
    $("study-source").href =
      "https://github.com/sigma-2026/orthel/blob/main/docs/" + s.doc;
    [...tabs.children].forEach((b, i) =>
      b.setAttribute("aria-pressed", String(i === index)),
    );
  }
  select(0);
}

// Count unchanged *geometry* in the Playground; the drag lab separately measures object reuse.
export function editSummary(before, after, type) {
  const positions = new Map(after.nodes.map((n) => [n.id, n]));
  const fixed = before.nodes.filter((n) => {
    const p = positions.get(n.id);
    return p && n.x === p.x && n.y === p.y;
  }).length;
  if (type === "append")
    return (
      fixed + " / " + before.nodes.length + " existing nodes stayed in place."
    );
  const edges = new Map(after.edges.map((e) => [e.id, e.points]));
  const same = before.edges.filter((e) => {
    const p = edges.get(e.id);
    return (
      p &&
      p.length === e.points.length &&
      p.every((q, i) => q.x === e.points[i].x && q.y === e.points[i].y)
    );
  }).length;
  return same + " / " + before.edges.length + " routes kept their shape.";
}
