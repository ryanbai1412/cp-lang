"""Public GA audit for editor and diagnostic quality, not the change gate."""
from __future__ import annotations

import argparse
import csv
import json
import math
import os
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

import answer_inventory
import reader_batch
from answer_inventory import OUT, ROOT

BUDGETS = ROOT / "plan/next/design/checkers/budgets.toml"


def limits(path=BUDGETS):
    result = {}
    for clock, tables in tomllib.loads(path.read_text()).items():
        for key, metrics in tables.items():
            statistic, unit = key.split("_")
            if statistic not in {"max", "p95"} or unit not in {"ms", "mb"}:
                raise ValueError(f"unknown budget {clock}.{key}")
            for action, cap in metrics.items():
                if type(cap) is not int or cap <= 0:
                    raise ValueError(f"invalid cap {clock}.{action}")
                result[clock, action, statistic, unit] = cap
    if not result:
        raise ValueError("empty budgets")
    return result


def measure(samples, statistic):
    if not isinstance(samples, list) or not samples or any(
        type(x) not in (int, float) or not math.isfinite(x) or x < 0 for x in samples
    ):
        raise ValueError("expected nonempty, finite, nonnegative samples")
    if statistic == "max":
        return max(samples)
    if len(samples) < 20:
        raise ValueError("p95 needs at least 20 observations per slice")
    return sorted(samples)[math.ceil(0.95 * len(samples)) - 1]


def conditions(clock, action):
    if action == "warm_run":
        return ("clean",)
    if clock.startswith(("engine_", "editor_")) and action not in {
        "ready_to_type_cold", "ready_to_type_warm", "peak_memory",
    }:
        return ("clean", "broken")
    return ("all",)


def performance(data, revision, budgets):
    if (data["revision"] != revision or not isinstance(data["runner"], str)
            or not data["runner"].strip() or data["profile"] != "optimized"):
        raise ValueError("performance needs a named runner and optimized build at the candidate revision")
    if not isinstance(data["series"], list):
        raise ValueError("expected an array of performance series")
    groups = defaultdict(dict)
    for row in data["series"]:
        key = row["clock"], row["action"], row["unit"]
        if not any((c, a, u) == key for c, a, _, u in budgets):
            raise ValueError(f"unknown metric or unit: {key}")
        cohort = row["fixture"], row["condition"]
        if row["condition"] not in conditions(row["clock"], row["action"]):
            raise ValueError(f"wrong condition: {key} {cohort}")
        if not isinstance(row["fixture"], str) or not row["fixture"].strip() or cohort in groups[key]:
            raise ValueError(f"bad or duplicate cohort: {key} {cohort}")
        groups[key][cohort] = row["samples"]
    errors = []
    for (clock, action, statistic, unit), cap in budgets.items():
        metric = f"{clock}.{action}.{statistic}_{unit}"
        series = groups[clock, action, unit]
        if not series:
            errors.append(f"missing {metric}")
            continue
        if clock == "cli" and action == "check":
            ports = sorted(p.parent.name for p in (ROOT / "corpus/problems").glob("*/port.cp"))
            if set(series) != {("corpus", "all")} or data.get("ports") != ports or len(series["corpus", "all"]) != len(ports):
                raise ValueError("cli.check needs one sample per corpus port, sorted by port id")
        if clock.startswith("engine_") and action != "peak_memory":
            lines = 500
            if action in {"references", "rename"}:
                lines = 2000
            elif clock == "engine_node_wasm" and action == "full_diagnostics":
                lines = 200
            if not any(f == f"{lines}-lines" for f, _ in series):
                errors.append(f"missing {metric} {lines}-lines fixture")
        if action == "warm_run" and ("200-lines", "clean") not in series:
            errors.append(f"missing {metric} 200-lines/clean")
        for fixture in sorted({f for f, _ in series}):
            for condition in conditions(clock, action):
                if (fixture, condition) not in series:
                    errors.append(f"missing {metric} {fixture}/{condition}")
        if action == "input_stall" and (clock, "key_to_paint", unit) in groups:
            keys = groups[clock, "key_to_paint", unit]
            for cohort in sorted(series.keys() | keys.keys()):
                if len(series.get(cohort, ())) != len(keys.get(cohort, ())):
                    errors.append(f"{metric} {cohort}: expected one stall sample per key")
        for (fixture, condition), samples in series.items():
            value = measure(samples, statistic)
            if value > cap or (unit == "ms" and value == cap):
                errors.append(f"{metric} {fixture}/{condition}: {value} (cap {cap})")
    return errors


