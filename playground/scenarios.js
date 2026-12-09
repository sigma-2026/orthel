/**
 * Real-world business integration scenarios for the Orthel interactive showcase.
 *
 * Each scenario executes through an actual workspace package:
 * - `agent`   -> `@orthel/react-flow` (`FlowLayoutSession`)
 * - `cloud`   -> `@orthel/elk-compat` (`ElkCompat`)
 * - `lineage` -> `@orthel/elk-compat` (`ElkCompat`)
 * - `org`     -> `orthel` native (`OrthelEngine`)
 * - `stress`  -> `orthel` native (`OrthelEngine`)
 */

export const SCENARIOS = {
  agent: {
    id: "agent",
    tabLabel: "AI Agent Workflow",
    pkgBadge: "@orthel/react-flow",
    title: "AI Agent Orchestration (React Flow Session)",
    description:
      "Runs through @orthel/react-flow FlowLayoutSession with asymmetric group header bars (groupPaddingTop), HEAD/TAIL branch labels, retry cycles, and live incremental Mental-Map stability.",
    features: [
      "FlowLayoutSession",
      "groupPaddingTop",
      "HEAD / TAIL Labels",
      "Mental-Map Churn",
      "Retry Cycle + Self-Loop",
    ],
    defaults: {
      direction: "right",
      algorithm: "layered",
      layeringStrategy: "networkSimplex",
      placementStrategy: "balanced",
      edgeStyle: "rounded",
      stabilityWeight: 0.85,
      groupPaddingTop: 44,
      aspectRatio: 0,
      preserveModelOrder: false,
    },
    build() {
      return {
        kind: "react-flow",
        nodes: [
          {
            id: "trigger",
            width: 148,
            height: 54,
            data: { title: "Webhook Trigger", subtitle: "POST /v1/agent", accent: "#38bdf8" },
          },
          {
            id: "router",
            width: 148,
            height: 54,
            data: { title: "Intent Router", subtitle: "gpt-4o-mini", accent: "#a78bfa" },
          },
          {
            id: "grp_rag",
            width: 0,
            height: 0,
            data: { title: "RAG & Context Pipeline", accent: "#38bdf8" },
          },
          {
            id: "embed",
            parentId: "grp_rag",
            width: 146,
            height: 52,
            data: { title: "Query Embedder", subtitle: "text-embed-3", accent: "#38bdf8" },
          },
          {
            id: "vectordb",
            parentId: "grp_rag",
            width: 146,
            height: 52,
            data: { title: "Hybrid Vector DB", subtitle: "topK = 12", accent: "#38bdf8" },
          },
          {
            id: "rerank",
            parentId: "grp_rag",
            width: 146,
            height: 52,
            data: { title: "Cross-Encoder", subtitle: "rerank top 4", accent: "#38bdf8" },
          },
          {
            id: "grp_tools",
            width: 0,
            height: 0,
            data: { title: "Sandboxed Tool Execution", accent: "#34d399" },
          },
          {
            id: "sql_tool",
            parentId: "grp_tools",
            width: 146,
            height: 52,
            data: { title: "SQL Read Replica", subtitle: "timeout 3s", accent: "#34d399" },
          },
          {
            id: "code_tool",
            parentId: "grp_tools",
            width: 146,
            height: 52,
            data: { title: "WASM Sandbox", subtitle: "zero-net", accent: "#34d399" },
          },
          {
            id: "eval",
            width: 152,
            height: 56,
            data: { title: "Policy Evaluator", subtitle: "guardrails + retry", accent: "#fbbf24" },
          },
          {
            id: "reply",
            width: 148,
            height: 54,
            data: { title: "Stream Response", subtitle: "SSE chunked", accent: "#34d399" },
          },
        ],
        edges: [
          { id: "e1", source: "trigger", target: "router" },
          {
            id: "e2",
            source: "router",
            target: "embed",
            label: "rag",
            labelWidth: 34,
            labelHeight: 18,
            labelPlacement: "tail",
          },
          {
            id: "e3",
            source: "router",
            target: "sql_tool",
            label: "sql",
            labelWidth: 34,
            labelHeight: 18,
            labelPlacement: "tail",
          },
          {
            id: "e4",
            source: "router",
            target: "code_tool",
            label: "exec",
            labelWidth: 40,
            labelHeight: 18,
            labelPlacement: "tail",
          },
          { id: "e5", source: "embed", target: "vectordb" },
          { id: "e6", source: "vectordb", target: "rerank" },
          { id: "e7", source: "rerank", target: "eval" },
          { id: "e8", source: "sql_tool", target: "eval" },
          { id: "e9", source: "code_tool", target: "eval" },
          {
            id: "e10",
            source: "eval",
            target: "reply",
            label: "pass",
            labelWidth: 40,
            labelHeight: 18,
            labelPlacement: "head",
          },
          {
            id: "e11",
            source: "eval",
            target: "router",
            label: "retry",
            labelWidth: 42,
            labelHeight: 18,
            labelPlacement: "center",
          },
          { id: "e12", source: "eval", target: "eval" },
        ],
      };
    },
  },

  cloud: {
    id: "cloud",
    tabLabel: "Cloud VPC Architecture",
    pkgBadge: "@orthel/elk-compat",
    title: "Multi-Level Nested Cloud VPC + 2D Shelf Packing",
    description:
      "Drop-in ELK JSON routed by @orthel/elk-compat: 2-level nested VPC/Subnets with asymmetric header padding, border-clipped container edges, node label auto-sizing, and aspectRatio 2D packing for detached ops services.",
    features: [
      "ElkCompat Drop-In",
      "2-Level Nested Groups",
      "Container Border Clip",
      "aspectRatio 2D Pack",
      "node.labels Sizing",
    ],
    defaults: {
      direction: "right",
      algorithm: "layered",
      layeringStrategy: "networkSimplex",
      placementStrategy: "balanced",
      edgeStyle: "rounded",
      stabilityWeight: 0.75,
      groupPaddingTop: 46,
      aspectRatio: 1.8,
      preserveModelOrder: false,
    },
    build(opts) {
      const padTop = Math.max(18, Math.round(opts.groupPaddingTop));
      return {
        kind: "elk-compat",
        meta: {
          vpc: { title: "AWS Production VPC (us-west-2)", accent: "#38bdf8" },
          pub_sub: { title: "Public Subnet", accent: "#34d399" },
          priv_sub: { title: "Private App Subnet", accent: "#a78bfa" },
          cdn: { subtitle: "CloudFront Edge", accent: "#38bdf8" },
          alb: { subtitle: "HTTPS L7 Proxy", accent: "#34d399" },
          auth: { subtitle: "JWT / OAuth2", accent: "#a78bfa" },
          orders: { subtitle: "gRPC Core", accent: "#a78bfa" },
          pg: { subtitle: "Aurora Primary", accent: "#fbbf24" },
          redis: { subtitle: "Cluster 6.x", accent: "#fb7185" },
          prom: { subtitle: "Metrics Scraper", accent: "#38bdf8" },
          loki: { subtitle: "Log Aggregator", accent: "#38bdf8" },
          pager: { subtitle: "Alert Router", accent: "#fb7185" },
          backup: { subtitle: "S3 Glacier Cron", accent: "#34d399" },
        },
        elkGraph: {
          id: "root",
          layoutOptions: {
            "elk.direction": opts.direction.toUpperCase(),
            "elk.algorithm": opts.algorithm === "tree" ? "mrtree" : opts.algorithm,
            "elk.layered.layering.strategy":
              opts.layeringStrategy === "longestPath" ? "LONGEST_PATH" : "NETWORK_SIMPLEX",
            "elk.layered.nodePlacement.strategy":
              opts.placementStrategy === "compact" ? "SIMPLE" : "BRANDES_KOEPF",
            "elk.spacing.nodeNode": 28,
            "elk.layered.spacing.nodeNodeBetweenLayers": 64,
            "elk.padding": `[top=${padTop},left=18,bottom=18,right=18]`,
            "elk.nodeSize.minimum": "(148, 54)",
            ...(opts.aspectRatio > 0 ? { "elk.aspectRatio": opts.aspectRatio } : {}),
            ...(opts.preserveModelOrder
              ? { "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES" }
              : {}),
          },
          children: [
            { id: "cdn", width: 120, height: 40, labels: [{ text: "Global CDN Edge", width: 132, height: 20 }] },
            {
              id: "vpc",
              layoutOptions: { "elk.padding": `[top=${padTop},left=18,bottom=18,right=18]` },
              children: [
                {
                  id: "pub_sub",
                  children: [
                    { id: "alb", width: 148, height: 54, labels: [{ text: "Application LB", width: 120, height: 18 }] },
                  ],
                },
                {
                  id: "priv_sub",
                  children: [
                    { id: "auth", width: 148, height: 54, labels: [{ text: "Auth Service", width: 112, height: 18 }] },
                    { id: "orders", width: 148, height: 54, labels: [{ text: "Order Engine", width: 112, height: 18 }] },
                    { id: "pg", width: 148, height: 54, labels: [{ text: "Postgres Primary", width: 136, height: 18 }] },
                    { id: "redis", width: 148, height: 54, labels: [{ text: "Redis Cache", width: 112, height: 18 }] },
                  ],
                  edges: [
                    { id: "e_a_r", sources: ["auth"], targets: ["redis"] },
                    { id: "e_o_p", sources: ["orders"], targets: ["pg"] },
                    { id: "e_o_r", sources: ["orders"], targets: ["redis"] },
                  ],
                },
              ],
              edges: [
                { id: "e_alb_priv", sources: ["alb"], targets: ["auth"] },
                { id: "e_alb_ord", sources: ["alb"], targets: ["orders"] },
              ],
            },
            // Detached Observability & Batch components -> packed cleanly by aspectRatio
            { id: "prom", width: 148, height: 54, labels: [{ text: "Prometheus", width: 100, height: 18 }] },
            { id: "loki", width: 148, height: 54, labels: [{ text: "Grafana Loki", width: 112, height: 18 }] },
            { id: "pager", width: 148, height: 54, labels: [{ text: "PagerDuty", width: 100, height: 18 }] },
            { id: "backup", width: 148, height: 54, labels: [{ text: "Nightly Snapshot", width: 136, height: 18 }] },
          ],
          edges: [
            {
              id: "e_cdn_vpc",
              sources: ["cdn"],
              targets: ["pub_sub"],
              labels: [{ text: "TLS 1.3", width: 52, height: 18 }],
            },
            { id: "e_prom_pager", sources: ["prom"], targets: ["pager"] },
            { id: "e_loki_pager", sources: ["loki"], targets: ["pager"] },
          ],
        },
      };
    },
  },

  lineage: {
    id: "lineage",
    tabLabel: "Data Lineage & Bus",
    pkgBadge: "@orthel/elk-compat",
    title: "Hyperedge Bus, FIXED_RATIO Ports & Model Order",
    description:
      "Showcases 2->2 hyperedge synthesis with glowing orthogonal junctionPoints, fractional FIXED_RATIO port anchors, and live toggle for considerModelOrder (lock declaration order vs minimize crossings).",
    features: [
      "Hyperedge 2->2",
      "junctionPoints",
      "FIXED_RATIO Ports",
      "considerModelOrder",
      "HEAD / TAIL Labels",
    ],
    defaults: {
      direction: "right",
      algorithm: "layered",
      layeringStrategy: "networkSimplex",
      placementStrategy: "balanced",
      edgeStyle: "rounded",
      stabilityWeight: 0.75,
      groupPaddingTop: 36,
      aspectRatio: 0,
      preserveModelOrder: true,
    },
    build(opts) {
      return {
        kind: "elk-compat",
        meta: {
          kafka: { subtitle: "events.orders", accent: "#38bdf8" },
          cdc: { subtitle: "Debezium CDC", accent: "#38bdf8" },
          flink: { subtitle: "FIXED_RATIO Ports", accent: "#a78bfa" },
          enrich: { subtitle: "FIXED_ORDER Ports", accent: "#a78bfa" },
          dw: { subtitle: "Snowflake Gold", accent: "#34d399" },
          rt: { subtitle: "ClickHouse OLAP", accent: "#fbbf24" },
          audit: { subtitle: "Iceberg Archive", accent: "#fb7185" },
        },
        elkGraph: {
          id: "root",
          layoutOptions: {
            "elk.direction": opts.direction.toUpperCase(),
            "elk.algorithm": opts.algorithm === "tree" ? "mrtree" : opts.algorithm,
            "elk.layered.layering.strategy":
              opts.layeringStrategy === "longestPath" ? "LONGEST_PATH" : "NETWORK_SIMPLEX",
            "elk.layered.nodePlacement.strategy":
              opts.placementStrategy === "compact" ? "SIMPLE" : "BRANDES_KOEPF",
            "elk.spacing.nodeNode": 34,
            "elk.layered.spacing.nodeNodeBetweenLayers": 88,
            ...(opts.preserveModelOrder
              ? { "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES" }
              : {}),
          },
          children: [
            {
              id: "kafka",
              width: 154,
              height: 58,
              labels: [{ text: "Kafka Topic", width: 100, height: 18 }],
            },
            {
              id: "cdc",
              width: 154,
              height: 58,
              labels: [{ text: "Postgres CDC", width: 112, height: 18 }],
            },
            {
              id: "flink",
              width: 164,
              height: 82,
              labels: [{ text: "Flink Stream Join", width: 132, height: 18 }],
              layoutOptions: { "elk.portConstraints": "FIXED_RATIO" },
              ports: [
                { id: "fl_in_0", x: 0.25, layoutOptions: { "elk.port.side": "WEST" } },
                { id: "fl_in_1", x: 0.75, layoutOptions: { "elk.port.side": "WEST" } },
                { id: "fl_out_0", x: 0.3, layoutOptions: { "elk.port.side": "EAST" } },
                { id: "fl_out_1", x: 0.75, layoutOptions: { "elk.port.side": "EAST" } },
              ],
            },
            {
              id: "enrich",
              width: 164,
              height: 76,
              labels: [{ text: "Feature Enricher", width: 132, height: 18 }],
              layoutOptions: { "elk.portConstraints": "FIXED_ORDER" },
              ports: [
                { id: "en_in_0", layoutOptions: { "elk.port.side": "WEST", "elk.port.index": 0 } },
                { id: "en_out_0", layoutOptions: { "elk.port.side": "EAST", "elk.port.index": 0 } },
              ],
            },
            {
              id: "dw",
              width: 156,
              height: 56,
              labels: [{ text: "Data Warehouse", width: 120, height: 18 }],
            },
            {
              id: "rt",
              width: 156,
              height: 56,
              labels: [{ text: "Realtime OLAP", width: 120, height: 18 }],
            },
            {
              id: "audit",
              width: 156,
              height: 56,
              labels: [{ text: "Compliance Lake", width: 128, height: 18 }],
            },
          ],
          edges: [
            // Crossed inputs to demonstrate considerModelOrder toggle live
            { id: "e_k_e", sources: ["kafka"], targets: ["en_in_0"] },
            { id: "e_k_f", sources: ["kafka"], targets: ["fl_in_1"] },
            { id: "e_c_f", sources: ["cdc"], targets: ["fl_in_0"] },
            // True 2 -> 2 Hyperedge sharing an orthogonal trunk + junction point
            {
              id: "bus_hyper",
              sources: ["fl_out_0", "en_out_0"],
              targets: ["dw", "rt"],
              labels: [
                {
                  text: "2->2 bus",
                  width: 62,
                  height: 18,
                  layoutOptions: { "elk.edgeLabels.placement": "HEAD" },
                },
              ],
            },
            {
              id: "e_fl_audit",
              sources: ["fl_out_1"],
              targets: ["audit"],
              labels: [
                {
                  text: "dlq",
                  width: 34,
                  height: 18,
                  layoutOptions: { "elk.edgeLabels.placement": "TAIL" },
                },
              ],
            },
          ],
        },
      };
    },
  },

  org: {
    id: "org",
    tabLabel: "Org Tree & Splines",
    pkgBadge: "orthel native",
    title: "Multi-Algorithm (Tree / Force / Layered) + Smooth Splines",
    description:
      "Direct native OrthelEngine invocation showcasing Tidy Tree (MrTree-style) hierarchy, one-click switch to Force-Directed or Layered, and cubic-Bezier spline paths via pointsToSplineSvgPath().",
    features: [
      "Tidy Tree Algorithm",
      "Force-Directed Mode",
      "pointsToSplineSvgPath",
      "4-Direction Flow",
    ],
    defaults: {
      direction: "down",
      algorithm: "tree",
      layeringStrategy: "networkSimplex",
      placementStrategy: "balanced",
      edgeStyle: "spline",
      stabilityWeight: 0.75,
      groupPaddingTop: 32,
      aspectRatio: 0,
      preserveModelOrder: false,
    },
    build() {
      const specs = [
        ["VP Engineering", "Platform & Core", "#38bdf8"],
        ["Layout Kernel", "Rust / WASM", "#a78bfa"],
        ["Frontend SDK", "React Flow / TS", "#34d399"],
        ["Infra & Bench", "CI / Visual VLM", "#fbbf24"],
        ["Crossing Min", "Fenwick BIT", "#a78bfa"],
        ["Coord Placer", "Brandes-Kopf", "#a78bfa"],
        ["Channel Router", "Left-Edge", "#a78bfa"],
        ["ELK Compat", "Drop-in Adapter", "#34d399"],
        ["Worker RPC", "Zero-Copy OTHL", "#34d399"],
        ["Fuzz Harness", "3k Graph Gate", "#fbbf24"],
        ["Visual Diff", "resvg + Rubric", "#fbbf24"],
      ];
      const edges = [
        [0, 1],
        [0, 2],
        [0, 3],
        [1, 4],
        [1, 5],
        [1, 6],
        [2, 7],
        [2, 8],
        [3, 9],
        [3, 10],
      ];
      return {
        kind: "native",
        nodeMeta: specs.map(([title, subtitle, accent]) => ({ title, subtitle, accent })),
        groupMeta: {},
        graph: {
          nodes: specs.map((_, idx) => ({ id: idx + 1, width: 146, height: 52 })),
          ports: [],
          edges: edges.map(([s, t], idx) => ({ id: idx, sourceNode: s, targetNode: t })),
        },
      };
    },
  },

  stress: {
    id: "stress",
    tabLabel: "120-Node Live Stress",
    pkgBadge: "orthel native",
    title: "120-Node Multi-Module DAG (Sub-Millisecond WASM Speed)",
    description:
      "Procedurally generated 120-node, 4-module enterprise graph with cross-module long edges and labels — laid out live in the browser via the 87.5 KB orthel.wasm binary.",
    features: [
      "120 Nodes / 180+ Edges",
      "4 Grouped Modules",
      "Sub-ms WASM Engine",
      "Pan & Zoom Canvas",
    ],
    defaults: {
      direction: "right",
      algorithm: "layered",
      layeringStrategy: "networkSimplex",
      placementStrategy: "balanced",
      edgeStyle: "rounded",
      stabilityWeight: 0.75,
      groupPaddingTop: 38,
      aspectRatio: 0,
      preserveModelOrder: false,
    },
    build() {
      const layers = 12;
      const perLayer = 10;
      const nodes = [];
      const nodeMeta = [];
      const edges = [];
      const accents = ["#38bdf8", "#a78bfa", "#34d399", "#fbbf24"];
      const groupMeta = {
        1: { title: "Ingestion Tier (L0-L2)", accent: "#38bdf8" },
        2: { title: "Transform Tier (L3-L5)", accent: "#a78bfa" },
        3: { title: "Serving Tier (L6-L8)", accent: "#34d399" },
        4: { title: "Analytics Tier (L9-L11)", accent: "#fbbf24" },
      };

      for (let l = 0; l < layers; l++) {
        const gid = Math.floor(l / 3) + 1;
        for (let r = 0; r < perLayer; r++) {
          const id = l * perLayer + r;
          nodes.push({ id: id + 1, width: 96, height: 34, groupId: gid });
          nodeMeta.push({
            title: `Svc ${l}.${r}`,
            subtitle: `tier-${gid}`,
            accent: accents[gid - 1],
          });
        }
      }

      let eid = 0;
      for (let l = 0; l < layers - 1; l++) {
        for (let r = 0; r < perLayer; r++) {
          const src = l * perLayer + r;
          const dst1 = (l + 1) * perLayer + r;
          edges.push({ id: eid++, sourceNode: src, targetNode: dst1 });
          if ((l + r) % 2 === 0) {
            const dst2 = (l + 1) * perLayer + ((r + 1) % perLayer);
            edges.push({ id: eid++, sourceNode: src, targetNode: dst2 });
          }
          if (l + 2 < layers && r % 4 === 0) {
            const skip = (l + 2) * perLayer + ((r + 2) % perLayer);
            edges.push({ id: eid++, sourceNode: src, targetNode: skip });
          }
        }
      }

      return {
        kind: "native",
        nodeMeta,
        groupMeta,
        graph: { nodes, ports: [], edges },
      };
    },
  },
};

