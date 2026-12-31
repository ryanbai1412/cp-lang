#!/usr/bin/env python3
"""The size of the C++ `cpl-dev FILE --cpp` prints for every v0.3 program,
against the 32 KB bar and the 16 KB warning (decision 762).

    python3 bench/sizes.py [--cpl-dev PATH] [--report FILE] [--check] [--record]

Programs: every corpus package's port.cp, spec.cp and dream.cp (through
scripts/corpus.py's problems()), research/dryrun/v03/*.cp, bench/*/*.cp and
bench/zero-cost/*/*.cp. A
program that does not build is listed, not sized. --report writes one line
per program (bytes, the largest part, the path). The counts over the bar, over
the warning and not building are a ratchet in bench/sizes.counts: --check fails
when one grows, and --record writes them once they shrink. Counts, not
per-program growth, which unrelated std edits move (cpp-size.md S0). Enforces
performance/R8.
"""
import argparse, glob, hashlib, os, re, shutil, statistics, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BAR = 32 * 1024
WARN = 16 * 1024
COUNTS = os.path.join(ROOT, "bench", "sizes.counts")
SETS = (
    "research/dryrun/v03/*.cp",
    "bench/*/*.cp",
    "bench/zero-cost/*/*.cp",
)
sys.path.insert(0, os.path.join(ROOT, "scripts"))
from corpus import problems  # noqa: E402


def programs():
    corpus = [
        os.path.relpath(f, ROOT)
        for kind in ("spec", "port", "dream")
        for pkg in problems()
        if (f := getattr(pkg, kind))
    ]
    return corpus + [p for pat in SETS for p in sorted(glob.glob(pat, root_dir=ROOT))]


def size(cpl_dev, path):
    """(bytes, the largest part) of the C++ for `path`, or (None, why)."""
    env = {k: v for k, v in os.environ.items() if k not in ("CPL_EDITION", "CPL_STD", "CPL_SPEC")}
    try:
        run = subprocess.run([cpl_dev, path, "--release", "--cpp-sizes"], cwd=ROOT, capture_output=True,
                             text=True, timeout=120, env=env)
    except subprocess.TimeoutExpired:
        return None, "timed out"
    total = re.search(r"^C\+\+ by part: (\d+) bytes", run.stdout, re.M)
    if run.returncode != 0 or not total:
        why = next((l for l in run.stderr.splitlines() if "error" in l), run.stderr.strip()[:200])
        return None, why
    body = run.stdout.split("largest fns:")[0]
    parts = re.findall(r"^  (\S+)\s+(\d+)", body, re.M)
    biggest = max(parts, key=lambda p: int(p[1]), default=("?", "0"))
    return int(total.group(1)), f"{biggest[0]} {biggest[1]}"


def counts(over, warn, broken):
    return {"over_32k": len(over), "over_16k": len(warn) + len(over), "broken": len(broken)}


def recorded():
    with open(COUNTS) as f:
        return {k: int(v) for k, v in (l.split() for l in f if l.strip() and not l.startswith("#"))}


def ratchet(now, was):
    """What to say about counts `now` against the recorded `was`, and whether --check fails:
    any count grown does."""
    grown = [f"sizes: {k} grew from {was.get(k, 0)} to {n}" for k, n in now.items() if n > was.get(k, 0)]
    return grown, bool(grown)


def stale(cpl):
    """A compiler source newer than the `cpl` binary (std is compiled in), so
    its sizes would be stale; None when the binary is current."""
    if not os.path.exists(cpl):
        return f"{cpl} (missing)"
    built = os.path.getmtime(cpl)
    for top in ("crates", "std"):
        for d, dirs, files in os.walk(os.path.join(ROOT, top)):
            dirs[:] = [x for x in dirs if x not in ("target", "node_modules")]
            for f in files:
                if f.endswith((".rs", ".cp", "Cargo.toml")) and os.path.getmtime(os.path.join(d, f)) > built:
                    return os.path.relpath(os.path.join(d, f), ROOT)
    return None


def freeze(cpl):
    """A copy of `cpl` under target/frozen/, which runs on through edits made while the sweep
    runs (cpl-dev's fresh.rs refuses any other copy once a source changes)."""
    with open(cpl, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()[:16]
    copy = os.path.join(ROOT, "target", "frozen", f"sizes-{digest}", "cpl-dev")
    if not os.path.exists(copy):
        os.makedirs(os.path.dirname(copy), exist_ok=True)
        shutil.copy2(cpl, copy)
    return copy


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--cpl-dev", default=os.path.join(ROOT, "target", "debug", "cpl-dev"))
    ap.add_argument("--report")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--record", action="store_true")
    ap.add_argument("-j", type=int, default=os.cpu_count())
    args = ap.parse_args()
    newer = stale(args.cpl_dev)
    if newer:
        print(f"sizes: {args.cpl_dev} is older than {newer}; rebuild it "
              "(cargo build -p cpl-cases-bin) or pass --cpl-dev", file=sys.stderr)
        return 1
    cpl = freeze(args.cpl_dev)
    paths = programs()
    with ThreadPoolExecutor(args.j) as pool:
        got = list(pool.map(lambda p: size(cpl, p), paths))
    built = sorted(((n, part, p) for p, (n, part) in zip(paths, got) if n is not None), reverse=True)
    broken = [(p, why) for p, (n, why) in zip(paths, got) if n is None]
    lines = [f"{n}\t{part}\t{p}" for n, part, p in built] + [f"-\t{why}\t{p}" for p, why in broken]
    if args.report:
        with open(args.report, "w") as f:
            f.write("bytes\tlargest part\tprogram\n" + "\n".join(lines) + "\n")
    sizes = [n for n, _, _ in built]
    over = [(n, p) for n, _, p in built if n > BAR]
    warn = [(n, p) for n, _, p in built if WARN < n <= BAR]
    if sizes:
        print(f"{len(sizes)} programs built ({len(broken)} do not build): "
              f"median {int(statistics.median(sizes))} bytes, max {sizes[0]} ({built[0][2]}); "
              f"{len(warn)} over {WARN}, {len(over)} over {BAR}")
    now = counts(over, warn, broken)
    print(" ".join(f"{k} {n}" for k, n in now.items()))
    if args.record:
        with open(COUNTS, "w") as f:
            f.write("# bench/sizes.py --record: the ratchet --check holds (cpp-size.md S0)\n")
            f.write("".join(f"{k} {n}\n" for k, n in now.items()))
        return 0
    messages, failed = ratchet(now, recorded())
    for m in messages:
        print(m, file=sys.stderr)
    return 1 if args.check and failed else 0


if __name__ == "__main__":
    sys.exit(main())
