#!/usr/bin/env python3
"""debt-ratchet.py as of HEAD, not the working tree: what pre-push holds a push to.

    uv run python scripts/ratchet_at_head.py --check     # any debt-ratchet.py arguments

A clean tree runs in place. With uncommitted or untracked files, it runs in a worktree of HEAD
kept under the git dir (its own cargo target dir, built once), so an edit that was never committed
can't pass, or fail, the commit that is pushed (lane I lost 40 min to that, 22:00-24:00 survey).
The programs run's lists (target/cpl-next/*) are evidence, not source, and go along with their
mtimes: debt-ratchet.py reads them only when newer than HEAD and the committed list.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def git(*args: str, cwd: Path = ROOT) -> str:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=True).stdout.strip()


def dirty(root: Path) -> list[str]:
    """Tracked changes and untracked, unignored files: what HEAD doesn't hold."""
    return [l for l in git("status", "--porcelain", cwd=root).splitlines() if l.strip()]


def head_tree(root: Path) -> Path:
    """A worktree of `root`'s HEAD under its git dir, with the programs run's lists copied in."""
    common = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=root))
    wt = common / "cpl-ratchet-head"
    head = git("rev-parse", "HEAD", cwd=root)
    if (wt / ".git").exists():
        git("checkout", "-q", "--force", "--detach", head, cwd=wt)
        git("clean", "-q", "-fdx", "-e", "target", cwd=wt)
    else:
        git("worktree", "add", "-q", "--force", "--detach", str(wt), head, cwd=root)
    runs, into = root / "target/cpl-next", wt / "target/cpl-next"
    shutil.rmtree(into, ignore_errors=True)
    into.mkdir(parents=True)
    for f in runs.glob("*") if runs.is_dir() else []:
        if f.is_file():
            shutil.copy2(f, into / f.name)
    return wt


def main(args: list[str]) -> int:
    tree = ROOT
    if left := dirty(ROOT):
        tree = head_tree(ROOT)
        print(f"ratchet: {len(left)} file(s) differ from HEAD; measuring HEAD in {tree}", file=sys.stderr)
    env = dict(os.environ, CARGO_TARGET_DIR=str(tree / "target"))
    return subprocess.run(["uv", "run", "--quiet", "python", "scripts/debt-ratchet.py", *args],
                          cwd=tree, env=env).returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
