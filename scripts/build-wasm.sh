#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${ROOT_DIR}/packages/orthel/wasm"
RAW_WASM="${ROOT_DIR}/target/wasm32-unknown-unknown/wasm-release/orthel_wasm.wasm"

SIMD_MODE=false
if [[ "${1:-}" == "--simd" ]]; then
  SIMD_MODE=true
fi

if [[ "${SIMD_MODE}" == "true" ]]; then
  FINAL_WASM="${OUT_DIR}/orthel-simd.wasm"
  BUILD_RUSTFLAGS="-C target-feature=+simd128"
  echo "[orthel] Building OPTIONAL simd128 orthel-wasm -> ${FINAL_WASM}..."
else
  FINAL_WASM="${OUT_DIR}/orthel.wasm"
  BUILD_RUSTFLAGS=""
  echo "[orthel] Building baseline MVP orthel-wasm (profile: wasm-release)..."
fi

mkdir -p "${OUT_DIR}"

RUSTFLAGS="${BUILD_RUSTFLAGS}" cargo build \
  --manifest-path "${ROOT_DIR}/Cargo.toml" \
  -p orthel-wasm \
  --target wasm32-unknown-unknown \
  --profile wasm-release

if command -v wasm-opt >/dev/null 2>&1; then
  if [[ "${SIMD_MODE}" == "true" ]]; then
    echo "[orthel] Running wasm-opt -Oz --enable-simd --strip-debug --strip-producers..."
    wasm-opt -Oz --enable-simd --strip-debug --strip-producers "${RAW_WASM}" -o "${FINAL_WASM}"
  else
    echo "[orthel] Running wasm-opt -Oz --strip-debug --strip-producers..."
    wasm-opt -Oz --strip-debug --strip-producers "${RAW_WASM}" -o "${FINAL_WASM}"
  fi
else
  echo "[orthel] wasm-opt not found; copying rustc/LLVM-optimized binary directly."
  cp "${RAW_WASM}" "${FINAL_WASM}"
fi

node "${ROOT_DIR}/benchmarks/scripts/check-wasm-size.mjs" "${FINAL_WASM}"
