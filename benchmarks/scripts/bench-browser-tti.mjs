#!/usr/bin/env node
// Clean-room Headless Chromium Cold-Start TTI benchmark via Chrome DevTools Protocol (CDP).
// Uses zero third-party packages (Node 22 built-in http, zlib, WebSocket, child_process)
// to measure real browser Cold-Start TTI:
//   TTI = T_fetch + T_wasm_compile_instantiate + T_first_200_node_layout
// under both Desktop (unthrottled) and Fast 4G + 4x mobile CPU throttling profiles.

import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const WASM_PATH = path.join(ROOT, "packages/orthel/wasm/orthel.wasm");
const DIST_DIR = path.join(ROOT, "packages/orthel/dist");

if (!fs.existsSync(WASM_PATH)) {
  console.error("[bench-browser] Missing orthel.wasm. Run `pnpm run build:wasm` first.");
  process.exit(1);
}
if (!fs.existsSync(path.join(DIST_DIR, "index.js"))) {
  console.error("[bench-browser] Missing packages/orthel/dist. Run `pnpm run build:ts` first.");
  process.exit(1);
}

function findChromeBinary() {
  const candidates = [
    process.env.CHROME_PATH,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);
  for (const bin of candidates) {
    if (fs.existsSync(bin)) return bin;
  }
  return null;
}

const chromeBin = findChromeBinary();
if (!chromeBin) {
  console.error(
    "[bench-browser] Chrome/Chromium not found. Set CHROME_PATH=/path/to/chrome to run.",
  );
  process.exit(1);
}

const wasmRaw = fs.readFileSync(WASM_PATH);
const wasmGzip = zlib.gzipSync(wasmRaw, { level: 9 });

// Clean-room synthetic gzipped binary payloads strictly matching documented wire transfer
// budgets of larger engines (~400 KB gzip for ~1.4 MB JS engine; ~1.6 MB gzip for ~5.4 MB WASM)
// to measure real Fast 4G network-transfer lower bounds without importing any EPL/GPL code.
function makeIncompressibleBuffer(bytes) {
  const buf = Buffer.allocUnsafe(bytes);
  let state = 0x12345678;
  for (let i = 0; i < bytes; i += 4) {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    buf.writeUInt32LE(state >>> 0, i);
  }
  return buf;
}

const synth400kGzip = makeIncompressibleBuffer(400 * 1024);
const synth1600kGzip = makeIncompressibleBuffer(1600 * 1024);

const HARNESS_HTML = `<!doctype html>
<html>
<head><meta charset="utf-8"><title>orthel Cold-Start TTI Harness</title></head>
<body>
<script type="module">
import { initOrthel } from "/dist/index.js";

function make200NodeGraph() {
  const n = 200;
  const nodes = Array.from({ length: n }, (_, i) => ({
    id: i,
    width: 120 + (i % 4) * 16,
    height: 44 + (i % 3) * 8,
  }));
  const edges = [];
  let eid = 0;
  for (let i = 0; i < n - 1; i++) {
    edges.push({ id: eid++, sourceNode: i, targetNode: i + 1 });
    if (i + 3 < n && i % 2 === 0) {
      edges.push({ id: eid++, sourceNode: i, targetNode: i + 3 });
    }
  }
  return { nodes, edges };
}

window.__runOrthelTti = async () => {
  const graph = make200NodeGraph();
  const t0 = performance.now();
  const resp = await fetch("/orthel.wasm?bust=" + Math.random(), { cache: "no-store" });
  const bytes = await resp.arrayBuffer();
  const tFetchDone = performance.now();

  const engine = await initOrthel(bytes);
  const tInitDone = performance.now();

  const result = engine.layout(graph, { direction: "right" });
  const tLayoutDone = performance.now();

  return {
    fetchMs: +(tFetchDone - t0).toFixed(2),
    initMs: +(tInitDone - tFetchDone).toFixed(2),
    layoutMs: +(tLayoutDone - tInitDone).toFixed(2),
    totalTtiMs: +(tLayoutDone - t0).toFixed(2),
    nodeCount: result.nodes.length,
    edgeCount: result.edges.length,
    layers: result.metrics.layerCount,
    crossings: result.metrics.crossings,
    bytes: bytes.byteLength,
  };
};

window.__measureTransferMs = async (endpoint) => {
  const t0 = performance.now();
  const resp = await fetch(endpoint + "?bust=" + Math.random(), { cache: "no-store" });
  const buf = await resp.arrayBuffer();
  return {
    fetchMs: +(performance.now() - t0).toFixed(2),
    bytes: buf.byteLength,
  };
};

window.__harnessReady = true;
</script>
</body>
</html>`;

