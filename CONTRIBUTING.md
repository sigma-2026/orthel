# Contributing to `orthel`

Thank you for your interest in contributing to `orthel`! Before writing code or opening a Pull Request, please read our **[Clean-Room Engineering Policy](./CLEAN_ROOM.md)** in full.

## 1. Non-Negotiable Principles

1. **100% Clean-Room**: Never copy, translate, or consult source code from Eclipse ELK, `elkjs`, `openedges/elk-rs`, `elkrs`, `merman_elk_layered`, or any EPL/GPL-licensed layout library.
2. **Sub-100KB WASM Discipline**: Every PR touching `crates/` must keep the compiled `orthel.wasm` artifact under **100 KB uncompressed** and **40 KB gzipped**. Avoid adding crates to `orthel-core` or `orthel-abi`.
3. **Permissive Dependencies Only**: Only `MIT`, `Apache-2.0`, `BSD-*`, `ISC`, `Zlib`, or `Unicode-3.0` dependencies are permitted (enforced by `cargo-deny`).

## 2. Local Development Setup

### Prerequisites
- Rust stable toolchain with `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- Optional: `wasm-opt` (from Binaryen) for `-Oz` post-optimization
- Optional: `cargo-deny` (`cargo install cargo-deny`) for license verification
- Node.js 20+ and `pnpm` 8+

### Common Commands
```bash
# Run Rust unit & integration tests
cargo test --workspace

# Check no_std compatibility for core and ABI crates
cargo check -p orthel-core --no-default-features
cargo check -p orthel-abi --no-default-features

# Lint & format
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings

# Build WASM and verify the < 100 KB size budget
./scripts/build-wasm.sh

# Run TypeScript codec & package tests
pnpm test
```

## 3. Pull Request Checklist

- [ ] I have read and followed [`CLEAN_ROOM.md`](./CLEAN_ROOM.md) (no EPL/GPL source reference or AI-assisted porting).
- [ ] All Rust and TypeScript tests pass locally.
- [ ] `orthel.wasm` remains under the 100 KB uncompressed / 40 KB gzipped budget.
- [ ] Any new layout feature includes geometric invariant tests (non-overlapping nodes, strictly orthogonal segments, deterministic output).

## 4. Dual Licensing

All contributions are dual-licensed under **MIT OR Apache-2.0**, at the user's option.
