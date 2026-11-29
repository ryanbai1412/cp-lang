#!/usr/bin/env python3
"""Main's cpl and cpl-next as CI built them at one SHA, so a bisect or compare step builds nothing.

    uv run python scripts/prebuilt.py SHA     # prints the dir; run its ./cpl-next or ./cpl

bin.yml keeps every main push's binaries, with the std each reads, as the artifact bin-<sha> for
14 days. The dir's `cpl-next` and `cpl` run them on that SHA's own std (`--std`, CPL_STD_DIR), from
any checkout. Fails when the SHA has no such artifact: older than 14 days, not on main, or its
build hasn't finished.
"""
import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BINARIES = ("cpl", "cpl-next")
WRAPPERS = {
    "cpl-next": 'exec "$here/bin/cpl-next" "$@" --std "$here/std"\n',
    "cpl": 'CPL_STD_DIR="$here/frozen-std" exec "$here/bin/cpl" "$@"\n',
}


def fetch(sha: str, into: Path) -> Path:
    """`into`/<sha> holding `sha`'s binaries and their wrappers, downloaded once."""
    dest = into / sha[:12]
    if all((dest / w).is_file() for w in WRAPPERS):
        return dest
    runs = subprocess.run(["gh", "run", "list", "--workflow", "bin.yml", "--commit", sha,
                           "--status", "success", "--json", "databaseId", "-q", ".[].databaseId"],
                          cwd=ROOT, capture_output=True, text=True)
    for run in runs.stdout.split():
        got = subprocess.run(["gh", "run", "download", run, "--name", f"bin-{sha}", "--dir", str(dest)],
                             cwd=ROOT, capture_output=True, text=True)
        if got.returncode == 0 and all((dest / "bin" / b).is_file() for b in BINARIES):
            break
    else:
        sys.exit(f"prebuilt: no bin-{sha} artifact (bin.yml keeps each main push's for 14 days)")
    for b in BINARIES:
        (dest / "bin" / b).chmod(0o755)
    for name, line in WRAPPERS.items():
        (dest / name).write_text('#!/bin/sh\nhere=$(dirname "$0")\n' + line)
        (dest / name).chmod(0o755)
    return dest


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("sha")
    ap.add_argument("--dir", type=Path, default=ROOT / "target/prebuilt")
    a = ap.parse_args()
    sha = subprocess.run(["git", "rev-parse", "--verify", f"{a.sha}^{{commit}}"], cwd=ROOT,
                         capture_output=True, text=True).stdout.strip()
    if not sha:
        sys.exit(f"prebuilt: {a.sha} is no commit here (git fetch origin?)")
    print(fetch(sha, a.dir))


if __name__ == "__main__":
    main()
