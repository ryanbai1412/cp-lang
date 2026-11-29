#!/usr/bin/env python3
"""Write cpl-next's case lists from one CI run's 16 lists@ shards.

    uv run python scripts/next-lists-from-run.py RUN_ID [--dir DIR]

Each lists@N/M gate part keeps what it measured as the artifact next-lists-N-M
(target/cpl-next/shard-N-of-M). A fresh, whole run's lists are those shards put together, so
a regeneration names the run it came from and never a hand edit. Fails unless every shard is
there, no case is in two of them and every case a shard ran is on one of its lists.
"""
import argparse
import importlib.util
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LISTS = ROOT / "crates/cpl-next/tests"
# The lists every_case_is_where_the_lists_say and both_facades_answer_every_case_alike compare
# and write, each a case id per row first (the facades' a row per case and query).
NAMES = ("passing.txt", "wrong.tsv", "masked.txt", "too-deep.txt", "lowered.txt", "error-typed.txt",
         "facade-disagreements.tsv")


def shards(run: str, into: Path) -> list[Path]:
    got = subprocess.run(["gh", "run", "download", run, "--pattern", "next-lists-*", "--dir", str(into)],
                         capture_output=True, text=True)
    if got.returncode:
        sys.exit(f"next-lists-from-run: gh run download {run} failed: {got.stderr.strip()}")
    return sorted(p for p in into.glob("next-lists-*/shard-*") if p.is_dir())


# Where each case a shard ran (its times.tsv) lands: refused.tsv isn't kept, refused being the
# cases on none of the others, but a case on none of these five fell off every list.
PLACED = ("passing.txt", "wrong.tsv", "masked.txt", "too-deep.txt", "refused.tsv")


def ids(path: Path) -> set[str]:
    return {line.split("\t", 1)[0] for line in path.read_text(encoding="utf-8").splitlines() if line} \
        if path.is_file() else set()


def unplaced(d: Path) -> list[str]:
    """Cases `d` ran that are on no list it wrote."""
    placed = set().union(*(ids(d / name) for name in PLACED))
    return sorted(ids(d / "times.tsv") - placed)


def merge(dirs: list[Path]) -> dict[str, str]:
    """Each list's rows from every shard, in all_cases' order (byte order of the id)."""
    sizes = {d.name.rsplit("-", 1)[-1] for d in dirs}
    if len(sizes) != 1 or len(dirs) != int(next(iter(sizes))):
        sys.exit(f"next-lists-from-run: {len(dirs)} shards, not every one of a run: "
                 + ", ".join(d.name for d in dirs))
    if lost := [f"{d.name}: {case}" for d in dirs for case in unplaced(d)]:
        sys.exit("next-lists-from-run: cases the run measured on no list:\n  " + "\n  ".join(lost))
    out = {}
    for name in NAMES:
        rows: dict[str, list[str]] = {}
        for d in dirs:
            path = d / name
            if not path.is_file():
                sys.exit(f"next-lists-from-run: {d.name} has no {name}")
            mine: dict[str, list[str]] = {}
            for line in path.read_text(encoding="utf-8").splitlines():
                if line:
                    mine.setdefault(line.split("\t", 1)[0], []).append(line)
            for case, lines in mine.items():
                if case in rows:
                    sys.exit(f"next-lists-from-run: {case} is in {name} of two shards")
                rows[case] = lines
        # facade_agreement sorts its rows (a case's several queries) as whole lines.
        lines = [line for case in rows for line in rows[case]]
        out[name] = "".join(line + "\n" for line in sorted(lines, key=lambda r: r.encode()))
    return out


# The counters a case list decides, and their id sets: written from the run with the lists
# (coordinator 07:39), so no list commit leaves its baselines behind.
LIST_COUNTERS = ("next_not_passing", "next_wrong", "next_wrong_outputs", "next_wrong_accepts",
                 "next_error_typed", "next_split", "next_refused", "next_late_rejects",
                 "next_lowered", "next_oracle_too_deep", "facade_disagreements")


