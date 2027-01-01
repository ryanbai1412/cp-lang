"""Run compact release C++ against contest submissions and zero-cost pairs.

Every run checks correctness and reports absolute misses. --check enforces
the targets. --baseline checks for large regressions even on workloads that
already miss a target. Refresh with --record PATH and review each change.
"""
import argparse
import concurrent.futures
import contextlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import tomllib

import contest_storage
import v03_perf_bench as bench
from dp import per_bit_sos

ROOT = Path(__file__).resolve().parents[1]
SUITE = ROOT / "bench" / "zero-cost"
FAMILIES = tomllib.loads((ROOT / "bench" / "contest.toml").read_text())
# Historical comparisons with a different algorithm still catch slowdowns.
REGRESSION_ONLY = frozenset(FAMILIES.pop("regression"))
MATCHED = {case for family in FAMILIES.values() for case in family}
CONTEST = MATCHED | REGRESSION_ONLY
RUNTIME = 1.10
ABSTRACTION = 1.05
# A second independent median must confirm the slowdown. Allow for different
# CPUs and compilers on hosted runners, especially for the shortest programs.
REGRESSION_FACTOR = 1.5


def prepare(directory, package):
    name = directory.name
    if name == "per_bit_sos":
        per_bit_sos.generate(directory / "input", 20)
        return per_bit_sos.HERE / "per_bit_sos_matched.cpp", {"cpl": per_bit_sos.HERE / "per_bit_sos.cp"}
    if name in CONTEST:
        if not package:
            raise ValueError("missing contest package")
        case = package.dir
        # Where the accepted submission uses a different algorithm, keep the
        # matching C++ next to this suite. Both still use the corpus input.
        matched = ROOT / "bench" / "contest" / f"{name}.cpp"
        hand = matched if matched.exists() else bench.reference_cpp(package)
        if not hand or not package.port or package.interactor or (case / "checker.py").exists():
            raise ValueError("need a noninteractive port and a C++ reference")
        sources = {"cpl": package.port}
    else:
        case = SUITE / name
        hand = case / "hand.cpp"
        sources = {"direct": case / "direct.cp", "cpl": case / "abstract.cp"}
    generator = [sys.executable, case / "gen.py"]
    if package:
        generator.append("--max")
    with (directory / "input").open("wb") as stream:
        subprocess.run(generator, stdout=stream, check=True, timeout=90)
    return hand, sources


def build(directory, compiler, cxx, package):
    directory.mkdir()
    hand, sources = prepare(directory, package)
    files = {"hand": hand}
    for name, path in sources.items():
        files[name] = directory / f"{name}.cpp"
        with files[name].open("wb") as stream:
            subprocess.run([compiler, path, "--release", "--cpp-compact"],
                           stdout=stream, check=True, timeout=60)
    for name, path in files.items():
        subprocess.run([cxx, "-std=c++17", "-O2", path, "-o", directory / name],
                       check=True, timeout=90)
    return list(files)


def measure(directory, names, reps):
    samples = {name: [] for name in names}
    peak = {name: 0 for name in names}
    expected = [per_bit_sos.EXPECTED[20]] if directory.name == "per_bit_sos" else None
    for i in range(reps + 1):
        # Warm up hand first, then rotate. Compare every output to the first answer.
        start = i % len(names)
        for name in names[start:] + names[:start]:
            out = directory / f"{name}.out"
            seconds, status, rss = bench.run_once(directory / name, directory / "input", str(out), 20)
            if status != "ok":
                raise ValueError(f"{name} {status}")
            answer = out.read_bytes().split()
            if not answer:
                raise ValueError(f"{name} produced no output")
            if expected is None:
                expected = answer
            if answer != expected:
                raise ValueError(f"{name} wrong answer on run {i}")
            if i:
                samples[name].append(seconds * 1000)
                peak[name] = max(peak[name], rss)
    times = {name: statistics.median(values) for name, values in samples.items()}
    if min(times.values()) <= 0:
        raise ValueError("insufficient timer resolution")
    return times, peak


def ratios(times):
    return {key: times["cpl"] / ms for key, ms in times.items() if key != "cpl"}


def regressions(times, baseline):
    current = ratios(times)
    if current.keys() != baseline.keys():
        raise ValueError("reference variants changed")
    return {key for key, ratio in current.items()
            if ratio > REGRESSION_FACTOR * max(RUNTIME, baseline[key])}


def compare(directory, variants, reps, baseline):
    times, peak = measure(directory, variants, reps)
    worse = regressions(times, baseline) if baseline is not None else set()
    if worse:
        times, peak = measure(directory, variants, reps)
        worse &= regressions(times, baseline)
    return times, peak, worse


