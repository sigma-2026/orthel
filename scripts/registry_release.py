"""Plan an alpha release; publish only the CI-verified archives that are missing."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
import time
import tomllib
from urllib.error import HTTPError
from urllib.parse import quote
from urllib.request import Request, urlopen

PACKAGES = {"cargo": ("orthel-core", "orthel-abi"),
            "npm": ("orthel", "@orthel/elk-compat", "@orthel/react-flow")}
ALPHA = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-alpha\.(0|[1-9]\d*)", re.ASCII)


def alpha_key(version):
    m = ALPHA.fullmatch(version)
    if not m:
        raise ValueError(f"unsupported alpha version: {version}")
    return tuple(map(int, m.groups()))


def read_url(url):
    req = Request(url, headers={"User-Agent": "orthel-release (github.com/sigma-2026/orthel)"})
    try:
        with urlopen(req, timeout=20) as resp:
            return resp.read()
    except HTTPError as e:
        if e.code == 404:
            return None
        raise


def archive_info(folder, registry, name, version):
    if registry == "cargo":
        stem = f"{name}-{version}"
        path = folder / f"{stem}.crate"
        with tarfile.open(path, "r:gz") as t:
            manifest = tomllib.loads(t.extractfile(f"{stem}/Cargo.toml").read().decode())
        meta = manifest["package"]
        if name == "orthel-abi" and manifest["dependencies"]["orthel-core"]["version"] != version:
            raise ValueError("packed ABI depends on a different core version")
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
    else:
        path = folder / f"{name.lstrip('@').replace('/', '-')}-{version}.tgz"
        with tarfile.open(path, "r:gz") as t:
            meta = json.load(t.extractfile("package/package.json"))
        if name != "orthel" and meta["dependencies"]["orthel"] != version:
            raise ValueError(f"packed {name} must depend on orthel exactly at {version}")
        digest = "sha512-" + base64.b64encode(hashlib.sha512(path.read_bytes()).digest()).decode()
    if (meta["name"], meta["version"]) != (name, version):
        raise ValueError(f"wrong name or version inside {path.name}")
    return path, digest


def registry_state(registry, name, version, digest):
    if registry == "cargo":
        # Both crate names use the same crates.io sparse-index prefix.
        body = read_url(f"https://index.crates.io/or/th/{name}")
        entry = next((r for r in map(json.loads, (body or b"").splitlines()) if r["vers"] == version), None)
        if entry is not None and entry["yanked"]:
            raise ValueError(f"{name}@{version} is yanked; review before releasing")
        remote = entry["cksum"] if entry is not None else None
    else:
        body = read_url(f"https://registry.npmjs.org/{quote(name, safe='@')}")
        packument = json.loads(body) if body is not None else {"versions": {}, "dist-tags": {}}
        entry = packument["versions"].get(version)
        remote = entry["dist"]["integrity"] if entry is not None else None
        current = packument["dist-tags"].get("alpha")
        if entry is None and current and alpha_key(current) > alpha_key(version):
            raise ValueError(f"refusing to move {name}@alpha backwards from {current} to {version}")
        if entry is not None and (not current or alpha_key(current) < alpha_key(version)):
            raise ValueError(f"{name}@{version} exists but its alpha tag is {current!r}; reconcile it first")
    if entry is not None and remote != digest:
        raise ValueError(f"immutable version conflict: {name}@{version} has different bytes")
    return entry is not None


def publish(registry, name, archive):
    if registry == "npm":
        subprocess.run(["npm", "publish", str(archive), "--tag", "alpha", "--access", "public",
                        "--ignore-scripts", "--registry", "https://registry.npmjs.org"], check=True)
        return
    # cargo publish repacks the checkout. Verify that Cargo produces the tested bytes
    # with the real index (including the newly published core when packaging the ABI).
    with tempfile.TemporaryDirectory() as target:
        args = ["--registry", "crates-io", "-p", name, "--target-dir", target]
        subprocess.run(["cargo", "package", "--no-verify", *args], check=True)
        if (Path(target) / "package" / archive.name).read_bytes() != archive.read_bytes():
            raise ValueError(f"cargo would upload different bytes for {archive.name}")
        subprocess.run(["cargo", "publish", "--locked", *args], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("plan", *PACKAGES))
    parser.add_argument("archives", type=Path)
    parser.add_argument("--ref", help="full git tag ref (required to publish)")
    args = parser.parse_args()
    version = json.loads(Path("package.json").read_text())["version"]
    alpha_key(version)
    if args.ref is not None or args.mode != "plan":
        if args.ref != f"refs/tags/v{version}":
            parser.error(f"expected refs/tags/v{version}, got {args.ref!r}")
    todo = []
    for registry, names in PACKAGES.items():
        if args.mode not in ("plan", registry):
            continue
        for name in names:
            archive, digest = archive_info(args.archives.resolve(), registry, name, version)
            exists = registry_state(registry, name, version, digest)
            print(f"{name}@{version}: {'already published, checksum matches' if exists else 'ready to publish'}", flush=True)
            if not exists:
                todo.append((registry, name, archive, digest))
    if args.mode == "plan":
        if "GITHUB_OUTPUT" in os.environ:
            with open(os.environ["GITHUB_OUTPUT"], "a") as outputs:
                for registry in PACKAGES:
                    print(f"{registry}={str(any(r == registry for r, *_ in todo)).lower()}", file=outputs)
        return
    for registry, name, archive, digest in todo:
        publish(registry, name, archive)
        # Wait for the exact checksum before publishing any dependents.
        for attempt in range(25):
            if registry_state(registry, name, version, digest):
                break
            if attempt == 24:
                raise RuntimeError(f"{name}@{version} not visible yet; re-run once indexed")
            time.sleep(5)


if __name__ == "__main__":
    main()