def ratchet():
    spec = importlib.util.spec_from_file_location("debt_ratchet", ROOT / "scripts/debt-ratchet.py")
    dr = importlib.util.module_from_spec(spec)
    sys.modules["debt_ratchet"] = dr
    spec.loader.exec_module(dr)
    return dr


def owners(root: Path) -> dict[str, str]:
    """facade-disagreements.tsv's owner column, by case."""
    path = root / "crates/cpl-next/tests/facade-disagreements.tsv"
    rows = [l.split("\t") for l in path.read_text(encoding="utf-8").splitlines() if l] if path.is_file() else []
    return {r[0]: r[4] for r in rows if len(r) > 4}


def sync(baseline: dict, actual: dict, id_sets, no_raise, sha: str, owner: dict[str, str]) -> tuple[dict, list[str], list[str]]:
    """The json after a list write: every list counter that shrank is tightened, an id set takes the
    run's ids (each new one named by a `Regressed:` trailer the commit must carry), and a rise in a
    counter with no id set stays main's red, reported, never raised here."""
    out = json.loads(json.dumps(baseline))
    trailers, red = [], []
    for key in sorted(k for k in id_sets if k.removesuffix("_ids") in LIST_COUNTERS and k in baseline):
        new = sorted(set(actual.get(key, [])) - set(baseline[key]))
        out[key] = sorted(actual.get(key, []))
        for i in new:
            case = i.split("\t")[0]
            trailers.append(f"Regressed: {case} {sha} ({owner.get(case, 'owner?')})")
    for name in LIST_COUNTERS:
        if name not in baseline or name not in actual:
            continue
        now, was = int(actual[name]), int(baseline[name])
        if now < was or (now > was and f"{name}_ids" in out and name not in no_raise):
            out[name] = now
        elif now > was:
            red.append(f"{name} {was} -> {now}")
    return out, sorted(set(trailers)), red


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("run")
    ap.add_argument("--dir", type=Path, help="shards already downloaded here (no gh)")
    ap.add_argument("--sha", help="the commit the run measured (default: the run's head, from gh)")
    ap.add_argument("--trailers", type=Path, help="write the commit's trailers here, one per line")
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        dirs = sorted(p for p in args.dir.glob("**/shard-*") if p.is_dir()) if args.dir \
            else shards(args.run, Path(tmp))
        lists = merge(dirs)
    for name, text in lists.items():
        old = (LISTS / name).read_text(encoding="utf-8") if (LISTS / name).is_file() else ""
        (LISTS / name).write_text(text, encoding="utf-8")
        print(f"{name}: {len(old.splitlines())} -> {len(text.splitlines())} rows")
    sha = args.sha or subprocess.run(["gh", "run", "view", args.run, "--json", "headSha", "-q", ".headSha"],
                                     capture_output=True, text=True, check=True).stdout.strip()
    dr = ratchet()
    path = ROOT / "scripts/debt-ratchet.json"
    baseline = json.loads(path.read_text(encoding="utf-8"))
    actual = dr.measure(ROOT, int(baseline.get("max_rs_lines", dr.DEFAULT_MAX_RS_LINES)), set(LIST_COUNTERS))
    out, trailers, red = sync(baseline, actual, dr.ID_SETS, dr.NO_RAISE, sha[:9], owners(ROOT))
    path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8")
    msg = [f"List-run: {args.run}", *trailers]
    if args.trailers:
        args.trailers.write_text("".join(f"{t}\n" for t in msg), encoding="utf-8")
    print("next-lists-from-run: lists and scripts/debt-ratchet.json written from run "
          f"{args.run}; commit both, with these trailers (a new row's owner bisects it to its commit):")
    print("\n".join(f"  {t}" for t in msg))
    for r in red:
        print(f"next-lists-from-run: main's red, not raised (name its owner): {r}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
