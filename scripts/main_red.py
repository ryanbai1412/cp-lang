#!/usr/bin/env python3
"""The one "main red" issue: every lane sees a red main tip before bisecting it as its own.

    main_red.py --post --run ID --sha SHA --url URL --log failed.log   # culprit.yml, main run red
    main_red.py --green --sha SHA --url URL                            # commit-status.yml, main green
    main_red.py --notice                                               # land.sh, pre-push

A red main run opens the issue labelled `main-red`, or comments on the open one, with the tip,
the failing jobs and the cases (C++, conformance, list and nextest names) its logs name. A
green main run closes it. `--notice` prints the open issue in a few lines, or nothing; it
never fails, so a host with no `gh` lands as before (I's lost bisect on 2214937d4).
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

LABEL = "main-red"
TITLE = "main red"
CAP = 60
CASE = re.compile(r"(?<![\w/.-])((?:[\w-]+/)+[\w.-]+\.cp)\b")
RED_LINE = re.compile(r"(?i)\b(fail\w*|wrong|split|trap|differ\w*|mismatch\w*|refus\w*|now passes|"
                      r"error|regress\w*|timeout|panick\w*)\b")
NEXTEST = re.compile(r"\b(?:FAIL|TIMEOUT|SIG[A-Z]+) +\[[^\]]*\] +(?:\(\s*\d+/\d+\) +)?(\S+(?: \S+)?)")
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def cases(log: str) -> list[str]:
    """The failing cases a red run's logs name, in order, once each: nextest tests from their
    FAIL lines, and every `.cp` path on a line that reports a failure."""
    out: dict[str, None] = {}
    for line in log.splitlines():
        line = ANSI.sub("", line)
        for m in NEXTEST.finditer(line):
            out.setdefault(m.group(1), None)
        if RED_LINE.search(line):
            for m in CASE.finditer(line):
                out.setdefault(m.group(1), None)
    return list(out)


def body(sha: str, url: str, jobs: list[str], found: list[str]) -> str:
    lines = [f"main is red at {sha} ({url}).", "",
             "A lane whose change shows one of these red: it is main's red, not yours; don't bisect it as your own.",
             "", "Failing jobs:", *(f"- {j}" for j in jobs or ["(none named)"]), "", "Failing cases:"]
    lines += [f"- `{c}`" for c in found[:CAP]] or ["- (no case named in the logs; see the run)"]
    if len(found) > CAP:
        lines.append(f"- and {len(found) - CAP} more in the run's logs")
    return "\n".join(lines) + "\n"


def repo() -> str:
    if r := os.environ.get("GITHUB_REPOSITORY"):
        return r
    url = subprocess.run(["git", "remote", "get-url", "origin"], capture_output=True, text=True, check=False).stdout.strip()
    m = re.search(r"([\w.-]+/[\w.-]+?)(?:\.git)?/?$", url)
    return m.group(1) if m else ""


def gh(*args: str, timeout: int = 60) -> str:
    return subprocess.run(["gh", *args, "--repo", repo()], capture_output=True, text=True,
                          check=True, timeout=timeout).stdout


def open_issue(timeout: int = 60) -> dict | None:
    got = json.loads(gh("issue", "list", "--label", LABEL, "--state", "open", "--limit", "1",
                        "--json", "number,url,body", timeout=timeout) or "[]")
    return got[0] if got else None


def failed_jobs(run: str) -> list[str]:
    out = subprocess.run(["gh", "api", "--paginate", f"repos/{repo()}/actions/runs/{run}/jobs?per_page=100",
                          "--jq", '.jobs[] | select(.conclusion == "failure") | .name'],
                         capture_output=True, text=True, check=True).stdout
    return sorted(set(out.split("\n")) - {""})


def post(run: str, sha: str, url: str, log: str) -> None:
    text = body(sha, url, failed_jobs(run), cases(log))
    if issue := open_issue():
        gh("issue", "edit", str(issue["number"]), "--body", text)
        gh("issue", "comment", str(issue["number"]), "--body", text)
        print(f"main-red: updated {issue['url']}")
    else:
        gh("label", "create", LABEL, "--force", "--color", "d73a4a", "--description", "main's tip is red")
        print("main-red: opened " + gh("issue", "create", "--title", TITLE, "--label", LABEL, "--body", text).strip())


def green(sha: str, url: str) -> None:
    if issue := open_issue():
        gh("issue", "close", str(issue["number"]), "--comment", f"main is green again at {sha} ({url}).")
        print(f"main-red: closed {issue['url']}")


def notice() -> str:
    """The open issue's first lines, or "" when main is green or `gh` can't say."""
    try:
        issue = open_issue(timeout=10)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError):  # advisory: never stops a land
        return ""
    if not issue:
        return ""
    head = issue["body"].splitlines()[:14]
    return "\n".join([f"NOTE: main is red ({issue['url']}): its reds are not this change's.", *head]) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--post", action="store_true")
    mode.add_argument("--green", action="store_true")
    mode.add_argument("--notice", action="store_true")
    ap.add_argument("--run")
    ap.add_argument("--sha")
    ap.add_argument("--url", default="")
    ap.add_argument("--log")
    a = ap.parse_args()
    if a.notice:
        sys.stdout.write(notice())
    elif a.green:
        green(a.sha, a.url)
    else:
        log = Path(a.log)
        post(a.run, a.sha, a.url, log.read_text(errors="replace") if log.exists() else "")
    return 0


if __name__ == "__main__":
    sys.exit(main())
