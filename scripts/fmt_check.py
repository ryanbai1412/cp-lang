#!/usr/bin/env python3
"""`cpl fmt` is idempotent and meaning-preserving on every tracked .cp file (lints/R22).

    scripts/fmt_check.py [--cpl PATH] [--jobs N] [--list] [--snippets]

Formats a copy of every tracked `.cp` file (plus `cp.toml`) in a scratch
tree, then checks:

1. idempotence: formatting the formatted tree again changes no file;
2. meaning: for every file the formatter changed, its checker gives the
   same exit status and diagnostic codes on the original and the formatted
   copy, and when the original checks, `cpl run` gives the same exit status,
   standard output and diagnostic codes on its first sample input (the
   `// input:` header, `<stem>.in`, `<stem>.tests/*.in` or `tests/*.in`
   beside it), or on empty input. A `std/` module or an `engines: next` case
   is cpl-driver's to judge, against the tree's own std: the frozen `cpl` reads
   std as it was pinned, so its verdict on today's std says nothing.

A file the lexer rejects is reported by `cpl fmt` and left alone, so it
counts as preserved; a formatter bug (`formatter bug:`) fails the check.
With `--snippets`, the same checks run on every ```cp block in tracked
`.md` and `.mdx` files instead, each as its own file.

Exit status 1 when any file fails.
"""

import argparse
import concurrent.futures as cf
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CODE = re.compile(r"\b[ERLW]\d{4}\b")
RUN_TIMEOUT = 20
# One cpl-driver run checks all of std (`std_diagnostics`).
STD_TIMEOUT = 300


def tracked(pattern_suffixes):
    out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True).stdout
    return sorted(p for p in out.decode().split("\0") if p and p.endswith(pattern_suffixes))


def support(cp_files, files):
    """The tracked files a program in `cp_files` reads beside it: everything
    else in its directory (a grader, a checker, tests.toml) and in a
    `<stem>.tests/` or `tests/` directory there, so a formatted copy runs
    as the original does."""
    dirs = {os.path.dirname(p) for p in cp_files}
    out = []
    for p in files:
        if p.endswith(".cp"):
            continue
        d = os.path.dirname(p)
        if d in dirs or (os.path.basename(d).endswith(".tests") or os.path.basename(d) == "tests") and os.path.dirname(d) in dirs:
            out.append(p)
    return out


def unescape(s):
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            n = s[i + 1]
            out.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(n, n))
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def sample_input(path, text):
    for line in text.splitlines()[:6]:
        m = re.match(r'\s*//\s*input:\s*"(.*)"\s*$', line)
        if m:
            return unescape(m.group(1)).encode()
    full = os.path.join(ROOT, path)
    stem = full[: -len(".cp")]
    candidates = [stem + ".in"]
    for d in (stem + ".tests", os.path.join(os.path.dirname(full), "tests")):
        if os.path.isdir(d):
            candidates += sorted(os.path.join(d, f) for f in os.listdir(d) if f.endswith(".in"))
    for c in candidates:
        if os.path.isfile(c):
            with open(c, "rb") as f:
                return f.read()
    return b""


def run(cpl, cwd, args, stdin=b""):
    try:
        p = subprocess.run([cpl] + args, cwd=cwd, input=stdin, capture_output=True, timeout=RUN_TIMEOUT)
    except subprocess.TimeoutExpired:
        return None  # timeout fails: compare reports a None
    err = p.stderr.decode(errors="replace") + p.stdout.decode(errors="replace") * (args[0] == "check")
    return p.returncode, p.stdout if args[0] == "run" else b"", sorted(CODE.findall(err))


NEXT_CASE = re.compile(r"^// engines: next\b", re.M)


def next_owns(path, original):
    """Whether cpl-driver, not the frozen `cpl`, judges `path` (see the module doc)."""
    return path.startswith("std/") or bool(NEXT_CASE.search(original))


_STD_LOCK = threading.Lock()
_STD_RUNS = {}


def std_diagnostics(cpl_driver, cwd):
    """Every std module's diagnostics in `cwd`'s own `std/`, from one cpl-driver run per tree: std is
    checked whole either way, so a run per module would repeat it for each changed file."""
    with _STD_LOCK:
        if (cpl_driver, cwd) not in _STD_RUNS:
            try:
                p = subprocess.run([cpl_driver, "--std-modules", "std", "--std", "std"], cwd=cwd,
                                   capture_output=True, timeout=STD_TIMEOUT)
                _STD_RUNS[cpl_driver, cwd] = p.returncode, p.stdout.decode(errors="replace").splitlines()
            except subprocess.TimeoutExpired:
                _STD_RUNS[cpl_driver, cwd] = None  # timeout fails: compare reports a None
        return _STD_RUNS[cpl_driver, cwd]


def run_next(cpl_driver, cwd, path, stdin=b"", check=True):
    """`run`'s answer from cpl-driver, reading std from `cwd`'s own `std/`."""
    if path.startswith("std/"):
        module = "std." + path.removeprefix("std/").removesuffix(".cp").replace("/", ".")
        got = std_diagnostics(cpl_driver, cwd)
        if got is None:
            return None
        out = [line for line in got[1] if line.startswith(module + ": ")]
        return got[0], b"", sorted(CODE.findall("\n".join(out)))
    argv = [path, "--std", "std"] + ["--check"] * check
    try:
        p = subprocess.run([cpl_driver] + argv, cwd=cwd, input=stdin, capture_output=True, timeout=RUN_TIMEOUT)
    except subprocess.TimeoutExpired:
        return None  # timeout fails: compare reports a None
    err = p.stderr.decode(errors="replace") + p.stdout.decode(errors="replace") * check
    return p.returncode, b"" if check else p.stdout, sorted(CODE.findall(err))