def report(name, times, peak, regressed):
    hand = times["cpl"] / times["hand"]
    direct = times.get("direct")
    result = "pass"
    if name in REGRESSION_ONLY:
        result = "regression only"
    elif hand > RUNTIME:
        result = "runtime"
    elif direct and (hand > ABSTRACTION or times["cpl"] / direct > ABSTRACTION):
        result = "abstraction"
    ratio = f"{times['cpl']/direct:.3f}" if direct else ""
    expanded = f"{direct:.2f}" if direct else ""
    status = "regressed vs " + ", ".join(sorted(regressed)) if regressed else result
    print(f"| {name} | {times['hand']:.2f} | {times['cpl']:.2f} | {hand:.3f} | "
          f"{expanded} | {ratio} | {peak['hand']} | {peak['cpl']} | {status} |", flush=True)
    return result in ("runtime", "abstraction")


def contest_summary(measured):
    groups = {"All matched": MATCHED, **FAMILIES}
    print("\n| Contest family | Timed | Over 1.10× | Median | p95 | Worst |")
    print("|---|---:|---:|---:|---:|---|")
    for family, cases in groups.items():
        rows = sorted((measured[name], name) for name in cases if name in measured)
        if not rows:
            continue
        values = [ratio for ratio, _ in rows]
        misses = sum(value > RUNTIME for value in values)
        p95 = values[math.ceil(0.95 * len(rows)) - 1]
        worst, name = rows[-1]
        print(f"| {family} | {len(rows)} | {misses} | {statistics.median(values):.3f} | "
              f"{p95:.3f} | {name} ({worst:.3f}) |")


def inventory():
    pairs = {case.name for case in SUITE.iterdir() if case.is_dir()}
    return CONTEST | pairs | {"per_bit_sos"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", nargs="*", help="case names (default both suites)")
    parser.add_argument("--family", choices=sorted(FAMILIES), help="run one contest family")
    parser.add_argument("--cpl-dev", type=Path, default=ROOT / "target/debug/cpl-dev")
    parser.add_argument("--reps", type=int, default=9)
    parser.add_argument("-j", type=int, default=4, help="parallel builds, timings always serial")
    parser.add_argument("--keep", type=Path, help="new directory for generated C++, inputs and runs")
    parser.add_argument("--storage", type=Path, metavar="PROFILER",
                        help="check matched programs' copies and allocations after timing using the storage example")
    parser.add_argument("--check", action="store_true", help="fail on any runtime or abstraction miss")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--baseline", type=Path, help="fail on dropped cases or confirmed regressions")
    mode.add_argument("--record", type=Path, help="write ratios for a complete successful run")
    args = parser.parse_args()
    if args.reps < 1 or args.j < 1:
        parser.error("--reps and -j must be positive")
    cases = inventory()
    if args.family and args.cases:
        parser.error("choose either --family or individual cases")
    names = sorted(FAMILIES[args.family] if args.family else set(args.cases) or cases)
    if not set(names) <= cases:
        parser.error(f"choose from {', '.join(sorted(cases))}")
    if args.record and (args.cases or args.family):
        parser.error("--record requires the full suite")
    baseline = json.loads(args.baseline.read_text()) if args.baseline else None
    if baseline is not None and cases != baseline.keys():
        parser.error(f"baseline inventory differs: {sorted(cases ^ baseline.keys())}")
    packages = {p.id: p for p in bench.problems(ids=CONTEST)}
    cxx = os.environ.get("CXX", "g++")
    version = subprocess.check_output([cxx, "--version"], text=True).splitlines()[0]
    print(f"{version} -std=c++17 -O2, median CPU ms of {args.reps} runs, peak RSS in KiB\n")
    failures = misses = slower = 0
    recorded = {}
    with contextlib.ExitStack() as stack:
        if args.keep:
            directory = args.keep
            directory.mkdir()
        else:
            directory = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        with concurrent.futures.ThreadPoolExecutor(args.j) as pool:
            builds = {name: pool.submit(build, directory / name, args.cpl_dev, cxx, packages.get(name))
                      for name in names}
        print("| Case | C++ ms | CPL ms | vs C++ | Direct ms | vs direct | C++ RSS | CPL RSS | Result |")
        print("|---|---:|---:|---:|---:|---:|---:|---:|---|")
        for name in names:
            try:
                variants = builds[name].result()
                previous = baseline[name] if baseline is not None else None
                times, peak, worse = compare(directory / name, variants, args.reps, previous)
                slower += bool(worse)
                misses += report(name, times, peak, worse)
                recorded[name] = ratios(times)
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                print(f"| {name} | | | | | | | | ERROR {error} |", flush=True)
                failures += 1
        if args.storage:
            ports = {name: packages[name].port for name in recorded if name in MATCHED}
            failures += contest_storage.check(directory, ports, args.cpl_dev, args.storage, args.j)
    if MATCHED.intersection(recorded):
        contest_summary({name: row["hand"] for name, row in recorded.items()})
    print(f"\n{len(names)} cases, {failures} errors, {misses} over budget, {slower} regressions")
    if args.record and not failures:
        rounded = {name: {k: round(v, 3) for k, v in row.items()} for name, row in recorded.items()}
        args.record.write_text(json.dumps(rounded, indent=2, sort_keys=True) + "\n")
    return int(bool(failures or slower or (args.check and misses)))


if __name__ == "__main__":
    sys.exit(main())
