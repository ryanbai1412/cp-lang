#!/usr/bin/env python3
"""Refuse a cpl-next binary whose embedded std isn't the checkout's (coordinator 07:17).

A shared CARGO_TARGET_DIR keeps whichever checkout's std/ it last built from, so a bisect or a
list run could measure one tree's compiler with another tree's std. `cpl-next --std-hash` prints
the hash of the std it carries; `tree_hash` computes the same for a checkout's `std/`.

    next_std_hash.py BINARY [ROOT]   exits 1, saying both hashes, when they differ
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def tree_hash(std: Path) -> str:
    """FNV-1a 64 over each module's name (`std.geo.hull`) and text, each ended by a NUL, in name
    order: crates/cpl-next-decls/src/modules.rs `built_std_hash`."""
    mods = sorted(("std." + ".".join(p.relative_to(std).with_suffix("").parts), p) for p in std.rglob("*.cp"))
    h = 0xCBF29CE484222325
    for name, path in mods:
        for b in name.encode() + b"\0" + path.read_bytes() + b"\0":
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def built_hash(binary: Path) -> str:
    out = subprocess.run([str(binary), "--std-hash"], capture_output=True, text=True)
    return out.stdout.strip() if out.returncode == 0 else ""


def refusal(binary: Path, root: Path = ROOT) -> str | None:
    """Why `binary` may not measure `root`, or None when its std is root's."""
    built, tree = built_hash(binary), tree_hash(root / "std")
    if built == tree:
        return None
    return (f"{binary} carries std {built or '(no --std-hash: built before it)'}, but {root}/std is {tree}: "
            f"it was built from another checkout's std; rebuild it here (touch std/*.cp) or use a per-checkout target")


def main(argv: list[str]) -> int:
    if not argv or len(argv) > 2:
        print(__doc__, file=sys.stderr)
        return 2
    why = refusal(Path(argv[0]), Path(argv[1]) if len(argv) > 1 else ROOT)
    if why:
        print(f"next_std_hash: {why}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