def compare(cpl, scratch, path, original, base=ROOT):
    if next_owns(path, original):
        cpl_driver = os.path.join(os.path.dirname(cpl), "cpl-driver")
        check = lambda cwd: run_next(cpl_driver, cwd, path)
        execute = lambda cwd, stdin: run_next(cpl_driver, cwd, path, stdin, check=False)
    else:
        check = lambda cwd: run(cpl, cwd, ["check", path])
        execute = lambda cwd, stdin: run(cpl, cwd, ["run", path], stdin)
    a = check(base)
    b = check(scratch)
    if a is None:
        return f"cpl check passes {RUN_TIMEOUT} s on the original, so formatting can't be checked"
    if a != b:
        return f"cpl check differs: original {a[0]} {a[2][:5]}, formatted {b and (b[0], b[2][:5])}"
    if a[0] != 0 or path.startswith("std/"):
        return None
    stdin = sample_input(path, original)
    a = execute(base, stdin)
    if a is None:
        return f"cpl run passes {RUN_TIMEOUT} s on the original, so formatting can't be checked"
    b = execute(scratch, stdin)
    if a != b:
        if b is None:
            return "cpl run times out after formatting"
        what = "exit status" if a[0] != b[0] else "output" if a[1] != b[1] else "diagnostics"
        return f"cpl run {what} differs: original {a[0]} {a[2][:5]}, formatted {b[0]} {b[2][:5]}"
    return None


def timed_out(verdict):
    return bool(verdict) and ("can't be checked" in verdict or "times out" in verdict)


def judged(paths, judge, jobs):
    """Each path's verdict; a timeout beside `jobs` others gets one more try alone."""
    with cf.ThreadPoolExecutor(jobs) as pool:
        verdicts = dict(zip(paths, pool.map(judge, paths)))
    for p in [p for p, v in verdicts.items() if timed_out(v)]:
        verdicts[p] = judge(p)
    return verdicts


SNIPPET = re.compile(r"^```cp(?:[ \t][^\n]*)?\n(.*?)^```", re.S | re.M)


def snippets(docs):
    """Each ```cp block of each (path, text), as a flat file name and its text."""
    out = {}
    for path, text in docs:
        for n, m in enumerate(SNIPPET.finditer(text)):
            out[f"{path.replace(os.sep, '__')}__{n}.cp"] = m.group(1)
    return out


def fmt_tree(cpl, tree):
    p = subprocess.run([cpl, "fmt", "."], cwd=tree, capture_output=True, text=True)
    return [line.split(": not formatted: ")[0] for line in p.stderr.splitlines() if "not formatted: formatter bug" in line]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--cpl", default=os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target")), "release", "cpl"))
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 4)
    ap.add_argument("--list", action="store_true", help="list every failing file, not just the first 20")
    ap.add_argument("--snippets", action="store_true", help="check the ```cp blocks in .md and .mdx files")
    args = ap.parse_args()
    cpl = os.path.abspath(args.cpl)
    with tempfile.TemporaryDirectory(prefix="fmt-check-") as tmp:
        once, twice = os.path.join(tmp, "once"), os.path.join(tmp, "twice")
        base = ROOT
        if args.snippets:
            docs = []
            for path in tracked((".md", ".mdx")):
                with open(os.path.join(ROOT, path), encoding="utf-8", errors="surrogateescape") as f:
                    docs.append((path, f.read()))
            base = os.path.join(tmp, "orig")
            os.makedirs(base)
            for name, text in snippets(docs).items():
                with open(os.path.join(base, name), "w", encoding="utf-8", errors="surrogateescape") as f:
                    f.write(text)
            files = sorted(os.listdir(base))
            shutil.copytree(base, once)
        else:
            files = tracked((".cp",))
            for path in sorted(set(files + tracked(("cp.toml", "lib.toml")) + support(files, tracked(("",))))):
                dst = os.path.join(once, path)
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                shutil.copyfile(os.path.join(ROOT, path), dst)
        bugs = fmt_tree(cpl, once)
        shutil.copytree(once, twice)
        fmt_tree(cpl, twice)
        originals, formatted, changed, unstable = {}, {}, [], []
        for path in files:
            with open(os.path.join(base, path), encoding="utf-8", errors="surrogateescape") as f:
                originals[path] = f.read()
            with open(os.path.join(once, path), encoding="utf-8", errors="surrogateescape") as f:
                formatted[path] = f.read()
            with open(os.path.join(twice, path), encoding="utf-8", errors="surrogateescape") as f:
                again = f.read()
            if formatted[path] != originals[path]:
                changed.append(path)
            if again != formatted[path]:
                unstable.append(path)
        verdicts = judged(changed, lambda p: compare(cpl, once, p, originals[p], base), args.jobs)
    altered = {p: v for p, v in verdicts.items() if v}
    print(f"fmt-check: {len(files)} {'snippets' if args.snippets else 'files'}, {len(changed)} changed by cpl fmt, "
          f"{len(unstable)} not idempotent, {len(altered)} change meaning, {len(bugs)} formatter bugs")
    limit = None if args.list else 20
    for title, items in (("not idempotent (fmt(fmt(x)) != fmt(x))", [(p, "") for p in unstable]),
                         ("meaning changed", sorted(altered.items())),
                         ("formatter bug", [(p, "") for p in bugs])):
        if items:
            print(f"\n{title}:")
            for p, why in items[:limit]:
                print(f"  {p}" + (f": {why}" if why else ""))
            if limit and len(items) > limit:
                print(f"  ... and {len(items) - limit} more (--list shows all)")
    return 1 if unstable or altered or bugs else 0


if __name__ == "__main__":
    sys.exit(main())
