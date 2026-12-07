#!/usr/bin/env node
/**
 * Automated Clean-Room Hygiene Gate for `orthel`.
 *
 * Enforces CLEAN_ROOM.md boundaries:
 * 1. Zero prohibited upstream identifiers or Java/ELK namespaces inside `crates/`.
 * 2. Zero `elk.` option strings outside `packages/elk-compat/` and docs/policies.
 * 3. Zero third-party dependencies in `crates/orthel-core/Cargo.toml` and `crates/orthel-abi/Cargo.toml`.
 */

import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();

const PROHIBITED_CORE_PATTERNS = [
  { regex: /\bLGraph\b/, label: "Eclipse ELK Java type `LGraph`" },
  { regex: /\bLNode\b/, label: "Eclipse ELK Java type `LNode`" },
  { regex: /\bLEdge\b/, label: "Eclipse ELK Java type `LEdge`" },
  { regex: /\bLPort\b/, label: "Eclipse ELK Java type `LPort`" },
  { regex: /\bILayoutProcessor\b/, label: "Eclipse ELK Java interface `ILayoutProcessor`" },
  { regex: /\bLayeredOptions\b/, label: "Eclipse ELK Java class `LayeredOptions`" },
  { regex: /org\.eclipse\.elk/i, label: "Eclipse ELK Java package namespace" },
  { regex: /\belk\.[a-z]/, label: "ELK option key leaked into Rust core/ABI/WASM" },
  { regex: /\bmerman_elk_layered\b/, label: "Prohibited reference `merman_elk_layered`" },
  { regex: /\belk-rs\b/, label: "Prohibited reference `elk-rs`" },
];

function walkFiles(dir, exts, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "target" || entry.name === "node_modules" || entry.name.startsWith(".")) {
      continue;
    }
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(full, exts, out);
    } else if (exts.some((ext) => entry.name.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

const violations = [];

// 1. Scan all Rust crates for prohibited upstream patterns
const rustFiles = walkFiles(path.join(ROOT, "crates"), [".rs"]);
for (const file of rustFiles) {
  const rel = path.relative(ROOT, file);
  const lines = fs.readFileSync(file, "utf8").split("\n");
  lines.forEach((line, idx) => {
    for (const rule of PROHIBITED_CORE_PATTERNS) {
      if (rule.regex.test(line)) {
        violations.push(`${rel}:${idx + 1} — ${rule.label}`);
      }
    }
  });
}

// 2. Verify packages/orthel and packages/react-flow do not leak ELK option strings
for (const pkg of ["packages/orthel/src", "packages/react-flow/src"]) {
  const tsFiles = walkFiles(path.join(ROOT, pkg), [".ts"]);
  for (const file of tsFiles) {
    const rel = path.relative(ROOT, file);
    const content = fs.readFileSync(file, "utf8");
    if (/\belk\.[a-z]/.test(content)) {
      violations.push(`${rel} — ELK option string leaked outside packages/elk-compat`);
    }
  }
}

// 3. Verify zero third-party dependencies in orthel-core and orthel-abi Cargo.toml
for (const crate of ["crates/orthel-core/Cargo.toml", "crates/orthel-abi/Cargo.toml"]) {
  const content = fs.readFileSync(path.join(ROOT, crate), "utf8");
  const depSection = content.split("[dependencies]")[1]?.split("[")[0] ?? "";
  const depLines = depSection
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("#"));
  for (const line of depLines) {
    if (!line.startsWith("orthel-core")) {
      violations.push(`${crate} — unexpected third-party dependency: ${line}`);
    }
  }
}

if (violations.length > 0) {
  console.error("[clean-room] FAIL: Violations detected:");
  for (const v of violations) {
    console.error(`  - ${v}`);
  }
  process.exit(1);
}

console.log(
  `[clean-room] PASS: Scanned ${rustFiles.length} Rust files + core TS packages with zero violations.`,
);