def replay(manifest, results):
    expected = {}
    for row in manifest:
        name = row["id"]
        if name in expected:
            raise ValueError(f"duplicate planned path {name}")
        expected[name] = row["fingerprint"], int(row["frames"])
    if not expected:
        raise ValueError("empty path manifest")
    broken = set()
    for row in results:
        name = row["id"]
        fingerprint, frames = expected.pop(name)
        times = [int(t) for t in row["frame_us"].split(",")]
        if (row["fingerprint"] != fingerprint or len(times) != frames or min(times) < 0
                or int(row["wall_us"]) < sum(times) or row["control"] not in {"clean", "broken"}):
            raise ValueError(f"wrong path, control or measurement: {name}")
        if row["control"] == "broken":
            broken.add(name.split("/")[0])
    errors = []
    if expected:
        errors.append(f"{len(expected)} paths not replayed; first: {min(expected)}")
    if broken:
        errors.append(f"{len(broken)} already broken controls: {', '.join(sorted(broken))}")
    return errors


def reviews(rows):
    kinds, approved, rejected = set(), set(), []
    for name, _, status, _ in rows:
        kind = name.split("/")[0]
        kinds.add(kind)
        if status == "approved":
            approved.add(kind)
        elif status == "rejected":
            rejected.append(name)
        elif status != "unreviewed":
            raise ValueError(f"unknown review status {status}")
    if not kinds:
        raise ValueError("no snapshots")
    return [f"no approval for {k}" for k in sorted(kinds - approved)] + [
        f"rejected {name}" for name in rejected
    ]


def debt():
    metrics = tomllib.loads((ROOT / "tests/metrics.toml").read_text())
    errors = []
    for group in ("diag-quality", "diag-rule"):
        for rule, row in metrics[group].items():
            if row["value"]:
                errors.append(f"{group}.{rule}: {row['value']}")
    for row in tomllib.loads((ROOT / "tests/debt.toml").read_text())["debt"]:
        for item in row.get("items", row.get("item", "")).split("; "):
            if item.startswith(("diag-seeded:", "metric: diag-", "registry:")):
                errors.append(item)
    return errors


def revision(clean=True):
    if clean and subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT):
        raise ValueError("candidate checkout is not clean")
    return subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip()


def key_ids():
    ids = json.loads(subprocess.check_output(
        ["node", "-p", "JSON.stringify(require('./tests/keys/cases.cjs').cases().map(c => c.cell))"], cwd=ROOT,
    ))
    if not ids or len(set(ids)) != len(ids):
        raise ValueError("empty or duplicate key suite")
    return ids


def passed_keys(runner, output):
    if runner == "CodeMirror":
        return [test["title"].split(": ", 1)[1]
                for suite in json.loads(output)["testResults"]
                for test in suite["assertionResults"]
                if test["status"] == "passed" and ": " in test["title"]]
    prefix = f"{runner} cells "
    reports = [line.removeprefix(prefix) for line in output.splitlines() if line.startswith(prefix)]
    if len(reports) != 1:
        return []
    return json.loads(reports[0])


