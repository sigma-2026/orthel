#!/usr/bin/env bash
# Run after building BOTH wasm variants and the TypeScript SDKs. No publication.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/tarballs" "$tmp/consumer"
for pkg in orthel elk-compat react-flow; do
  (cd "packages/$pkg" && pnpm pack --pack-destination "$tmp/tarballs")
done
cd "$tmp/consumer"
echo '{"private":true,"type":"module"}' > package.json
npm install --cache "$tmp/npm-cache" --offline --ignore-scripts --no-audit --no-fund --package-lock=false "$tmp"/tarballs/*.tgz
for pkg in orthel @orthel/react-flow @orthel/elk-compat; do
  cmp "$root/LICENSE" "node_modules/$pkg/LICENSE"
  test -s "node_modules/$pkg/dist/index.d.ts"
done
cat > smoke.mjs <<'JS'
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { initOrthel } from 'orthel';
import { FlowLayoutSession } from '@orthel/react-flow';
import { layoutElkCompat } from '@orthel/elk-compat';
import 'orthel/worker';
const graph = {nodes: [{id: 0, width: 80, height: 36}, {id: 1, width: 80, height: 36}],
  edges: [{id: 9, sourceNode: 0, targetNode: 1}]};
for (const path of ['orthel/wasm', 'orthel/wasm-simd']) {
  const engine = await initOrthel(await readFile(new URL(import.meta.resolve(path))));
  const {nodes, edges} = engine.layout(graph);
  assert.equal(nodes.length, 2);
  assert.ok(edges[0].points.length >= 2);
}
const engine = await initOrthel();
const flow = new FlowLayoutSession(engine).layout([{id:'a',position:{x:0,y:0},width:80,height:36}], []);
assert.equal(flow.nodes[0].id, 'a');
assert.equal(layoutElkCompat(engine, {id:'root', children:[{id:'a',width:80,height:36}]}).children[0].id, 'a');
JS
node smoke.mjs
cd "$root"
cargo package --offline --no-verify --allow-dirty -p orthel-core -p orthel-abi --target-dir "$tmp/cargo"
for crate in orthel-core orthel-abi; do
  tar -xzf "$tmp/cargo/package/$crate"-*.crate -C "$tmp"
  cmp LICENSE "$tmp/$crate"-*/LICENSE
done
# Verify the actual normalized crates with a fresh consumer. The registry does not
# need a previously published orthel-core to resolve the ABI's dependency.
version=$(node -p "require('./package.json').version")
mkdir -p "$tmp/native/src"
cat > "$tmp/native/Cargo.toml" <<TOML
[package]
name = "native-smoke"
version = "0.0.0"
edition = "2021"
[dependencies]
orthel-core = { path = "../orthel-core-$version" }
orthel-abi = { path = "../orthel-abi-$version" }
[patch.crates-io]
orthel-core = { path = "../orthel-core-$version" }
TOML
cat > "$tmp/native/src/main.rs" <<'RS'
use orthel_core::{layout, Edge, Graph, LayoutOptions, Node};
fn main() {
    let g = Graph { nodes: vec![Node::new(0, 80., 36.), Node::new(1, 80., 36.)],
                    edges: vec![Edge::new(0, 0, 1)], ..Graph::default() };
    let wire = orthel_abi::encode_request(&g, &LayoutOptions::default());
    let (input, opts) = orthel_abi::decode_request(&wire).unwrap();
    assert!(layout(&input, &opts).unwrap().edges[0].points.len() >= 2);
}
RS
cargo run --offline --manifest-path "$tmp/native/Cargo.toml"
if [[ -n "${RELEASE_ARCHIVES:-}" ]]; then
  mkdir -p "$RELEASE_ARCHIVES"
  cp "$tmp"/tarballs/*.tgz "$tmp"/cargo/package/*.crate "$RELEASE_ARCHIVES/"
fi
echo 'PASS: three npm tarballs and two native Rust archives installed and exercised; five MIT notices match.'
