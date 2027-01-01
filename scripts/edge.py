"""Package, install and exercise the exact compiler archives offered on edge."""
import hashlib
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

from promotion import api, check, gh

INTEL_MAC = "x86_64-apple-darwin"
TARGETS = {
    "x86_64-unknown-linux-musl": "ubuntu-latest",
    "aarch64-unknown-linux-musl": "ubuntu-24.04-arm",
    "aarch64-apple-darwin": "macos-15",
    INTEL_MAC: "macos-15-intel",
    "x86_64-pc-windows-msvc": "windows-latest",
}


def archive(target):
    suffix = ".zip" if "windows" in target else ".tar.gz"
    return Path("packages") / f"cpl-{target}{suffix}"


def checksum(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def version(sha):
    package = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    return f"{package}-edge+{sha[:12]}"


def smoke(path, expected):
    """The installed program must work outside the repository, with embedded std."""
    with tempfile.TemporaryDirectory() as tmp:
        shutil.unpack_archive(path, tmp)
        binary = Path(tmp) / ("cpl.exe" if os.name == "nt" else "cpl")

        def run(*args):
            return subprocess.check_output([binary, *args], cwd=tmp, text=True, input="", timeout=30)

        actual = run("--version").strip()
        if actual != f"cpl {expected}":
            raise ValueError(f"expected cpl {expected}, got {actual}")
        for source, answer in [("print(6 * 7)", "42"), ("print([4, 7, 9][1])", "7")]:
            (Path(tmp) / "sample.cp").write_text(source + "\n")
            run("check", "sample.cp")
            result = run("run", "sample.cp").strip()
            if result != answer:
                raise ValueError(f"{source}: expected {answer}, got {result!r}")


def package(target, sha, binary):
    path = archive(target)
    path.parent.mkdir(exist_ok=True)
    fmt = "zip" if path.suffix == ".zip" else "gztar"
    with tempfile.TemporaryDirectory() as tmp:
        shutil.copy2(binary, tmp)
        shutil.make_archive(str(path.parent / f"cpl-{target}"), fmt, tmp)
    smoke(path, version(sha))
    metadata = dict(commit=sha, version=version(sha), file=path.name, sha256=checksum(path))
    path.with_suffix(".json").write_text(json.dumps(metadata) + "\n")


def manifest(sha):
    assets = {}
    paths = []
    for target in TARGETS:
        path = archive(target)
        data = json.loads(path.with_suffix(".json").read_text())
        if data != dict(commit=sha, version=version(sha), file=path.name, sha256=checksum(path)):
            raise ValueError(f"{path}: bytes, version or revision changed after smoke test")
        assets[target] = dict(file=path.name, sha256=data["sha256"], size=path.stat().st_size)
        paths.append(path)
    meta = dict(channel="edge", version=version(sha), commit=sha, assets=assets,
                toolchain=f"edge-{sha}", tags=[f"edge-{sha}"],
                date=datetime.now(timezone.utc).date().isoformat())
    index = Path("packages/latest.json")
    index.write_text(json.dumps(meta, indent=2) + "\n")
    sums = Path("packages/SHA256SUMS")
    sums.write_text("".join(f"{a['sha256']}  {a['file']}\n" for a in assets.values()))
    return [*paths, index, sums]


def compatible(sha, tip):
    """GITHUB_TOKEN cannot tag a commit that restores older workflows."""
    if sha == tip:
        return True
    subprocess.run(["git", "fetch", "--quiet", "--depth=1", "--no-tags", "origin", sha, tip], check=True)
    changed = subprocess.check_output(["git", "diff", "--name-only", sha, tip, "--",
                                       "scripts/edge.py", ".github/workflows", "Cargo.toml"])
    if changed:
        print("Waiting for a compiler built with the current workflows and packaging rules")
        return False
    return True


def select():
    builds = api("actions/workflows/edge.yml/runs?event=push&branch=main&status=success&per_page=10")
    runs = builds["workflow_runs"]
    if not runs:
        print("Waiting for the first verified compiler")
        return
    candidate = max(runs, key=lambda r: r["run_number"])
    sha = candidate["head_sha"]
    if not compatible(sha, os.environ["GITHUB_SHA"]):
        return
    if api(f"compare/{sha}...main")["status"] not in ("ahead", "identical"):
        sys.exit("Compiler build is outside main history")
    reason = check()
    if reason:
        print(f"Promotion held: {reason}")
        return
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"sha={sha}", file=output)
        print(f"run={candidate['id']}", file=output)


