## Summary

<!-- Briefly describe what this PR changes and why. -->

## Mandatory Clean-Room Attestation (`CLEAN_ROOM.md`)

- [ ] I confirm this contribution is my original work (or derived solely from permitted public academic literature listed in `CLEAN_ROOM.md`).
- [ ] I did **NOT** read, copy, translate, or reference source code from Eclipse ELK, `elkjs`, `openedges/elk-rs`, `elkrs`, `merman_elk_layered`, or any EPL/GPL/LGPL/AGPL layout engine.
- [ ] If an AI coding assistant was used, no prohibited source code, processor names, or option tables were provided in prompts, and the generated code was audited for accidental memorization.
- [ ] I license this contribution under **MIT OR Apache-2.0**.

## Engineering Verification

- [ ] `cargo test --workspace` passes
- [ ] `cargo check -p orthel-core --no-default-features` passes
- [ ] `orthel.wasm` stays under **100 KB uncompressed** and **40 KB gzipped** (`bash scripts/build-wasm.sh`)
- [ ] Geometric invariants verified (no node overlaps, strictly 90-degree orthogonal segments)
