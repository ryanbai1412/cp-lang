"""Spec blocks that may fail: decided behaviour the engines don't run yet (decision 754).

`spec/pending.toml` lists each such block by its `cpl-conform spec-blocks` id,
with the decision it waits on or why it is red. research/scoreboard.json is the
one record of which blocks fail (`cpl-conform spec-blocks --write`). The gate
holds the two together: every failing block is listed, and every listed block
exists and still fails, so a block the engines start running gets promoted.
"""
from __future__ import annotations

import json
import tomllib

import specgate
from specgate import Problem

HELP = "every failing spec block is in spec/pending.toml with its decision, and every listed one exists and still fails"


def args(p):
    pass


def run(a) -> list[Problem]:
    path = specgate.ROOT / "spec" / "pending.toml"
    listed = {b["id"]: b for b in tomllib.loads(path.read_text()).get("block", [])} if path.is_file() else {}
    board = specgate.ROOT / "research" / "scoreboard.json"
    cases = (json.loads(board.read_text()).get("suites", {}).get("spec-blocks", {}).get("cases", {})
             if board.is_file() else {})
    problems = [Problem(b, "fails but is not in spec/pending.toml; list it with the decision it waits on, or fix it")
                for b, v in sorted(cases.items()) if v != "pass" and b not in listed]
    for b, entry in sorted(listed.items()):
        if not (entry.get("decision") or entry.get("why")):
            problems.append(Problem(b, "needs a `decision` or a `why` in spec/pending.toml"))
        if b not in cases:
            problems.append(Problem(b, "is in spec/pending.toml but no spec block has that id; rename or remove it"))
        elif cases[b] == "pass":
            problems.append(Problem(b, "passes now; remove it from spec/pending.toml"))
    return problems
