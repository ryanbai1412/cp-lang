#!/usr/bin/env python3
"""Rejudge the committed acceptance-run solutions on the current compiler.

    research/acceptance/regress.py [cpl] [-j N]       every run under solutions/
    research/acceptance/regress.py [cpl] --only cf2285d
    research/acceptance/regress.py [cpl] --shard 2/3     every third, from the second (CI)
    research/acceptance/regress.py cpl-driver --lists research/acceptance/next-failing.tsv

`solutions/<run>/<os>/<id>.cp` are the files an agent submitted; `solutions/<run>/repro/
<id>-<what>.cp` are drafts that exposed a blocker (each says which in its first line).
Each is built with `cpl build --judge codeforces` and judged by judge.py, so a codegen or
stdlib change that makes an accepted run solution WA or TLE fails here. Exits 1 unless all
are AC. A CE that `cpl fix` turns into an AC says so with the command to run: a language
change's fix-it migrates the solution, nothing broke it.

`-j N` (default: the CPU count) judges N solutions at once. Load only slows a run, so an
AC under load is an AC alone; a TLE under load is judged again by itself before it counts.
"""
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from score_solutions import HERE, ROOT, next_compiler, verdict


def opt(argv, name):
    return argv[argv.index(name) + 1] if name in argv else None


def migrated(cpl, src, tmp):
    """`src` after `cpl fix` in a copy, when the fix changes it and leaves no error: a CE that
    a language change's fix-it migrates, as opposed to one the change broke."""
    copy = Path(tempfile.mkdtemp(dir=tmp)) / src.name
    shutil.copy(src, copy)
    fixed = subprocess.run([cpl, "fix", str(copy)], capture_output=True).returncode == 0
    return copy if fixed and copy.read_text() != src.read_text() else None


def main(argv):
    only, jobs = opt(argv, "--only"), int(opt(argv, "-j") or os.cpu_count() or 1)
    shard, shards = map(int, (opt(argv, "--shard") or "1/1").split("/"))
    pos = [a for i, a in enumerate(argv) if not a.startswith("-") and (i == 0 or argv[i - 1] not in ("--only", "-j", "--shard", "--lists"))]
    cpl = pos[0] if pos else shutil.which("cpl") or str(ROOT / "target" / "release" / "cpl")
    srcs = [s for s in sorted((HERE / "solutions").glob("*/*/*.cp")) if not only or s.stem.split("-")[0].lower() == only.lower()]
    srcs = srcs[shard - 1::shards]
    with tempfile.TemporaryDirectory() as tmp:
        def judge(src):
            pid = src.stem.split("-")[0].lower()
            v = verdict(cpl, src, pid, tempfile.mkdtemp(dir=tmp), judge="codeforces")
            fixed = migrated(cpl, src, tmp) if v.startswith("CE") and not next_compiler(cpl) else None
            if fixed and verdict(cpl, fixed, pid, tempfile.mkdtemp(dir=tmp), judge="codeforces").startswith("AC"):
                v += f"; AC after `cpl fix`, so migrate it: cpl fix {src.relative_to(ROOT)}"
            return v

        with ThreadPoolExecutor(max_workers=jobs) as pool:
            verdicts = list(pool.map(judge, srcs))
        for i, src in enumerate(srcs):
            if verdicts[i].startswith("TLE") and jobs > 1:
                verdicts[i] = judge(src) + " (rejudged alone after a TLE under -j)"
    bad = 0
    for src, v in zip(srcs, verdicts):
        bad += not v.startswith("AC")
        print(f"{src.relative_to(HERE)}: {v}")
    print(f"regress: {len(srcs) - bad}/{len(srcs)} AC")
    if lists := opt(argv, "--lists"):
        return listed(Path(lists).resolve(), {str(s.relative_to(HERE)): v for s, v in zip(srcs, verdicts)})
    return 1 if bad or not srcs else 0


def kind(v):
    """A verdict's class, the part a list row holds: `AC`, `TLE`, `WA`, `CE (cpl-driver --cpp)`..."""
    return v.split(" (", 1)[0].split(":", 1)[0] if not v.startswith("CE") else v.split(":", 1)[0]


def listed(path, got):
    """Exit 1 unless every judged solution's class is the one `path` (`solution<TAB>class`, the
    non-AC rows; next_acceptance_failures counts them) says, writing what they are to
    target/acceptance/ so a fix copies it over."""
    want = {r.split("\t")[0]: r.split("\t")[1] for r in path.read_text().splitlines() if r and not r.startswith("#")}
    off = [f"{s}: listed {want.get(s, 'AC')}, is {kind(v)}" for s, v in got.items() if want.get(s, "AC") != kind(v)]
    out = ROOT / "target" / "acceptance" / path.name
    out.parent.mkdir(parents=True, exist_ok=True)
    rows = {s: k for s, k in want.items() if s not in got} | {s: kind(v) for s, v in got.items() if kind(v) != "AC"}
    out.write_text("".join(f"{s}\t{k}\n" for s, k in sorted(rows.items())))
    for o in off:
        print(f"regress: {o}")
    if off:
        print(f"regress: {len(off)} solutions are off {path.relative_to(ROOT)}: copy {out.relative_to(ROOT)} over it")
    return 1 if off else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
