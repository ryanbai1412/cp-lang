"""Check raw-buffer costs after timing, using the same inputs and reference answers."""
import concurrent.futures
import json
from pathlib import Path
import subprocess

import v03_perf_bench as bench


LIMITS = Path(__file__).with_name("storage_limits.json")
METRICS = ("allocated_bytes", "copied_bytes", "allocations")


def counters(report):
    """Read the profiler's per-line counters. An empty table still needs its header."""
    lines = report.splitlines()
    if not lines or lines[0] != "line allocated_bytes copied_bytes allocations clones":
        raise ValueError(f"missing storage report: {report[:300]}")
    sites = {metric: {} for metric in METRICS}
    for row in lines[1:]:
        line, allocated, copied, allocations, clones = map(int, row.split())
        if line in sites["allocated_bytes"] or min(line, allocated, copied, allocations, clones) < 0:
            raise ValueError(f"invalid storage counters: {row}")
        sites["allocated_bytes"][line] = allocated
        sites["copied_bytes"][line] = copied
        sites["allocations"][line] = allocations
    return sites


def profile(directory, port, compiler, profiler):
    source = directory / "storage.cpp"
    with source.open("wb") as out:
        subprocess.run([compiler, port, "--release", "--cpp"], stdout=out,
                       check=True, timeout=60)
    with (directory / "input").open("rb") as data:
        result = subprocess.run([profiler, source], stdin=data, capture_output=True, timeout=120)
    report = result.stderr.decode(errors="replace")
    if result.returncode:
        raise ValueError(f"profiler exited {result.returncode}: {report[:500]}")
    if result.stdout.split() != (directory / "hand.out").read_bytes().split():
        raise ValueError("instrumented program disagrees with C++")
    return counters(report)


def overages(costs, limits):
    """Report each exceeded counter. An unlisted cost starts at zero."""
    for metric, sites in costs.items():
        total = sum(sites.values())
        limit = limits.get(metric, 0)
        if total > limit:
            line = max(sites, key=sites.get)
            yield (f"{metric} {total} (limit {limit}). "
                   f"Active line {line} accounted for {sites[line]}.")


def check(directory, ports, compiler, profiler, jobs):
    limits = json.loads(LIMITS.read_text())
    bench.big_stack()
    failures = clean = 0
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        runs = {name: pool.submit(profile, directory / name, port, compiler, profiler)
                for name, port in ports.items()}
        for name, run in runs.items():
            try:
                costs = run.result()
                clean += not any(costs["copied_bytes"].values())
                messages = list(overages(costs, limits.get(name, {})))
                if messages:
                    failures += 1
                    for message in messages:
                        print(f"- {name} {message}")
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                print(f"- {name} storage check failed: {error}")
                failures += 1
    print(f"\nRaw buffers: {clean}/{len(ports)} programs copied zero bytes, {failures} failures.")
    return failures
