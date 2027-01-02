"""Select only the packages whose release tags point to the checked-out commit."""
import json
import os
import subprocess
import tomllib
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

# Keep a stable dependency order for readability; Cargo also topologically sorts.
CRATES = ("stata-syntax", "stata-lint", "stata-fmt", "stata-lint-cli")


def select_packages(paths, manifest, packages, sha, tag_sha, published):
    if not isinstance(paths, list) or not paths or len(set(paths)) != len(paths):
        raise ValueError("Expected nonempty, unique release paths")
    if set(paths) - {f"crates/{name}" for name in CRATES}:
        raise ValueError(f"Unexpected release paths: {paths}")

    selected = []
    # Verify all intended tags before any registry authentication or publishing.
    for name in CRATES:
        path = f"crates/{name}"
        if path not in paths:
            continue
        version = packages[path]["version"]
        if packages[path]["name"] != name or manifest[path] != version:
            raise ValueError(f"Inconsistent package metadata for {path}")
        tag = f"{name}-v{version}"
        if tag_sha(tag) != sha:
            raise ValueError(f"Release tag {tag} does not identify {sha}")
        state = published(name, version)
        if state == "missing":
            selected.append(name)
        elif state == "published":
            print(f"{name}@{version} already exists; skipping")
        else:
            raise ValueError(f"{name}@{version} is not publishable: {state}")
    return selected


def registry_state(name, version):
    request = Request(
        f"https://crates.io/api/v1/crates/{name}/{version}",
        headers={"User-Agent": "aidea-labs/stata-linter release planning"},
    )
    try:
        with urlopen(request, timeout=30) as response:
            record = json.load(response)["version"]
    except HTTPError as exc:
        if exc.code == 404:
            return "missing"
        raise
    if record["num"] != version:
        raise ValueError(f"Registry responded with an unexpected version for {name}")
    return "yanked" if record["yanked"] else "published"


def main():
    sha = os.environ["RELEASE_SHA"]
    if not sha or subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != sha:
        raise ValueError("Checkout does not match Release Please's released commit")
    paths = json.loads(os.environ["RELEASE_PATHS"])
    manifest = json.loads(Path(".release-please-manifest.json").read_text())
    packages = {
        f"crates/{name}": tomllib.loads(Path(f"crates/{name}/Cargo.toml").read_text())["package"]
        for name in CRATES
    }

    def tag_sha(tag):
        return subprocess.check_output(
            ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/commits/{tag}", "--jq", ".sha"],
            text=True,
        ).strip()

    selected = select_packages(paths, manifest, packages, sha, tag_sha, registry_state)
    print(f"Packages to publish: {selected}")
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"packages={json.dumps(selected)}", file=output)


if __name__ == "__main__":
    main()