const server = http.createServer((req, res) => {
  const urlPath = (req.url ?? "/").split("?")[0];
  res.setHeader("Cache-Control", "no-store");

  if (urlPath === "/") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(HARNESS_HTML);
    return;
  }

  if (urlPath === "/orthel.wasm") {
    const acceptGzip = (req.headers["accept-encoding"] ?? "").includes("gzip");
    if (acceptGzip) {
      res.writeHead(200, {
        "Content-Type": "application/wasm",
        "Content-Encoding": "gzip",
        "Content-Length": wasmGzip.byteLength,
      });
      res.end(wasmGzip);
    } else {
      res.writeHead(200, {
        "Content-Type": "application/wasm",
        "Content-Length": wasmRaw.byteLength,
      });
      res.end(wasmRaw);
    }
    return;
  }

  if (urlPath === "/baseline-400kb") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Length": synth400kGzip.byteLength,
    });
    res.end(synth400kGzip);
    return;
  }

  if (urlPath === "/baseline-1600kb") {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Length": synth1600kGzip.byteLength,
    });
    res.end(synth1600kGzip);
    return;
  }

  if (urlPath.startsWith("/dist/")) {
    const file = path.join(DIST_DIR, path.basename(urlPath));
    if (fs.existsSync(file) && file.endsWith(".js")) {
      res.writeHead(200, { "Content-Type": "application/javascript; charset=utf-8" });
      res.end(fs.readFileSync(file));
      return;
    }
  }

  res.writeHead(404);
  res.end("Not found");
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();
const baseUrl = `http://127.0.0.1:${port}`;

const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "orthel-chrome-"));
const chrome = spawn(
  chromeBin,
  [
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu",
    "--disable-dev-shm-usage",
    "--remote-debugging-port=0",
    `--user-data-dir=${userDataDir}`,
    "about:blank",
  ],
  { stdio: ["ignore", "pipe", "pipe"] },
);

const wsUrl = await new Promise((resolve, reject) => {
  let stderr = "";
  const timer = setTimeout(() => reject(new Error(`Timed out waiting for Chrome DevTools:\n${stderr}`)), 15000);
  chrome.stderr.on("data", (chunk) => {
    stderr += chunk.toString();
    const m = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
    if (m) {
      clearTimeout(timer);
      resolve(m[1]);
    }
  });
  chrome.on("exit", (code) => {
    clearTimeout(timer);
    reject(new Error(`Chrome exited early (${code}):\n${stderr}`));
  });
});

class CdpClient {
  #ws;
  #nextId = 1;
  #pending = new Map();

  constructor(url) {
    this.#ws = new WebSocket(url);
    this.#ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id && this.#pending.has(msg.id)) {
        const { resolve, reject } = this.#pending.get(msg.id);
        this.#pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });
  }

  async open() {
    if (this.#ws.readyState === WebSocket.OPEN) return;
    await new Promise((resolve, reject) => {
      this.#ws.addEventListener("open", resolve, { once: true });
      this.#ws.addEventListener("error", reject, { once: true });
    });
  }

  send(method, params = {}, sessionId) {
    const id = this.#nextId++;
    const payload = { id, method, params, ...(sessionId ? { sessionId } : {}) };
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.#ws.send(JSON.stringify(payload));
    });
  }

  close() {
    this.#ws.close();
  }
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