export const INTEGRATION_SNIPPETS = {
  "react-flow": `import orthelWasmUrl from "orthel/wasm?url";
import { createReactFlowLayout, getOrthelEdgePath } from "@orthel/react-flow";

// 1. One-line init (38 KB gzip WASM + automatic Mental-Map)
const orthel = await createReactFlowLayout(fetch(orthelWasmUrl), {
  direction: "LR",          // "LR"|"TB"|"RL"|"BT" or "right"|"down"|"left"|"up"
  stabilityWeight: 0.85,    // Low-churn incremental updates
  groupPadding: 18,
  groupPaddingTop: 44,      // Group header bar clearance
});

// 2. Drop-in layout call — auto-sets sourcePosition/targetPosition + orthogonal paths
const { nodes, edges } = orthel.layout(rfNodes, rfEdges);

// 3. Inside custom React Flow Edge component:
// const info = getOrthelEdgePath(edge); // { path, labelX, labelY }`,

  "dagre-migrate": `// BEFORE (dagre):
// const g = new dagre.graphlib.Graph();
// g.setGraph({ rankdir: "LR" });
// nodes.forEach((n) => g.setNode(n.id, { width: 180, height: 64 }));
// edges.forEach((e) => g.setEdge(e.source, e.target));
// dagre.layout(g);

// AFTER (@orthel/react-flow — 5-line drop-in with fixed ports & Mental-Map):
import orthelWasmUrl from "orthel/wasm?url";
import { createReactFlowLayout } from "@orthel/react-flow";

const orthel = await createReactFlowLayout(fetch(orthelWasmUrl));

export function getLayoutedElements(nodes, edges, direction = "LR") {
  return orthel.layout(nodes, edges, { direction });
}`,

  "elk-compat": `import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel } from "orthel";
import { ElkCompat } from "@orthel/elk-compat";

const engine = await initOrthel(fetch(orthelWasmUrl));
const elk = new ElkCompat(engine);

// Drop-in replacement for new ELK().layout(graph)
const laidOut = await elk.layout({
  id: "root",
  layoutOptions: {
    "elk.direction": "RIGHT",
    "elk.padding": "[top=46,left=18,bottom=18,right=18]",
    "elk.aspectRatio": 1.8,
    "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES",
  },
  children: [...],
  edges: [{ id: "bus", sources: ["p1", "p2"], targets: ["t1", "t2"] }],
});`,

  native: `import orthelWasmUrl from "orthel/wasm?url";
import { initOrthel, pointsToSplineSvgPath, extractJunctionPoints } from "orthel";

const engine = await initOrthel(fetch(orthelWasmUrl));
const result = engine.layout(graph, {
  direction: "right",
  algorithm: "layered",     // "layered" | "tree" | "force"
  groupPaddingTop: 44,
  aspectRatio: 1.8,
  preserveModelOrder: true,
});

const d = pointsToSplineSvgPath(result.edges[0].points, 0.5);
const junctions = extractJunctionPoints(result.edges);`,
};
