"""Join one complete conformance run. Only the Rust judge decides what got worse."""
import csv
from datetime import datetime, timezone
import json
import os
import shlex
import sys
from pathlib import Path

from test_map import case_paths


def aggregate(root, sha, expected, count):
    durations = {}
    findings = []
    runs = set()
    for i in range(1, count + 1):
        path = root / f"status-{i - 1}"
        result = json.loads((path / "cases.json").read_text())
        runs.add((result["run"], result["attempt"]))
        if (result["sha"], result["shard"], result["cxx"]) != (sha, f"{i}/{count}", True):
            raise ValueError(f"wrong revision or mode for shard {i}")
        if any(f["kind"] == "infrastructure" for f in result["failures"]):
            raise ValueError(f"runner failed on shard {i}")
        with (path / "times.tsv").open() as f:
            times = {}
            for case, ms in csv.reader(f, delimiter="\t", quoting=csv.QUOTE_NONE):
                if case in durations or case in times:
                    raise ValueError(f"duplicate case {case}")
                times[case] = int(ms)
        with (path / "status.tsv").open() as f:
            rows = csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE)
            if not times or {r["case"] for r in rows} != times.keys():
                raise ValueError(f"missing verdicts in shard {i}")
        durations.update(times)
        with (path / "changes.tsv").open() as f:
            changes = csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE)
            if changes.fieldnames != "case stage config kind expected actual note".split():
                raise ValueError(f"missing report header on shard {i}")
            for row in changes:
                case = row["case"]
                if None in row or None in row.values() or row["kind"] not in {"regression", "unlisted", "debt"}:
                    raise ValueError(f"invalid finding on shard {i}")
                findings.append(dict(row, seconds=times[case] / 1000, shard=i,
                                     rerun="cargo xtask cases --cxx " + shlex.quote(case)))
    if len(runs) != 1:
        raise ValueError("shards from different runs or attempts")
    if not expected or expected != durations.keys():
        raise ValueError(f"incomplete run: {sorted(expected ^ durations.keys())[:10]}")
    regressions = sorted({r["case"] for r in findings if r["kind"] == "regression"})
    run, attempt = runs.pop()
    return dict(sha=sha, suite="conformance", cases=len(durations), regressions=regressions,
                findings=findings, run=run, attempt=attempt,
                completed=datetime.now(timezone.utc).isoformat())


def main():
    result = aggregate(Path("reports"), os.environ["GITHUB_SHA"],
                       {case for case, _ in case_paths()}, int(sys.argv[1]))
    if (result["run"], result["attempt"]) != (os.environ["GITHUB_RUN_ID"], os.environ["GITHUB_RUN_ATTEMPT"]):
        sys.exit("Incomplete retry. Rerun all conformance jobs together.")
    result["url"] = f"https://github.com/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{result['run']}"
    Path("conformance.json").write_text(json.dumps(result, indent=2) + "\n")
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(f"{result['sha']} · {result['cases']} cases · "
              f"{len(result['regressions'])} distinct regressions", file=summary)
        for row in result["findings"]:
            print(f"{row['kind']} {row['case']} {row['stage']}/{row['config']} "
                  f"{row['expected']} -> {row['actual']} ({row['seconds']}s) {row['rerun']}", file=summary)


if __name__ == "__main__":
    main()