async function runProfile(cdp, sessionId, label, { cpuRate, latencyMs, downloadBps }) {
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: cpuRate }, sessionId);
  await cdp.send(
    "Network.emulateNetworkConditions",
    {
      offline: false,
      latency: latencyMs,
      downloadThroughput: downloadBps,
      uploadThroughput: downloadBps,
    },
    sessionId,
  );

  const runs = [];
  for (let i = 0; i < 3; i++) {
    const evalRes = await cdp.send(
      "Runtime.evaluate",
      { expression: "window.__runOrthelTti()", awaitPromise: true, returnByValue: true },
      sessionId,
    );
    runs.push(evalRes.result.value);
  }

  const base400 = await cdp.send(
    "Runtime.evaluate",
    { expression: "window.__measureTransferMs('/baseline-400kb')", awaitPromise: true, returnByValue: true },
    sessionId,
  );
  const base1600 = await cdp.send(
    "Runtime.evaluate",
    { expression: "window.__measureTransferMs('/baseline-1600kb')", awaitPromise: true, returnByValue: true },
    sessionId,
  );

  return {
    label,
    fetchMs: median(runs.map((r) => r.fetchMs)),
    initMs: median(runs.map((r) => r.initMs)),
    layoutMs: median(runs.map((r) => r.layoutMs)),
    totalTtiMs: median(runs.map((r) => r.totalTtiMs)),
    nodes: runs[0].nodeCount,
    edges: runs[0].edgeCount,
    transfer400kMs: base400.result.value.fetchMs,
    transfer1600kMs: base1600.result.value.fetchMs,
  };
}

const cdp = new CdpClient(wsUrl);
try {
  await cdp.open();
  const { targetId } = await cdp.send("Target.createTarget", { url: baseUrl });
  const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });
  await cdp.send("Network.enable", {}, sessionId);
  await cdp.send("Network.setCacheDisabled", { cacheDisabled: true }, sessionId);
  await cdp.send("Runtime.enable", {}, sessionId);

  // Wait for module harness to initialize.
  for (let i = 0; i < 50; i++) {
    const ready = await cdp.send(
      "Runtime.evaluate",
      { expression: "Boolean(window.__harnessReady)", returnByValue: true },
      sessionId,
    );
    if (ready.result?.value) break;
    await new Promise((r) => setTimeout(r, 50));
  }

  const desktop = await runProfile(cdp, sessionId, "Desktop (Unthrottled)", {
    cpuRate: 1,
    latencyMs: 0,
    downloadBps: -1,
  });

  // Fast 4G (~1.6 Mbps downlink, 150 ms RTT) + 4x Mobile CPU throttling per docs/BENCHMARKS.md
  const fast4g = await runProfile(cdp, sessionId, "Fast 4G + 4x CPU", {
    cpuRate: 4,
    latencyMs: 150,
    downloadBps: Math.floor((1.6 * 1024 * 1024) / 8),
  });

  console.log("=== Headless Chromium Cold-Start TTI Report (200 nodes / 298 edges) ===");
  console.log(
    `orthel.wasm : ${(wasmRaw.byteLength / 1024).toFixed(2)} KB raw / ${(wasmGzip.byteLength / 1024).toFixed(2)} KB gzip`,
  );
  console.log("");
  console.log(
    "| Profile | Fetch (ms) | WASM Init (ms) | 1st 200-Node Layout (ms) | Total Cold-Start TTI (ms) |",
  );
  console.log(
    "|---|---:|---:|---:|---:|",
  );
  for (const r of [desktop, fast4g]) {
    console.log(
      `| ${r.label} | ${r.fetchMs.toFixed(2)} | ${r.initMs.toFixed(2)} | ${r.layoutMs.toFixed(2)} | **${r.totalTtiMs.toFixed(2)}** |`,
    );
  }
  console.log("");
  console.log("=== Fast 4G Wire-Transfer Lower Bound Comparison (excluding parse/compile/layout) ===");
  console.log(`orthel.wasm (~${(wasmGzip.byteLength / 1024).toFixed(1)} KB gzip) total TTI : ${fast4g.totalTtiMs.toFixed(2)} ms (fetch + compile + 200-node layout)`);
  console.log(`400 KB gzip class (e.g. ~1.4 MB JS) fetch-only lower bound  : ${fast4g.transfer400kMs.toFixed(2)} ms`);
  console.log(`1.6 MB gzip class (e.g. ~5.4 MB WASM) fetch-only lower bound: ${fast4g.transfer1600kMs.toFixed(2)} ms`);
} finally {
  cdp.close();
  chrome.kill("SIGKILL");
  server.close();
  fs.rmSync(userDataDir, { recursive: true, force: true });
}
