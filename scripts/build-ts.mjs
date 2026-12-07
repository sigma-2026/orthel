#!/usr/bin/env node
// TypeScript ESM + `.d.ts` build & typecheck script for workspace packages.
// Prefers local `./node_modules/.bin/tsc` (or global `tsc`) to emit full `.js` +
// `.d.ts` + sourcemaps, and falls back to Node 22 `stripTypeScriptTypes` only when
// `--require-tsc` is not set.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import module from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const PACKAGES = ["packages/orthel", "packages/elk-compat", "packages/react-flow"];
const args = new Set(process.argv.slice(2));
const CHECK_ONLY = args.has("--check");
const REQUIRE_TSC = args.has("--require-tsc") || CHECK_ONLY;

function resolveTsc() {
  const localBin = path.join(
    ROOT,
    "node_modules",
    ".bin",
    process.platform === "win32" ? "tsc.cmd" : "tsc",
  );
  if (fs.existsSync(localBin)) return localBin;
  const globalCheck = spawnSync("tsc", ["--version"], { stdio: "ignore" });
  if (globalCheck.status === 0) return "tsc";
  return null;
}

function walkTs(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkTs(full, out);
    } else if (entry.name.endsWith(".ts") && !entry.name.endsWith(".d.ts")) {
      out.push(full);
    }
  }
  return out;
}

const tscBin = resolveTsc();

if (tscBin) {
  console.log(
    CHECK_ONLY
      ? `[build-ts] Typechecking all packages via ${tscBin}...`
      : `[build-ts] Compiling ESM + .d.ts declarations via ${tscBin}...`,
  );
  for (const pkg of PACKAGES) {
    const pkgDir = path.join(ROOT, pkg);
    const tscArgs = ["-p", path.join(pkgDir, "tsconfig.json")];
    if (CHECK_ONLY) tscArgs.push("--noEmit");
    const res = spawnSync(tscBin, tscArgs, { stdio: "inherit" });
    if (res.status !== 0) {
      process.exit(res.status ?? 1);
    }
  }
  console.log(
    CHECK_ONLY
      ? "[build-ts] PASS: All TypeScript packages passed strict typecheck."
      : "[build-ts] PASS: All TypeScript packages compiled (.js + .d.ts) via tsc.",
  );
  process.exit(0);
}

if (REQUIRE_TSC) {
  console.error("[build-ts] FAIL: tsc not found. Run `pnpm install` to install TypeScript.");
  process.exit(1);
}

console.log("[build-ts] tsc not found; emitting ESM via Node 22 stripTypeScriptTypes (no .d.ts)...");
for (const pkg of PACKAGES) {
  const srcDir = path.join(ROOT, pkg, "src");
  const distDir = path.join(ROOT, pkg, "dist");
  fs.rmSync(distDir, { recursive: true, force: true });
  fs.mkdirSync(distDir, { recursive: true });

  const files = walkTs(srcDir);
  for (const srcFile of files) {
    const rel = path.relative(srcDir, srcFile);
    const outJs = path.join(distDir, rel.replace(/\.ts$/, ".js"));
    fs.mkdirSync(path.dirname(outJs), { recursive: true });
    const rawTs = fs.readFileSync(srcFile, "utf8");
    const stripped = module.stripTypeScriptTypes(rawTs, { mode: "transform" });
    fs.writeFileSync(outJs, stripped, "utf8");
  }
  console.log(`[build-ts] Emitted ${files.length} ESM modules -> ${pkg}/dist/`);
}
console.log("[build-ts] PASS: All packages built cleanly.");
