# Clean-Room Engineering Policy

`orthel` is a **100% clean-room, MIT-licensed** orthogonal layered graph layout engine built from scratch in Rust.

Its commercial and open-source trustworthiness depends on **zero legal, architectural, or source-level contamination** from Eclipse ELK, `elkjs`, or any EPL-2.0 / GPL / LGPL / AGPL derivative ports (including `openedges/elk-rs`, `elkrs`, and `merman_elk_layered`).

Every maintainer, contributor, and AI coding assistant working on this repository **MUST** comply with this policy without exception.

---

## 1. Core Mandate

1. **No Porting or Translation**: `orthel` is **not** a port, rewrite-from-source, or translation of Eclipse ELK. Contributors must never read, decompile, copy, or translate source code from Eclipse ELK or any of its derivatives.
2. **Permissive-Only Dependency Surface**: All Rust crates and TypeScript runtime dependencies in this repository must use permissive licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`). Rust dependencies are checked in CI via `deny.toml` (`cargo-deny`); review JS dependency changes separately.
3. **Independent Data Model & Algorithms**: `orthel-core` implements its own independent graph representation, 5-stage layered pipeline, orthogonal channel router, and mental-map stability model derived solely from public academic literature and original engineering.

---

## 2. Permitted vs. Prohibited Reference Sources

### Permitted Sources (Clean)
- **Peer-Reviewed Academic Literature & Textbooks** (mathematical formulations and high-level pseudocode only):
  - Sugiyama, K., Tagawa, S., & Toda, M. (1981). *Methods for Visual Understanding of Hierarchical System Structures*. IEEE Transactions on Systems, Man, and Cybernetics.
  - Eades, P., Lin, X., & Smyth, W. F. (1993). *A Fast and Effective Heuristic for the Feedback Arc Set Problem*. Information Processing Letters.
  - Gansner, E. R., Koutsofios, E., North, S. C., & Vo, K.-P. (1993). *A Technique for Drawing Directed Graphs*. IEEE Transactions on Software Engineering.
  - Misue, K., Eades, P., Lai, W., & Sugiyama, K. (1995). *Layout Adjustment and the Mental Map*. Journal of Visual Languages & Computing.
  - Brandes, U., & Köpf, B. (2001). *Fast and Simple Horizontal Coordinate Assignment*. Graph Drawing (GD 2001).
  - Barth, W., Jünger, M., & Mutzel, P. (2004). *Simple and Efficient Bilayer Cross Counting*. Journal of Graph Algorithms and Applications.
  - Sander, G. (2004). *Orthogonal Edge Routing for Layered Graphs*.
  - Wallinger, Navarro & Kobourov (GD 2026), [*Minimum-Width Drawing of Trees with Sized Vertices*](https://arxiv.org/abs/2607.27445): problem definition and public results. Orthel independently evaluates bounded sibling swaps; no solver or paper implementation is used.
  - Published academic papers describing port-constrained layered drawing concepts (algorithmic concepts only — never their software implementations).
- **Public Standards & Platform Specifications**:
  - WebAssembly Core Specification (W3C)
  - ECMAScript / TypedArray Specifications
  - Rust Standard Library & `alloc` Documentation
- **Original Engineering**: Original data structures, benchmarks, test fixtures, and binary wire protocols authored by `orthel` contributors.

### Prohibited Sources (Tainted — Strictly Forbidden)
Contributors working on `orthel` must **NEVER** consult, copy from, translate, or extract logic, constants, or test fixtures from:
- Eclipse ELK (EPL-2.0 Java codebase)
- `elkjs` (EPL-2.0 transpiled JavaScript codebase)
- `openedges/elk-rs` / `@openedges/elk-layout` / `elk-layout` (EPL-2.0 OR GPL-3.0-or-later)
- `elkrs` / `merman_elk_layered` or any other ELK source-level translation
- `elk-models` or Eclipse GMF test suites (unless independently published under a verified permissive license)
- Any GPL, LGPL, AGPL, or EPL-licensed graph layout library (such as Graphviz `dot` source code or OGDF GPL modules)

---

## 3. Mandatory Rules for AI Coding Assistants (LLMs)

AI-assisted development introduces unique accidental-contamination risks. Any contributor using LLMs (Claude, Gemini, GPT, Copilot, Cursor, etc.) on this repository **MUST** obey these rules:

1. **Zero Tainted Context**: Never paste code, class hierarchies, processor names, option registries, or comments from Eclipse ELK, `elkjs`, or `elk-rs` into an AI prompt.
2. **Never Prompt for Porting**: Never instruct an AI to *"port algorithm X from ELK"*, *"match ELK's exact processor pipeline"*, or *"replicate elkjs behavior line-by-line"*.
3. **Algorithmic Specification First**: Always prompt from first principles using mathematical/academic definitions (e.g., *"Implement a greedy feedback arc set heuristic per Eades et al. 1993 using `Vec` adjacency lists"*).
4. **Human Audit for Memorization**: Before committing AI-generated code, inspect identifiers, comments, magic constants, and file names to verify they do not echo Eclipse ELK Java conventions (e.g., `LGraph`, `LNode`, `ILayoutProcessor`, or upstream Java package namespaces).

---

## 4. Compatibility Layer Boundary (`@orthel/elk-compat`)

`orthel` provides an optional, thin TypeScript adapter package (`packages/elk-compat`) to help web teams migrate from `elkjs` with minimal friction.

To maintain strict clean-room hygiene:
- `packages/elk-compat` lives strictly in the **TypeScript outer shell** — `orthel-core`, `orthel-abi`, and `orthel-wasm` have **zero** knowledge of ELK option names, JSON schemas, or Java reflection APIs.
- `@orthel/elk-compat` maps only the **Top ~15 widely known public user-facing option keys** (such as `elk.direction` and `elk.spacing.nodeNode`) as a functional interface adapter, without bundling any ELK metadata tables, documentation strings, or algorithms.

---

## 5. Enforcement & Contamination Response Protocol

### Preventive Controls
1. **License Gate (`deny.toml`)**: CI runs `cargo-deny check licenses` on every PR. Any transitive dependency with EPL, GPL, LGPL, AGPL, or unapproved licenses fails the build immediately.
2. **PR Attestation**: Every Pull Request must check the Clean-Room Attestation box in `.github/PULL_REQUEST_TEMPLATE.md`.
3. **Zero-Dependency Core**: `orthel-core` and `orthel-abi` maintain zero third-party crate dependencies by default, eliminating transitive license risk.

### Contamination Response (If Taint Is Suspected)
If any file, commit, or PR is suspected of containing code derived from a prohibited source:
1. **Immediate Quarantine**: Freeze or revert the affected PR/commit immediately.
2. **Audit**: Maintainers review the provenance of the code in question.
3. **Clean Re-Implementation**: If contamination cannot be ruled out, purge the code from git history (or revert completely) and have an untainted contributor re-implement the feature solely from an abstract written specification.

---

## 6. Contributor Attestation

By submitting a Pull Request to `orthel`, you certify that:
1. Your contribution is your original work (or derived solely from Permitted Sources listed in Section 2).
2. You have not copied, translated, or referenced source code from Eclipse ELK, `elkjs`, `elk-rs`, or any EPL/GPL-licensed layout engine to produce this contribution.
3. You agree to license your contribution under the **MIT** license of this project.
