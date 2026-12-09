# Roadmap

| Stage | Available evidence / exit criterion |
|---|---|
| Source alpha | Native and WASM builds, bounded DAG refinement, interactive routing, append-only streaming, package smoke tests and an independent regression suite. See the [benchmark methodology](BENCHMARKS.md). |
| Product trial | A consenting host application replays de-identified real edits, checks blocked handles and history resets, and can restore the last good drawing. Record duration, device, browser and failures. |
| Beta decision | Review actual long sessions across target devices; fix material regressions and document the supported graph/port cases and API changes. |
| Stable release | Agree the public API and ABI compatibility policy, support matrix and maintenance process; validate an upgrade and rollback on real consumers. |

Stages describe evidence, not published version numbers. See the [release procedure](RELEASE.md).
