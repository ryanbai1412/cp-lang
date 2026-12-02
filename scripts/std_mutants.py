"""Mutation testing over std/*.cp: plant one small bug in std, rerun std's own cases.

A mutant is one edit at one std code line: a comparison loosened or flipped, `and`
for `or`, `+` for `-`, `true` for `false`, a `not` dropped. It is written to a scratch
copy of std/ that `cpl-driver --std` reads, so no rebuild is needed. std/ is written for
cpl-driver, so its cases run there: the file's `spec/conformance/std-<file>/` cases, then
the `spec/conformance/std-models/` cases naming a type or item of the file.

A module is measured only when every one of its cases passes on unmutated std; any other
module is `unmeasured`, with its mutant count, and none of its mutants is scored. A mutant
is caught when a case gives a wrong output, a wrong trap or a wrong exit against that
passing run; one cpl-driver rejects, refuses or fails inside on is unviable, one past its
time limit timed out, and neither is scored. Driven by `scripts/mutation-score.py --std`.
"""
from __future__ import annotations

import json
import os
import queue
import re
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parent.parent
STD = ROOT / "std"
MODELS = ROOT / "spec/conformance/std-models"

OPS = [
    (re.compile(r" < "), " <= "),
    (re.compile(r" <= "), " < "),
    (re.compile(r" > "), " >= "),
    (re.compile(r" >= "), " > "),
    (re.compile(r" == "), " != "),
    (re.compile(r" != "), " == "),
    (re.compile(r" and "), " or "),
    (re.compile(r" or "), " and "),
    (re.compile(r" \+ "), " - "),
    (re.compile(r" - "), " + "),
    (re.compile(r" \* "), " + "),
    (re.compile(r" \+= "), " -= "),
    (re.compile(r" -= "), " += "),
    (re.compile(r"\btrue\b"), "false"),
    (re.compile(r"\bfalse\b"), "true"),
    (re.compile(r"\bnot "), ""),
]
HEADER = re.compile(r"^\s*(?:pub\s+)?(?:@\w+(?:\([^)]*\))?\s+)*(?:pub\s+)?(?:fn|struct|trait|impl|enum|type|use|const)\b")
ITEM = re.compile(r"^(?:pub\s+)?(?:@\w+(?:\([^)]*\))?\s+)*(?:pub\s+)?"
                  r"(?:fn|struct|trait|enum|const)\s+([A-Za-z_]\w*)|^impl(?:<[^>]*>)?\s+(?:[\w<>, ]+\s+for\s+)?([A-Za-z_]\w*)")
TYPE = re.compile(r"^pub\s+(?:struct|enum|trait)\s+([A-Za-z_]\w*)", re.M)


def masked(line: str) -> str:
    """The code part of a line: strings blanked to `_`, a trailing `//` comment cut."""
    out, quote, i = [], False, 0
    while i < len(line):
        c = line[i]
        if quote:
            if c == "\\":
                out.append("__")
                i += 2
                continue
            quote = c != '"'
            out.append('"' if c == '"' else "_")
        elif c == '"':
            quote = True
            out.append(c)
        elif line.startswith("//", i):
            break
        else:
            out.append(c)
        i += 1
    return "".join(out)


def mutable_span(line: str) -> tuple[int, str]:
    """(offset, text) of the part of a line an operator may change: a declaration
    line only past its body's `=`, a non-code line not at all."""
    code = masked(line)
    if not code.strip() or code.lstrip().startswith("@"):
        return 0, ""
    if HEADER.match(code):
        close = code.rfind(")")
        at = code.find(" = ", max(close, 0))
        return (at + 3, code[at + 3:]) if at >= 0 else (0, "")
    return 0, code


def line_mutants(line: str) -> list[tuple[int, str, str, str]]:
    """Every (column, was, now, mutated line) one operator makes at one place on `line`."""
    off, code = mutable_span(line)
    seen, out = set(), []
    for pat, rep in OPS:
        for m in pat.finditer(code):
            a, b = off + m.start(), off + m.end()
            new = line[:a] + rep + line[b:]
            if new != line and new not in seen:
                seen.add(new)
                out.append((a + 1 + (len(m.group(0)) - len(m.group(0).lstrip())),
                            m.group(0).strip(), rep.strip() or "nothing", new))
    return out


def item_at(lines: list[str], i: int) -> str:
    """The top-level item (fn or type) line `i` is inside."""
    for j in range(i, -1, -1):
        if lines[j] and not lines[j][0].isspace() and (m := ITEM.match(lines[j])):
            return m.group(1) or m.group(2)
    return ""


def sites(files: list[Path], only: dict[str, set[int]] | None = None) -> list[dict]:
    """Every mutant of the std files, in file and line order; `only` limits each
    file (by its std-relative name) to those 1-based lines."""
    out = []
    for path in files:
        rel = path.relative_to(STD).as_posix()
        if only is not None and rel not in only:
            continue
        lines = path.read_text(encoding="utf-8").split("\n")
        tests = test_fn_lines(lines)
        for i, line in enumerate(lines):
            if i in tests or (only is not None and i + 1 not in only[rel]):
                continue
            for col, was, now, new in line_mutants(line):
                out.append({"file": rel, "line": i + 1, "was": was, "now": now, "text": new,
                            "item": item_at(lines, i),
                            "name": f"std/{rel}:{i + 1}:{col}: replace `{was}` with `{now}` in `{line.strip()}`"})
    return out


