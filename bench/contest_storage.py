"""Check raw-buffer copies after timing, using the same inputs and reference answers."""
import concurrent.futures
import json
from pathlib import Path
import subprocess

import v03_perf_bench as bench


def copies(report):
    """Read the profiler's per-line counters. An empty table still needs its header."""
    lines = report.splitlines()
    if not lines or lines[0] != "line allocated_bytes copied_bytes allocations clones":
        raise ValueError(f"missing storage report: {report[:300]}")
    by_line = {}
    for row in lines[1:]:
        line, allocated, copied, allocations, clones = map(int, row.split())
        if line in by_line or min(line, allocated, copied, allocations, clones) < 0:
            raise ValueError(f"invalid storage counters: {row}")
        by_line[line] = copied
    return by_line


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
    return copies(report)


def check(directory, ports, compiler, profiler, jobs):
    # Only nonzero allowances need a row. Every new matched program starts at zero.
    limits = json.loads(Path(__file__).with_name("copy_limits.json").read_text())
    bench.big_stack()
    failures = clean = 0
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        runs = {name: pool.submit(profile, directory / name, port, compiler, profiler)
                for name, port in ports.items()}
        for name, run in runs.items():
            try:
                sites = run.result()
                total = sum(sites.values())
                limit = limits.get(name, 0)
                clean += total == 0
                if total > limit:
                    line = max(sites, key=sites.get)
                    print(f"- {name} copied {total} bytes (limit {limit}). "
                          f"Active line {line} accounted for {sites[line]} bytes.")
                    failures += 1
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                print(f"- {name} storage check failed: {error}")
                failures += 1
    print(f"\nRaw buffers: {clean}/{len(ports)} programs copied zero bytes, {failures} failures.")
    return failures
