#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/packages/orthel/wasm"
RAW_WASM="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}/wasm32-unknown-unknown/wasm-release/orthel_wasm.wasm"

SIMD_MODE=false
if [[ "${1:-}" == "--simd" ]]; then
  SIMD_MODE=true
fi

REMAP_FLAGS="--remap-path-prefix=${RUSTUP_HOME:-${HOME}/.rustup}=r --remap-path-prefix=${ROOT_DIR}=. --remap-path-prefix=crates/=. --remap-path-prefix=crates/orthel-core/src/=c/ --remap-path-prefix=crates/orthel-core/src/pipeline/=p/ --remap-path-prefix=${ROOT_DIR}/crates/=. --remap-path-prefix=${ROOT_DIR}/crates/orthel-core/src/=c/ --remap-path-prefix=${ROOT_DIR}/crates/orthel-core/src/pipeline/=p/"
if [[ -n "${HOME:-}" ]]; then
  REMAP_FLAGS="${REMAP_FLAGS} --remap-path-prefix=${HOME}=~"
fi

if [[ "${SIMD_MODE}" == "true" ]]; then
  FINAL_WASM="${OUT_DIR}/orthel-simd.wasm"
  BUILD_RUSTFLAGS="-C target-feature=+simd128 -C llvm-args=-inline-threshold=5 -C link-arg=--gc-sections -C link-arg=--strip-all ${REMAP_FLAGS}"
  echo "[orthel] Building OPTIONAL simd128 orthel-wasm -> ${FINAL_WASM}..."
else
  FINAL_WASM="${OUT_DIR}/orthel.wasm"
  BUILD_RUSTFLAGS="-C llvm-args=-inline-threshold=5 -C link-arg=--gc-sections -C link-arg=--strip-all ${REMAP_FLAGS}"
  echo "[orthel] Building baseline MVP orthel-wasm (profile: wasm-release)..."
fi

mkdir -p "${OUT_DIR}"

RUSTFLAGS="${BUILD_RUSTFLAGS}" cargo build \
  --manifest-path "${ROOT_DIR}/Cargo.toml" \
  -p orthel-wasm \
  --target wasm32-unknown-unknown \
  --profile wasm-release

if command -v wasm-opt >/dev/null 2>&1; then
  COMMON_WASM_OPT_FLAGS=(
    -Oz
    --converge
    --traps-never-happen
    --gufa-optimizing
    --optimize-stack-ir
    --one-caller-inline-max-function-size=10
    --merge-similar-functions
    --reorder-functions
    --reorder-locals
    --low-memory-unused
    --zero-filled-memory
    --enable-bulk-memory
    --enable-nontrapping-float-to-int
    --enable-sign-ext
    --enable-mutable-globals
    --strip-debug
    --strip-producers
    --strip-target-features
  )
  if [[ "${SIMD_MODE}" == "true" ]]; then
    echo "[orthel] Running wasm-opt -Oz --enable-simd..."
    wasm-opt "${COMMON_WASM_OPT_FLAGS[@]}" --enable-simd "${RAW_WASM}" -o "${FINAL_WASM}"
  else
    echo "[orthel] Running wasm-opt -Oz (baseline MVP + bulk-memory, no simd128/ref-types)..."
    wasm-opt "${COMMON_WASM_OPT_FLAGS[@]}" "${RAW_WASM}" -o "${FINAL_WASM}"
  fi
else
  echo "[orthel] wasm-opt not found; copying rustc/LLVM-optimized binary directly."
  cp "${RAW_WASM}" "${FINAL_WASM}"
fi

node "${ROOT_DIR}/benchmarks/scripts/check-wasm-size.mjs" "${FINAL_WASM}"
