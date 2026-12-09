#!/usr/bin/env node
/**
 * Build a self-contained static Playground site in `dist-site/` suitable for
 * GitHub Pages (including subpath hosting like `/orthel/`) or any static host.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(ROOT, "dist-site");
const VENDOR = path.join(OUT, "vendor");

function copyDir(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const srcPath = path.join(src, entry.name);
    const dstPath = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDir(srcPath, dstPath);
    } else if (entry.isFile()) {
      fs.copyFileSync(srcPath, dstPath);
    }
  }
}

const wasmSrc = path.join(ROOT, "packages/orthel/wasm/orthel.wasm");
if (!fs.existsSync(wasmSrc)) {
  console.error("[build-site] Missing packages/orthel/wasm/orthel.wasm. Run `pnpm run build` first.");
  process.exit(1);
}

fs.rmSync(OUT, { recursive: true, force: true });
copyDir(path.join(ROOT, "playground"), OUT);

copyDir(path.join(ROOT, "packages/orthel/dist"), path.join(VENDOR, "orthel"));
copyDir(path.join(ROOT, "packages/elk-compat/dist"), path.join(VENDOR, "elk-compat"));
copyDir(path.join(ROOT, "packages/react-flow/dist"), path.join(VENDOR, "react-flow"));
fs.copyFileSync(wasmSrc, path.join(VENDOR, "orthel.wasm"));

// Field notes reuse the measured documentation figures instead of maintaining second copies.
const figures = ["dag-before-after.svg", "bends-default-before-after.svg", "bends-free-before-after.svg"];
fs.mkdirSync(path.join(OUT, "figures"), { recursive: true });
for (const name of figures) {
  fs.copyFileSync(path.join(ROOT, "docs", name), path.join(OUT, "figures", name));
}

// Rewrite importmap in dist-site/index.html to point to local ./vendor/ bundles
const indexPath = path.join(OUT, "index.html");
let html = fs.readFileSync(indexPath, "utf8");
html = html.replaceAll("../docs/dag-before-after.svg", "./figures/dag-before-after.svg")
  .replaceAll("../packages/orthel/dist/index.js", "./vendor/orthel/index.js")
  .replaceAll("../packages/elk-compat/dist/index.js", "./vendor/elk-compat/index.js")
  .replaceAll("../packages/react-flow/dist/index.js", "./vendor/react-flow/index.js");
fs.writeFileSync(indexPath, html, "utf8");

// Rewrite WASM fetch path in dist-site/app.js to local ./vendor/orthel.wasm
const appPath = path.join(OUT, "app.js");
let appJs = fs.readFileSync(appPath, "utf8");
appJs = appJs.replaceAll("../packages/orthel/wasm/orthel.wasm", "./vendor/orthel.wasm");
fs.writeFileSync(appPath, appJs, "utf8");

// Disable Jekyll processing on GitHub Pages
fs.writeFileSync(path.join(OUT, ".nojekyll"), "", "utf8");

console.log(`[build-site] Built standalone Playground site -> ${OUT}`);
