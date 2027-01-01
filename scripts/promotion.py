"""Publish from main using the newest complete conformance report in main history."""
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def gh(*args):
    result = subprocess.run(["gh", *args], capture_output=True, text=True)
    if result.stderr:
        sys.stderr.write(result.stderr)
    result.check_returncode()
    return result.stdout.strip()


def api(path):
    return json.loads(gh("api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def decision(report, tip, started, now):
    if not report or not report.get("cases"):
        return "waiting for a complete conformance result"
    if report["sha"] != tip and now - started > timedelta(hours=1):
        return "the last complete conformance run is more than one hour behind main"
    count = len(set(report["regressions"]))
    if count > 100:
        return f"{count} distinct conformance regressions exceed 100"
    return ""


def latest(runs, load):
    # A late rerun of an older push keeps its original run number.
    for run in sorted(runs, key=lambda r: r["run_number"], reverse=True):
        if (run["event"] != "push" or run["head_branch"] != "main"
                or run["conclusion"] not in ("success", "failure")):
            continue
        report = load(run)
        if report is None:
            continue
        if report["sha"] != run["head_sha"] or str(report["run"]) != str(run["id"]):
            raise ValueError("report belongs to a different run")
        return report, datetime.fromisoformat(run["created_at"].replace("Z", "+00:00"))
    return None, None


def load_report(run):
    artifacts = api(f"actions/runs/{run['id']}/artifacts?name=conformance")
    if not any(a["name"] == "conformance" and not a["expired"] for a in artifacts["artifacts"]):
        return None
    with tempfile.TemporaryDirectory() as dest:
        gh("run", "download", str(run["id"]), "-n", "conformance", "-D", dest)
        return json.loads((Path(dest) / "conformance.json").read_text())


def check():
    runs = api("actions/workflows/conformance.yml/runs?event=push&branch=main&per_page=100")
    report, started = latest(runs["workflow_runs"], load_report)
    tip = api("commits/main")["sha"]
    if report:
        print(f"Conformance at {report['sha']}: {len(report['regressions'])} regressions")
    return decision(report, tip, started, datetime.now(timezone.utc))


if __name__ == "__main__":
    reason = check()
    if reason:
        sys.exit(f"Promotion held: {reason}")
