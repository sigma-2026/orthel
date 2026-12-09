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

To keep the tested archives for a pilot, use the following in place of the last command. Install **all three npm packages** into an application; the adapters' workspace references become exact registry versions when packed.

```sh
ARTIFACTS="$(mktemp -d)"
RELEASE_ARCHIVES="$ARTIFACTS" bash scripts/check-packages.sh
# Optional: check public registry state without uploading (Python 3.11+).
python3 scripts/registry_release.py plan "$ARTIFACTS"
# From the consumer project in the same shell:
# npm install "$ARTIFACTS"/*.tgz
```

With Vite, use `import wasmUrl from "orthel/wasm?url"` and pass `fetch(wasmUrl)` to `initOrthel`. In Node, `await initOrthel()` loads the bundled binary. Native Rust consumers can start with a path dependency on `crates/orthel-core`.

## Maintainer sequence

1. Run CI on the exact engine commit; review licenses, staged files and Git history with a redacting secret scanner. Only publish original fixtures approved for redistribution. A negative scan is not a guarantee.
2. Set the full engine SHA in the independent harness' `ORTHEL_REVISION` and verify the pair from fresh sibling clones. Preserve the two SHAs and WASM digest with results. The two repositories have independent Git histories.
3. For the playground, select **Settings → Pages → Source: GitHub Actions** and run the Pages workflow. A private trial can serve `dist-site/` locally.
4. For a registry alpha, review the version and changelog, then follow the tag procedure below.

## Registry alpha releases

| Trigger in the engine repository | Result |
|---|---|
| Pull request or push to `main` | CI checks the source and packages. No registry upload. |
| Actions → **Registry alpha release** → **Run workflow**, leave **publish** unchecked | CI keeps the five consumer-tested archives for 30 days and compares them with the public registries. No publish credentials or tag needed. |
| Push a tag such as `v0.1.0-alpha.0` | After CI, the tag and all five archive manifests must agree. The protected publish job sends only missing versions. |
| Manual run with **publish** checked | Same release rules; requires the matching tag. Branches, stable versions and other prerelease channels cannot publish. |

The publish order is `orthel-core` → `orthel-abi` on crates.io, then `orthel` → `@orthel/elk-compat` → `@orthel/react-flow` on npm. The workflow passes the checked tarballs to npm with `--tag alpha`; it does not promote an alpha to `latest`. Cargo repacks on publish, so the job compares its output to the tested crate **before** upload. It waits for the registry checksum before publishing dependents. The WASM wrapper ships inside the SDK. Neither the Bench harness nor the workspace root is a public package.

**One-time setup, before pushing a release tag:**

1. Create the GitHub Actions environment **`registry-release`** in the engine repository. Set required reviewers and restrict deployments to alpha tags. Protect creation, update and deletion of release tags with a repository tag ruleset. Confirm who can create `orthel`, the two packages in the npm `@orthel` scope, and the two crate names. A public 404 does not reserve a name.
2. For the first publication of new names, set the environment variable (Actions **variable**, not a shell export) `REGISTRY_BOOTSTRAP=true`. Set the environment **secrets** `CARGO_REGISTRY_TOKEN` (first-publish rights for both crates) and `NPM_TOKEN` (short-lived granular write access for the names/scope, with bypass 2FA for unattended publishing). Enter these directly in GitHub Settings. A crates.io trusted publisher needs an existing crate. npm configures trust in each package's settings.
3. Rehearse the release on the intended commit with **publish** unchecked. When its plan and the retained archives are approved, push the matching version tag to the engine repository. That tag authorizes the real release after any required environment review.
4. After the first release, configure [npm trusted publishing](https://docs.npmjs.com/trusted-publishers/) on **each** npm package (enable **Allow npm publish**; dist-tag management is not needed) and the [crates.io trusted publisher](https://github.com/rust-lang/crates-io-auth-action) on **each** crate. For both, set owner `sigma-2026`, repository `orthel`, workflow filename `release.yml`, environment `registry-release`. Remove the bootstrap variable and both secrets, and revoke the two tokens at their registries. Later releases use short-lived GitHub OIDC credentials on a GitHub-hosted runner.

**If a release stops:** Use **Re-run failed jobs** on the original run to reuse its verified archives. An already published version is skipped only if its checksum matches. A mismatch, a yanked crate, or an attempt to move npm's `alpha` tag backwards stops the release. If indexing has not caught up, wait and retry. For different bytes, review the cause and cut a new version; do not move the old Git tag.

## Production trial

| Observe | Collect locally | Fallback |
|---|---|---|
| Detached handle / empty path | Engine and browser versions, dimensions, handle side, whether the port was physically blocked | Keep the last good positions; suppress an illegal line and retry on measurement changes. |
| Unexpected movement or stale response | Edit type, document ID replaced by a local identifier, pinned coordinate deltas, reset/cancellation | Reset the session on document switch; reject stale Worker results. |
| Input stalls or memory growth | Route/commit P95, long tasks, duration, memory after warm-up; separate full layout from drag | Move full layout to a Worker; keep the previous layout engine behind a host flag. |

Start on one host and one opt-in document class. Include long edit sessions, reconnects and document switches on the browsers and devices you actually support. The independent sample traffic is synthetic. Cross-browser smoke tests exercise a narrow path; they do not establish a Safari/mobile performance guarantee. Do not send customer traces to CI or to a visual scoring provider.