def compiler_releases():
    # The REST list can put a newer release on a later page. Ask for only
    # the metadata needed for ordering, without every archive's details.
    owner, name = os.environ["GITHUB_REPOSITORY"].split("/")
    query = """
    query($owner: String!, $name: String!, $endCursor: String) {
      repository(owner: $owner, name: $name) {
        releases(first: 100, after: $endCursor) {
          nodes { tagName publishedAt isDraft databaseId }
          pageInfo { hasNextPage endCursor }
        }
      }
    }
    """
    rows = gh("api", "graphql", "--paginate", "-f", f"query={query}",
              "-f", f"owner={owner}", "-f", f"name={name}",
              "--jq", ".data.repository.releases.nodes[]")
    return [r for r in map(json.loads, rows.splitlines())
            if re.fullmatch(r"edge-[0-9a-f]{40}", r["tagName"])]


def promote(sha, paths):
    # A server error can arrive after GitHub created the draft, accepted some
    # assets or published the tag. Re-read release state before any retry.
    for attempt in range(3):
        try:
            return publish_once(sha, paths)
        except subprocess.CalledProcessError as error:
            if attempt == 2 or not re.search(r"\bHTTP 5\d\d\b", error.stderr or ""):
                raise
            time.sleep(2 ** (attempt + 1))


def publish_once(sha, paths):
    # One publisher at a time. Only a fully uploaded, published prerelease
    # enters the automatic download list. Never move a tag or overwrite assets.
    tag = f"edge-{sha}"
    releases = compiler_releases()
    published = [r for r in releases if not r["isDraft"]]
    if published:
        live = max(published, key=lambda r: r["publishedAt"])["tagName"][5:]
        if live == sha or api(f"compare/{live}...{sha}")["status"] != "ahead":
            print(f"Already published or superseded by {live}")
            return
    # Main may have advanced while the checked archives were downloading.
    if not compatible(sha, api("commits/main")["sha"]):
        return
    draft = next((r for r in releases if r["tagName"] == tag and r["isDraft"]), None)
    if draft:
        current = api(f"releases/{draft['databaseId']}")
        if current["target_commitish"] != sha:
            raise ValueError("existing draft targets a different revision")
        if current["tag_name"] != tag or not current["draft"]:
            raise ValueError("release changed before upload")
        gh("release", "upload", tag, "--clobber", *paths)
    else:
        notes = (f"Tested compiler packages for {sha}. Download the archive for your platform, "
                 "verify its SHA-256 against SHA256SUMS, extract it and place cpl on PATH. "
                 f"Run `cpl --version` to check for `cpl {version(sha)}`.")
        gh("release", "create", tag, "--draft", "--prerelease", "--target", sha,
           "--title", f"CP Lang {version(sha)}", "--notes", notes, *paths)
    reason = check()
    if reason:
        sys.exit(f"Promotion held: {reason}")
    if compatible(sha, api("commits/main")["sha"]):
        print(gh("release", "edit", tag, "--draft=false", "--prerelease"))


def main(args):
    if args == ["matrix"]:
        native = [dict(target=t, runner=r) for t, r in TARGETS.items() if t != INTEL_MAC]
        print(json.dumps({"include": native}))
        return
    sha = os.environ["GITHUB_SHA"]
    if args == ["package"]:
        target = os.environ["TARGET"]
        binary = "cpl.exe" if "windows" in target else "cpl"
        package(target, sha, Path("target") / target / "release" / binary)
    elif args == ["select"]:
        select()
    elif args == ["publish"]:
        if os.environ["GITHUB_REF"] != "refs/heads/main":
            sys.exit("edge requires main")
        sha = os.environ["CPL_COMMIT"]
        promote(sha, manifest(sha))
    elif args == ["verify"]:
        manifest(sha)
    else:
        sys.exit("usage: edge.py matrix|package|verify|select|publish")


if __name__ == "__main__":
    main(sys.argv[1:])