def changed_lines(since: str, root: Path = ROOT) -> dict[str, set[int]]:
    """The std lines (1-based, in the working tree) that differ from `since`."""
    diff = subprocess.run(["git", "diff", "-U0", "--no-color", since, "--", "std/"], cwd=root,
                          capture_output=True, text=True, check=True).stdout
    return parse_diff(diff)


def parse_diff(diff: str) -> dict[str, set[int]]:
    out: dict[str, set[int]] = {}
    cur = None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            cur = line[6:] if line.startswith("+++ b/std/") else None
            cur = cur[4:] if cur else None
        elif cur and (m := re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", line)):
            start, n = int(m.group(1)), int(m.group(2) or 1)
            out.setdefault(cur, set()).update(range(start, start + n))
    return out


def shard(mutants: list, spec: str | None) -> list:
    if not spec:
        return mutants
    k, n = (int(x) for x in spec.split("/"))
    return mutants[k::n] if k < n else []


def test_fn_lines(lines: list[str]) -> set[int]:
    """0-based lines of the `@test` fns: test code, not std code, so never a mutant site."""
    out, inside = set(), False
    for i, line in enumerate(lines):
        if line.strip() == "@test" and not line[0].isspace():
            inside = True
        elif inside and line and not line[0].isspace() and not line.startswith("fn "):
            inside = False
        if inside:
            out.add(i)
    return out


EXPECT = re.compile(r"^// expect: (.*)$", re.M)
INPUT = re.compile(r'^// input: "(.*)"$', re.M)
ESCAPES = {"n": "\n", "t": "\t", '"': '"', "\\": "\\"}
# `cpl-dev`'s exits: a run, a rejected program, a trap. Any other is a refusal (4) or a
# failure inside cpl-driver, which says nothing of the mutant.
RAN, REJECTED, TRAPPED = 0, 1, 3


def unescape(text: str) -> str:
    return re.sub(r"\\(.)", lambda m: ESCAPES.get(m.group(1), "\\" + m.group(1)), text)


def expectation(text: str) -> tuple[str, str | None]:
    """A case's `// expect:` line: ("ok", output or None), or (code, None) for an E or R code."""
    m = EXPECT.search(text)
    header = m.group(1).strip() if m else ""
    ok = re.match(r'ok(?:, output "(.*)")?$', header)
    if ok:
        return "ok", None if ok.group(1) is None else unescape(ok.group(1))
    return (header.split() or [""])[0], None


class Run(NamedTuple):
    """One `cpl-dev` run: its exit (None past the time limit), stdout and stderr."""
    code: int | None
    out: str
    err: str

    def trap(self) -> list[str]:
        return [line for line in self.err.splitlines() if line.startswith("trap:")]


def meets(run: Run, want: tuple[str, str | None]) -> bool:
    """Whether a run on unmutated std gives what its case expects."""
    kind, out = want
    if kind == "ok":
        return run.code == RAN and (out is None or run.out.rstrip("\n") == out.rstrip("\n"))
    if kind.startswith("R"):
        return run.code == TRAPPED and kind in run.err
    if kind.startswith("E"):
        return run.code == REJECTED and kind in run.out + run.err
    return False


def verdict(clean: Run, got: Run) -> str:
    """A mutant's run against the case's passing run: same, caught (a wrong output, trap or
    exit), timeout, or unviable (rejected where the case ran, refused, or a failure inside)."""
    if got.code is None:
        return "timeout"
    if got.code not in (RAN, REJECTED, TRAPPED) or got.code == REJECTED != clean.code:
        return "unviable"
    if got.code != clean.code:
        return "caught"
    if got.code == REJECTED:
        return "same"
    return "same" if (got.out, got.trap()) == (clean.out, clean.trap()) else "caught"


class Case(NamedTuple):
    name: str
    path: Path
    input: str
    want: tuple[str, str | None]


class Runner:
    """Runs a module's cases on cpl-driver against a std directory."""

    def __init__(self, cpl_driver: str, timeout: float = 120):
        self.cpl_driver, self.timeout = cpl_driver, timeout
        self.base = STD
        self.texts: list[tuple[Path, str, set[str]]] = []
        self.found: dict[str, list[Case]] = {}
        self.baseline: dict[str, dict[str, Run] | None] = {}
        self.why: dict[str, str] = {}

    def cases(self, file: str) -> list[Case]:
        """The file's conformance cases, then the models naming a type or item of it."""
        if file not in self.found:
            out = []
            for p in sorted((ROOT / f"spec/conformance/std-{Path(file).stem}").glob("*.cp")):
                text = p.read_text(encoding="utf-8")
                given = p.with_suffix(".in")
                m = INPUT.search(text)
                stdin = given.read_text(encoding="utf-8") if given.is_file() else unescape(m.group(1)) if m else ""
                out.append(Case(str(p.relative_to(ROOT)), p, stdin, expectation(text)))
            for p in self.models(file):
                out += [Case(f"{p.relative_to(ROOT)}@{seed}", p, f"{seed} 300\n", ("ok", "ok")) for seed in range(1, 6)]
            self.found[file] = out
        return self.found[file]

    def models(self, file: str) -> list[Path]:
        if not self.texts:
            for p in sorted(MODELS.glob("*.cp")):
                text = p.read_text(encoding="utf-8")
                self.texts.append((p, text, set(re.findall(r"^// (?:model|brute): (\w+)", text, re.M))))
        lines = (STD / file).read_text(encoding="utf-8").split("\n")
        items = {m.group(1) or m.group(2) for m in map(ITEM.match, lines) if m}
        names = set(TYPE.findall("\n".join(lines))) | items
        return [p for p, text, named in self.texts if named & names]

    def run(self, case: Case, std: Path, limit: float) -> Run:
        env = {**os.environ, "RUST_MIN_STACK": str(64 << 20)}
        try:
            r = subprocess.run([self.cpl_driver, str(case.path), "--std", str(std)], input=case.input, cwd=ROOT,
                               env=env, capture_output=True, text=True, timeout=limit)
            return Run(r.returncode, r.stdout, r.stderr)
        except subprocess.TimeoutExpired:
            return Run(None, "", "")

    def clean(self, file: str) -> dict[str, Run] | None:
        """Each case's run on unmutated std; None, the module unmeasured, when it has no case
        or one fails there."""
        if file not in self.baseline:
            runs = {c.name: self.run(c, self.base, self.timeout) for c in self.cases(file)}
            red = [c.name for c in self.cases(file) if not meets(runs[c.name], c.want)]
            self.why[file] = f"{red[0]} fails on unmutated std" if red else "it has no case"
            self.baseline[file] = runs if runs and not red else None
        return self.baseline[file]

    def outcome(self, m: dict, std: Path) -> str:
        """CaughtMutant, MissedMutant, Unviable or Timeout for mutant `m` written into `std`;
        `m`'s module is measured (`clean` is not None)."""
        clean = self.clean(m["file"])
        seen: set[str] = set()
        for c in self.cases(m["file"]):
            v = verdict(clean[c.name], self.run(c, std, self.timeout))
            if v == "caught":
                return "CaughtMutant"
            seen.add(v)
        return "Timeout" if "timeout" in seen else "Unviable" if "unviable" in seen else "MissedMutant"


def copy_std(root: Path) -> Path:
    """A scratch std/ under `root`."""
    std = root / "std"
    shutil.rmtree(std, ignore_errors=True)
    shutil.copytree(STD, std)
    return std


def run_all(mutants: list[dict], runner: Runner, jobs: int, out: Path) -> dict:
    """Score every mutant of a measured module; writes and returns cargo-mutants-shaped
    outcomes, with `unmeasured`: {file: mutants} for the rest."""
    out.mkdir(parents=True, exist_ok=True)
    runner.base = copy_std(out / "std-base")
    files = list(dict.fromkeys(m["file"] for m in mutants))
    with ThreadPoolExecutor(max_workers=max(jobs, 1)) as pool:
        list(pool.map(runner.clean, files))
    unmeasured: dict[str, int] = {}
    for m in mutants:
        if runner.clean(m["file"]) is None:
            unmeasured[m["file"]] = unmeasured.get(m["file"], 0) + 1
    for file, n in unmeasured.items():
        print(f"unmeasured: {file} ({n} mutant(s)): {runner.why.get(file, 'no baseline')}", flush=True)
    measured = [m for m in mutants if m["file"] not in unmeasured]
    free: queue.Queue[Path] = queue.Queue()
    for k in range(max(jobs, 1)):
        free.put(copy_std(out / f"std-{k}"))

    def one(m: dict) -> tuple[dict, str]:
        std = free.get()
        target = std / m["file"]
        original = (STD / m["file"]).read_text(encoding="utf-8")
        lines = original.split("\n")
        target.write_text("\n".join(lines[:m["line"] - 1] + [m["text"]] + lines[m["line"]:]), encoding="utf-8")
        try:
            return m, runner.outcome(m, std)
        finally:
            target.write_text(original, encoding="utf-8")
            free.put(std)

    keys = {"CaughtMutant": "caught", "MissedMutant": "missed", "Timeout": "timeout", "Unviable": "unviable"}
    result: dict = {v: 0 for v in keys.values()} | {"unmeasured": unmeasured, "outcomes": []}
    with ThreadPoolExecutor(max_workers=max(jobs, 1)) as pool:
        for m, summary in pool.map(one, measured):
            result[keys[summary]] += 1
            result["outcomes"].append({"scenario": {"Mutant": {"name": m["name"]}}, "summary": summary})
            print(f"{summary}: {m['name']}", flush=True)
    (out / "mutants.out").mkdir(exist_ok=True)
    (out / "mutants.out" / "outcomes.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
    return result
