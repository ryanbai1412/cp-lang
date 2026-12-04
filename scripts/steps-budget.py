#!/usr/bin/env python3
"""Run every conformance case whose header is `// tool: run --steps N {case}` under its budget.

The case runner records `cpl run --steps` as unbuilt (row 2 of migration.md's stage 5 table), so
until it runs them this does: each such case must exit 0, take at most N engine steps and print
its `// expect: ok, output "..."`. A std body that grows a hidden copy blows its budget here.
It reads the step count `cpl run --json` reports rather than trusting `--steps` to stop the run,
which today it doesn't for a program whose work is in std calls from top-level code.
Usage: steps-budget.py [--cpl PATH]
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = re.compile(r"^// tool: run --steps (\d+) \{case\}$", re.M)
OUT = re.compile(r'^// expect: ok(?:, output "(.*)")?$', re.M)


def cases() -> list[tuple[Path, int, str | None]]:
    found = []
    for p in sorted((ROOT / "spec/conformance").rglob("*.cp")):
        text = p.read_text()
        tool = TOOL.search(text)
        if not tool:
            continue
        out = OUT.search(text)
        if not out:
            sys.exit(f"steps-budget: {p.relative_to(ROOT)} has a step budget but no `// expect: ok`")
        want = None if out.group(1) is None else out.group(1).encode().decode("unicode_escape")
        found.append((p, int(tool.group(1)), want))
    return found


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cpl", default=os.environ.get("CPL_BIN", str(ROOT / "target/debug/cpl")))
    cpl = ap.parse_args().cpl
    bad = 0
    found = cases()
    for p, steps, want in found:
        r = subprocess.run([cpl, "run", "--json", str(p)], capture_output=True, text=True)
        name = p.relative_to(ROOT)
        try:
            ran = json.loads(r.stdout)
        except json.JSONDecodeError:
            print(f"steps-budget: {name}: exit {r.returncode}: {r.stderr.strip()[:200]}")
            bad += 1
            continue
        if r.returncode != 0:
            print(f"steps-budget: {name}: exit {r.returncode}: {ran.get('stderr', '').strip()[:200]}")
            bad += 1
        elif ran["step_count"] > steps:
            print(f"steps-budget: {name}: took {ran['step_count']} steps, over its budget of {steps}")
            bad += 1
        elif want is not None and ran["stdout"].rstrip("\n") != want:
            print(f"steps-budget: {name}: wanted {want!r}, got {ran['stdout']!r}")
            bad += 1
    print(f"steps-budget: {len(found) - bad} of {len(found)} cases within their step budget")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
