#!/usr/bin/env node
/**
 * Automated WASM Bundle Size Budget Gate for `orthel`.
 *
 * Enforces the core web-first invariant:
 * - Uncompressed `.wasm` <= 160 KB (163,840 bytes)
 * - Gzipped `.wasm`      <=  70 KB ( 71,680 bytes)
 */

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const MAX_RAW_BYTES = 160 * 1024;
const MAX_GZIP_BYTES = 70 * 1024;

const wasmPath =
  process.argv[2] ??
  path.resolve(process.cwd(), "packages/orthel/wasm/orthel.wasm");

if (!fs.existsSync(wasmPath)) {
  console.error(`[size-gate] WASM artifact not found: ${wasmPath}`);
  console.error("Run `bash scripts/build-wasm.sh` first.");
  process.exit(1);
}

const raw = fs.readFileSync(wasmPath);
const gzipped = zlib.gzipSync(raw, { level: 9 });

const rawKb = (raw.byteLength / 1024).toFixed(2);
const gzipKb = (gzipped.byteLength / 1024).toFixed(2);

console.log(`[size-gate] Artifact : ${wasmPath}`);
console.log(`[size-gate] Raw size : ${raw.byteLength} bytes (${rawKb} KB) [budget: <= 160.00 KB]`);
console.log(`[size-gate] Gzip size: ${gzipped.byteLength} bytes (${gzipKb} KB) [budget: <= 70.00 KB]`);

let failed = false;
if (raw.byteLength > MAX_RAW_BYTES) {
  console.error(`[size-gate] FAIL: Raw WASM exceeds 160 KB budget by ${raw.byteLength - MAX_RAW_BYTES} bytes.`);
  failed = true;
}
if (gzipped.byteLength > MAX_GZIP_BYTES) {
  console.error(`[size-gate] FAIL: Gzipped WASM exceeds 70 KB budget by ${gzipped.byteLength - MAX_GZIP_BYTES} bytes.`);
  failed = true;
}

if (failed) {
  process.exit(1);
}

console.log("[size-gate] PASS: Sub-70KB gzipped WASM budget satisfied.");
