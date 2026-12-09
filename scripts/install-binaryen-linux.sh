#!/usr/bin/env bash
# Reproduce the release optimizer on GitHub's Ubuntu x86_64 runner.
set -euo pipefail
test "$(uname -sm)" = "Linux x86_64"
dest="$(mktemp -d)"
archive="$dest/binaryen.tgz"
version=version_134.a
curl --proto '=https' --fail --location --retry 3 \
  "https://github.com/WebAssembly/binaryen/releases/download/$version/binaryen-$version-x86_64-linux.tar.gz" -o "$archive"
echo "1d36402f83ccef82f7d53ed5cc4a1f55b73b4e9e141e469397cdcdc33d46f6dd  $archive" | sha256sum --check --status
tar -xzf "$archive" -C "$dest" --strip-components=1
"$dest/bin/wasm-opt" --version
echo "$dest/bin" >> "${GITHUB_PATH:?run inside GitHub Actions}"
