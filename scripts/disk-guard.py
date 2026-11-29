#!/usr/bin/env python3
"""Keep lanes' shared disk from filling (00:38: the VM hit 100% twice, killing every lane's
runs). Run by scripts/land.sh before it builds, or by hand:

    uv run python scripts/disk-guard.py [--dry] [--hours N] [--incremental-gb G]

It deletes the `target/` of each other worktree of this repo untouched for N hours (default
6) that no running process works in, deletes any `target/*/incremental` over G GB (default
2), and warns when the disk is 85% full or more. It never fails: a land is not refused for it."""
import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

WARN = 85


def worktrees(root: Path) -> list[Path]:
    out = subprocess.run(["git", "-C", str(root), "worktree", "list", "--porcelain"],
                         capture_output=True, text=True).stdout
    return [Path(l.split(" ", 1)[1]) for l in out.splitlines() if l.startswith("worktree ")]


def touched(wt: Path) -> float:
    """When anyone last worked in `wt`: its index, HEAD, or the directory itself."""
    git = wt / ".git"
    marks = [wt]
    if git.is_file():
        d = Path(git.read_text().split("gitdir:", 1)[-1].strip())
        marks += [d / "index", d / "HEAD"]
    elif git.is_dir():
        marks += [git / "index", git / "HEAD"]
    return max((p.stat().st_mtime for p in marks if p.exists()), default=0)


def busy() -> list[str]:
    """Each running process's working directory."""
    out = []
    for pid in os.listdir("/proc") if os.path.isdir("/proc") else []:
        if pid.isdigit():
            try:
                out.append(os.readlink(f"/proc/{pid}/cwd"))
            except OSError:
                pass
    return out


def size(p: Path) -> int:
    total = 0
    for dirpath, _, files in os.walk(p):
        for f in files:
            try:
                total += os.lstat(os.path.join(dirpath, f)).st_size
            except OSError:
                pass
    return total


def gb(n: int) -> str:
    return f"{n / 2**30:.1f} GB"


def guard(root: Path, hours: float, incr_gb: float, dry: bool, now: float | None = None,
          cwds: list[str] | None = None) -> list[str]:
    """What it pruned (or would, with `dry`), one line each."""
    now = time.time() if now is None else now
    cwds = busy() if cwds is None else cwds
    root = root.resolve()
    done = []
    for wt in worktrees(root):
        target = wt / "target"
        if wt.resolve() == root or not target.is_dir():
            continue
        if any(c == str(wt) or c.startswith(f"{wt}/") for c in cwds):
            continue
        idle = (now - touched(wt)) / 3600
        if idle >= hours:
            done.append(f"{target}: {gb(size(target))}, worktree idle {idle:.0f} h")
            if not dry:
                shutil.rmtree(target, ignore_errors=True)
    for wt in worktrees(root):
        for incr in sorted((wt / "target").glob("*/incremental")):
            n = size(incr)
            if n > incr_gb * 2**30:
                done.append(f"{incr}: {gb(n)} over {incr_gb:g} GB")
                if not dry:
                    shutil.rmtree(incr, ignore_errors=True)
    return done


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--dry", action="store_true")
    ap.add_argument("--hours", type=float, default=float(os.environ.get("CPL_DISK_GUARD_HOURS", 6)))
    ap.add_argument("--incremental-gb", type=float, default=float(os.environ.get("CPL_DISK_GUARD_INCREMENTAL_GB", 2)))
    a = ap.parse_args()
    root = Path(__file__).resolve().parent.parent
    for line in guard(root, a.hours, a.incremental_gb, a.dry):
        print(f"disk-guard: {'would prune' if a.dry else 'pruned'} {line}", file=sys.stderr)
    du = shutil.disk_usage(root)
    pct = 100 * du.used / du.total
    if pct >= WARN:
        print(f"disk-guard: WARNING: the disk is {pct:.0f}% full ({gb(du.free)} free); delete idle "
              "worktrees (`git worktree remove`) or run with a smaller --hours", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
