#!/usr/bin/env python3
"""What every commit must not publish (AGENTS.md: the public-history scan), standalone and
stdlib-only so the commit hook runs it in well under a second. Checks the staged diff and
any commits not on origin/main yet."""
import re
import subprocess
import sys
from pathlib import Path

SECRETS = (
    r"gh[pousr]_[A-Za-z0-9]{36,}", r"github_pat_[A-Za-z0-9_]{40,}", r"AKIA[0-9A-Z]{16}",
    r"xox[abprs]-[A-Za-z0-9-]{10,}", r"sk-(ant-|proj-)?[A-Za-z0-9_-]{32,}", r"AIza[0-9A-Za-z_-]{35}",
    r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
)
CREDENTIAL_PATH = re.compile(r"(^|/)(\.env(\..+)?|id_(rsa|dsa|ecdsa|ed25519)|.+\.(pem|p12|pfx|keystore))$")
HOME_PATH = re.compile(r"/(home|Users)/[A-Za-z0-9_.-]+/")


def scan_added(paths: list[str], lines: list[str], hosts: list[str], deny: list[str]) -> str | None:
    """Why a change's added `lines` (and changed `paths`) must not be published, or None."""
    if found := [p for p in paths if re.search(r"(^|/)dist/", p)]:
        return "\n".join(found) + "\nthe files above are build output under dist/; never commit them"
    if found := [p for p in paths if CREDENTIAL_PATH.search(p)]:
        return "\n".join(found) + "\nthe files above look like credentials; never commit them"
    found = [m.group(0)[:12] + "..." for line in lines for s in SECRETS for m in re.finditer(s, line)]
    if found:
        return "\n".join(found) + "\nadded lines hold what look like secrets (starting as above); remove them"
    public = [h for h in hosts if h.strip() and not h.startswith("#")]
    found = sorted({h for line in lines for h in re.findall(r"https?://([A-Za-z0-9.-]+)", line)
                    if not any(re.fullmatch(f"(?:{p})", h) for p in public)})
    if found:
        return ("\n".join(found) + "\nadded lines link to the hosts above, which are not in scripts/public-hosts.txt;"
                " the history will be public, so remove the links or add a public host to that list")
    if found := [line for line in lines if HOME_PATH.search(line)][:3]:
        return "\n".join(found) + "\nadded lines hold personal home paths; use paths relative to the repository"
    words = [w.lower() for w in deny if w.strip()]
    if found := [line[:60] for line in lines if any(w in line.lower() for w in words)][:3]:
        return "\n".join(found) + "\nadded lines match the local list in .git/info/sensitive-words; remove those words"
    return None


def git(*args: str) -> str:
    return subprocess.run(["git", *args], capture_output=True, text=True).stdout


def main() -> int:
    root = Path(git("rev-parse", "--show-toplevel").strip())
    hosts = (root / "scripts/public-hosts.txt").read_text(encoding="utf-8").splitlines()
    deny_file = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip()) / "info/sensitive-words"
    deny = deny_file.read_text(encoding="utf-8", errors="replace").splitlines() if deny_file.is_file() else []
    ranges = ["--cached"]
    if subprocess.run(["git", "rev-parse", "-q", "--verify", "origin/main"], capture_output=True).returncode == 0:
        ranges.append("origin/main...HEAD")
    for r in ranges:
        paths = git("diff", r, "--name-only", "--diff-filter=ACMR").splitlines()
        diff = git("diff", r, "--diff-filter=ACMR", "-U0", "--no-color").splitlines()
        lines = [l for l in diff if l.startswith("+") and not l.startswith("++")]
        if marks := [l for l in lines if re.match(r"^\+(<{7}|>{7}|\|{7})( |$)", l)]:
            print("guard: merge conflict markers in added lines:\n" + "\n".join(marks[:3]), file=sys.stderr)
            return 1
        if why := scan_added(paths, lines, hosts, deny):
            print(f"guard: {why}", file=sys.stderr)
            return 1
    added = [p for r in ranges for p in git("diff", r, "--name-only", "--diff-filter=A", "--", "corpus/problems/*/tests/*").splitlines()]
    if added:
        print("guard: new files in a problem's tests/ folder; list the case in its tests.toml and let gen.py"
              " make it:\n" + "\n".join(added), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