def keys():
    env = dict(os.environ, CP_TEST="shared key")
    expected = sorted(key_ids())
    results = OUT / "keys.json"
    results.unlink(missing_ok=True)
    commands = [
        (["pnpm", "--dir", "web", "exec", "vitest", "run", "components/editor/keys.test.ts",
          "--coverage.enabled=false", "--reporter=json", f"--outputFile={results}"], "CodeMirror"),
        (["node", "web/tests/editor-parity.mjs", "--keys-only"], "Playground"),
        (["npm", "--prefix", "editors/vscode", "run", "test:integration"], "VS Code"),
    ]
    errors = []
    for cmd, runner in commands:
        run = subprocess.run(cmd, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
        if run.returncode:
            print(run.stdout, file=sys.stderr)
            errors.append(f"failed: {' '.join(cmd)}")
            continue
        output = results.read_text() if runner == "CodeMirror" else run.stdout
        if sorted(passed_keys(runner, output)) != expected:
            errors.append(f"{runner} did not pass each expected key case exactly once")
    return errors


def feedback(rows, evidence):
    seen, gaps = set(), []
    for name, surface, requirement, case in rows:
        if not re.fullmatch(r"[a-z-]+/[a-z-]+", name) or name in seen or not requirement.strip():
            raise ValueError(f"invalid or duplicate feedback: {name}")
        if surface not in {"diagnostic", "hover", "completion", "signature", "keys", "editor", "runtime"}:
            raise ValueError(f"unknown feedback surface: {surface}")
        seen.add(name)
        if case == "gap":
            gaps.append(f"{name}: {requirement}")
        elif case not in evidence:
            raise ValueError(f"{name}: missing feedback case {case}")
    if not seen:
        raise ValueError("empty feedback table")
    return gaps


def feedback_rows():
    with (ROOT / "tests/quality/feedback.tsv").open() as stream:
        rows = csv.reader(stream, delimiter="\t")
        if next(rows, None) != ["id", "surface", "requirement", "evidence"]:
            raise ValueError("unexpected feedback schema")
        entries = list(rows)
    metrics = tomllib.loads((ROOT / "tests/metrics.toml").read_text())["diag-feedback"]
    totals = {"total": len(entries), "unmapped": sum(row[-1:] == ["gap"] for row in entries)}
    for metric, count in totals.items():
        if metrics[metric]["value"] != count:
            raise ValueError(f"check measured diag-feedback.{metric}: {count}")
    return entries


def measured_evidence(directory, groups):
    evidence = set()
    paths = {p.name.removesuffix(".seen.tsv"): p for p in directory.glob("*.seen.tsv")}
    if set(paths) != set(groups):
        raise ValueError(f"unexpected or missing quality groups: {sorted(set(paths) ^ set(groups))}")
    for group, path in paths.items():
        with path.open() as stream:
            rows = list(csv.reader(stream, delimiter="\t"))
        if not rows:
            raise ValueError(f"empty measurements: {group}")
        for rule, case in rows:
            key = f"{group}:{rule}:{case}"
            if not rule or not case or key in evidence:
                raise ValueError(f"invalid or duplicate measurement: {key}")
            evidence.add(key)
    return evidence


def feedback_evidence(index):
    cases = reader_batch.catalogue()
    ledger = reader_batch.validate(cases, reader_batch.rows(reader_batch.ROOT / "reviews.tsv"))
    expected = {(name, case["fingerprint"], ledger.get(name, "unreviewed"), case["family"])
                for name, case in cases.items()}
    if len(index) != len(expected) or set(map(tuple, index)) != expected:
        raise ValueError("review index disagrees with snapshots or verdicts")
    evidence = {f"snapshot:{name}" for name in cases}
    evidence.update(f"key:{cell}" for cell in key_ids())
    for feature in ("complete", "hover", "signature", "type"):
        for path in (ROOT / "tests/editor" / feature).glob("*.cp"):
            evidence.add(f"cursor:{feature}/{path.stem}")
    groups = tomllib.loads((ROOT / "tests/metrics.toml").read_text())["diag-quality"]
    evidence.update(measured_evidence(OUT, groups))
    return evidence


def full_paths(directory, sha):
    if (directory / "paths-revision.txt").read_text().strip() != sha:
        raise ValueError("wrong replay revision")
    with (OUT / "path-manifest.tsv").open() as manifest, (directory / "paths-full-all.tsv").open() as rows:
        return replay(csv.DictReader(manifest, delimiter="\t"), csv.DictReader(rows, delimiter="\t"))


def audit(directory, sha):
    summary = answer_inventory.build()
    with (OUT / "review.tsv").open() as stream:
        index = list(csv.reader(stream, delimiter="\t"))
    blockers = {
        "regression debt": debt(),
        "reader": reviews(index),
        "inventory": [f"{state}: {n}" for state, n in sorted(summary.items()) if state != "passing" and n],
    }
    for name, check in [
        ("feedback", lambda: feedback(feedback_rows(), feedback_evidence(index))),
        ("full replay", lambda: full_paths(directory, sha)),
        ("performance", lambda: performance(json.loads((directory / "performance.json").read_text()), sha, limits())),
    ]:
        try:
            blockers[name] = check()
        except (ValueError, KeyError, TypeError, OSError) as error:
            blockers[name] = [f"missing or invalid evidence: {error}"]
    return blockers


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence", type=Path, default=OUT / "evidence")
    parser.add_argument("--report-only", action="store_true", help="reuse local outputs; never certify this run")
    args = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    report_file = OUT / "milestone.json"
    report_file.unlink(missing_ok=True)
    sha = revision(clean=not args.report_only)
    if not args.report_only:
        for artifact in ("observations.tsv", "review.tsv", "path-manifest.tsv"):
            (OUT / artifact).unlink(missing_ok=True)
        for observed in OUT.glob("*.seen.tsv"):
            observed.unlink()
        env = {k: v for k, v in os.environ.items()
               if k not in {"CPL_RECOVER_ALL", "CPL_NEXT_ONLY", "CPL_NEXT_SHARD", "CPL_BLESS"}}
        subprocess.run(["cargo", "test", "-p", "cpl-cases-bin", "--test", "diag_rules", "--test", "editor_cursor"],
                       cwd=ROOT, env=env, check=True)
    blockers = audit(args.evidence, sha)
    if args.report_only:
        blockers["execution"] = ["report only: regression and key runners not verified"]
    else:
        blockers["keys"] = keys()
    if revision(clean=not args.report_only) != sha:
        raise ValueError("candidate changed during audit")
    for name, issues in blockers.items():
        print(f"{name}: {len(issues)} blockers", *issues[:3], sep="\n  ")
    report = {"revision": sha, "blockers": blockers, "ready": not any(blockers.values())}
    report_file.write_text(json.dumps(report, indent=2) + "\n")
    print("diagnostics milestone: " + ("ready" if report["ready"] else "blocked"))
    return 0 if report["ready"] else 1


if __name__ == "__main__":
    sys.exit(main())
