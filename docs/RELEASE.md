# Source alpha, packaging and rollout

A GitHub checkout, a playground deployment and a registry publication are separate releases. A source alpha can be evaluated without npm credentials, a token or an existing orthel package.

## Rehearse the packages

Start in the engine checkout with the tools in the [README](../README.md).

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm build:wasm:simd
bash scripts/check-packages.sh
```

The check installs all three npm tarballs into an empty offline consumer, loads both WASM variants, runs the layout API and both adapters, and builds a separate Rust consumer against both unpacked native crates and lays out a decoded graph. It compares the license text inside all five archives with the project license.

To keep npm archives for a pilot, run the following from the engine root, then install **all three** into an application. The adapters' workspace references become exact registry versions when packed.

```sh
ARTIFACTS="$(mktemp -d)"
for p in orthel elk-compat react-flow; do
  (cd "packages/$p" && pnpm pack --pack-destination "$ARTIFACTS")
done
# From the consumer project in the same shell:
# npm install "$ARTIFACTS"/*.tgz
```

With Vite, use `import wasmUrl from "orthel/wasm?url"` and pass `fetch(wasmUrl)` to `initOrthel`. In Node, `await initOrthel()` loads the bundled binary. Native Rust consumers can start with a path dependency on `crates/orthel-core`.

## Maintainer sequence

1. Run CI on the exact engine commit; review licenses, staged files and Git history with a redacting secret scanner. Only publish original fixtures approved for redistribution. A negative scan is not a guarantee.
2. Set the full engine SHA in the independent harness' `ORTHEL_REVISION` and verify the pair from fresh sibling clones. Preserve the two SHAs and WASM digest with results. The two repositories have independent Git histories.
3. For the playground, select **Settings → Pages → Source: GitHub Actions** and run the Pages workflow. A private trial can serve `dist-site/` locally.
4. For an intentional registry alpha, verify ownership of each package name/scope, review crate/npm versions and changelog, then create the matching `v<version>` tag. Tags do **not** publish by themselves. Run **Registry release (manual)** on that tag. It defaults to verification only. Publishing requires the explicit publish input, a matching alpha tag, and registry credentials in the `registry-release` environment. Configure required reviewers there. npm uses the `alpha` dist-tag. A partial registry publication must be reconciled with the registries before retrying; versions cannot simply be overwritten.

## Production trial

| Observe | Collect locally | Fallback |
|---|---|---|
| Detached handle / empty path | Engine and browser versions, dimensions, handle side, whether the port was physically blocked | Keep the last good positions; suppress an illegal line and retry on measurement changes. |
| Unexpected movement or stale response | Edit type, document ID replaced by a local identifier, pinned coordinate deltas, reset/cancellation | Reset the session on document switch; reject stale Worker results. |
| Input stalls or memory growth | Route/commit P95, long tasks, duration, memory after warm-up; separate full layout from drag | Move full layout to a Worker; keep the previous layout engine behind a host flag. |

Start on one host and one opt-in document class. Include long edit sessions, reconnects and document switches on the browsers and devices you actually support. The independent sample traffic is synthetic. Cross-browser smoke tests exercise a narrow path; they do not establish a Safari/mobile performance guarantee. Do not send customer traces to CI or to a visual scoring provider.
