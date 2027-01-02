"""Index measured answer cells and expose missing contracts. No inferred passes."""
from __future__ import annotations

import csv
import re
from collections import Counter, defaultdict
from pathlib import Path

from specgate import ROOT, coverage, xref

OUT = ROOT / "target/quality"


def variants(source: str, name: str) -> set[str]:
    body = source.split(f"pub enum {name} {{", 1)[1].split("\n}", 1)[0]
    result = set()
    for line in body.splitlines():
        line = line.split("//", 1)[0].strip()
        if not line:
            continue
        if not re.fullmatch(r"\w+,", line):
            raise ValueError(f"unrecognized {name} variant: {line}")
        result.add(line[:-1])
    if not result:
        raise ValueError(f"empty {name}")
    return result


def inventory():
    syntax = ROOT / "crates/cpl-syntax/src"
    for path, enum, prefix in (("file.rs", "NodeKind", "node"), ("token.rs", "TokenKind", "token")):
        for kind in variants((syntax / path).read_text(), enum):
            yield f"{prefix}:{kind}"
    for rule in xref.defined(ROOT) | {f"R{r}" for r in coverage.rule_texts()}:
        yield f"rule:{rule}"
    for code in coverage.diag_codes().keys() - coverage.UNTESTABLE.keys():
        yield f"code:{code}"


# A mechanical contract is not human approval. Limit the denominator to
# explicit obligations; discovery on other cells is reported as undesigned.
def contracts(features):
    for feature in features:
        if feature.startswith("std:"):
            yield feature, "declaration", "docs"
        elif feature.startswith("code:"):
            if feature.startswith("code:R"):
                yield feature, "trigger", "runtime"
            else:
                yield feature, "trigger", "diagnostic"
                yield feature, "trigger", "cli"
    for role in ("use", "type", "declaration", "flow"):
        yield "token:Ident", role, "hover"
    yield "node:DomainDecl", "declaration", "hover"
    yield "node:FieldExpr", "flow", "completion"
    yield "node:ArgList", "use", "signature"


def status(designed: bool, signals: Counter) -> str:
    if not designed:
        return "undesigned"
    if not signals:
        return "unreached"
    return "passing" if set(signals) == {"ok"} else "failing"


def observations(path: Path):
    with path.open() as stream:
        rows = csv.reader(stream, delimiter="\t")
        if next(rows) != ["feature", "role", "surface", "signal", "probe"]:
            raise ValueError("unexpected observation schema")
        yield from rows
    for snap in sorted((ROOT / "tests/quality/snapshots").glob("*.snap")):
        text = snap.read_text()
        if text.startswith("cell: runtime/"):
            code = text.splitlines()[0].split("/")[1]
            yield f"code:{code}", "trigger", "runtime", "ok", snap.stem
        elif "--- shown ---" in text:
            shown = text.split("--- shown ---\n", 1)[1].split("--- intended ---", 1)[0]
            match = re.search(r"^error\[(\w+)\]", shown, re.M)
            if match:
                signal = "ok" if "first-on-change: true" in text and "only-error: true" in text else "wrong-location-or-count"
                yield f"code:{match[1]}", "trigger", "diagnostic", signal, snap.stem
                # The Rust snapshot test compares stderr, JSON panel and exit.
                yield f"code:{match[1]}", "trigger", "cli", "ok", snap.stem


def build(out=OUT):
    features = set(inventory())
    counts = defaultdict(Counter)
    examples = {}
    for feature, role, surface, signal, probe in observations(out / "observations.tsv"):
        if feature.startswith("std:"):
            features.add(feature)
        if feature not in features:
            raise ValueError(f"unexpected feature {feature}")
        key = feature, role, surface
        counts[key][signal] += 1
        if signal != "ok":
            examples.setdefault(key, probe)
    for surface in ("hover", "completion", "signature", "docs", "runtime", "diagnostic", "cli"):
        if not any(k[2] == surface for k in counts):
            raise ValueError(f"no probes for {surface}")
    cited = Counter(f"rule:R{rule}" for case in coverage.cases() for rule in set(case["rules"]))
    required = set(contracts(features))
    cells = required | counts.keys()
    # One explicit open row even for features no probe or contract has named.
    cells |= {(f, "-", "-") for f in features - {k[0] for k in cells}}
    summary = Counter()
    with (out / "inventory.tsv").open("w") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(["feature", "role", "surface", "state", "ok", "probes", "example", "conformance_citations"])
        for key in sorted(cells):
            signals = counts[key]
            state = status(key in required, signals)
            summary[state] += 1
            writer.writerow([*key, state, signals["ok"], sum(signals.values()), examples.get(key, ""), cited[key[0]]])
    print(f"{len(features)} features; {len(cells)} inventory rows: {dict(summary)}")
    return summary


if __name__ == "__main__":
    build()
