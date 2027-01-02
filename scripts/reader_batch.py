"""Prepare blinded reviews and validate replies without changing the verdict ledger."""
from __future__ import annotations

import argparse
from collections import defaultdict
from datetime import date
import hashlib
import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1] / "tests/quality"


def rows(path):
    for line in path.read_text().splitlines():
        if not line.startswith("#"):
            yield line.split("\t")


def fingerprint(text, card):
    # Same NUL-terminated FNV as tests/mutants/mod.rs.
    value = 0xcbf29ce484222325
    for byte in text.encode() + b"\0" + card.encode() + b"\0":
        value = (value ^ byte) * 0x100000001b3 & 0xffffffffffffffff
    return f"{value:016x}"


def split_snapshot(text):
    header, body = text.split("--- program ---\n", 1)
    name = header.splitlines()[0].removeprefix("cell: ")
    if name.startswith("runtime/"):
        program, rest = body.split("--- trap message ---\n", 1)
    else:
        program, rest = body.split("--- shown ---\n", 1)
    marker = "--- control ---\n" if name.startswith("warning/") else "--- intended ---\n"
    shown, answer = rest.split(marker, 1)
    return dict(id=name, program=program, shown=shown, answer=marker + answer)


def catalogue(root=ROOT):
    cards = {}
    for row in rows(root / "cards.tsv"):
        family, kinds, must, avoid, checks = row
        for kind in kinds.split(","):
            if kind in cards:
                raise ValueError(f"duplicate card: {kind}")
            cards[kind] = ("\t".join(row), dict(family=family, must=must, avoid=avoid, checks=checks))
    cases = {}
    for path in sorted((root / "snapshots").glob("*.snap")):
        text = path.read_bytes().decode()
        case = split_snapshot(text)
        name = case["id"]
        if name in cases or path.stem != name.replace("/", "--"):
            raise ValueError(f"duplicate or misnamed snapshot: {name}")
        row, card = cards[name.split("/")[0]]
        cases[name] = case | card | {"fingerprint": fingerprint(text, row)}
    if not cases:
        raise ValueError("empty snapshot set")
    return cases


def validate(cases, replies):
    seen = {}
    for name, stamp, status, reader, when, reason in replies:
        if name in seen or name not in cases or cases[name]["fingerprint"] != stamp:
            raise ValueError(f"duplicate, unknown or changed snapshot or card: {name}")
        if status not in {"approved", "rejected"} or not reader.strip() or not reason.strip():
            raise ValueError(f"missing status, reader or reason: {name}")
        if date.fromisoformat(when).isoformat() != when:
            raise ValueError(f"expected YYYY-MM-DD: {name}")
        seen[name] = status
    return seen


def batch(cases, reviewed, kind=None):
    groups = defaultdict(list)
    for name in cases:
        groups[name.split("/")[0]].append(name)
    if kind is not None and kind not in groups:
        raise ValueError(f"unknown kind: {kind}")
    selected = []
    for key, names in sorted(groups.items()):
        pending = [n for n in names if n not in reviewed]
        if kind is not None:
            if key == kind:
                selected.extend(sorted(pending))
        elif pending and not any(reviewed.get(n) == "approved" for n in names):
            selected.append(min(pending, key=lambda n: hashlib.sha256(n.encode()).digest()))
    return [cases[n] for n in selected]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--kind", help="all unreviewed contexts of this kind")
    options.add_argument("--check-replies", type=Path, help="check TSV before appending it manually")
    args = parser.parse_args()
    cases = catalogue()
    ledger = list(rows(ROOT / "reviews.tsv"))
    reviewed = validate(cases, ledger)
    if args.check_replies:
        replies = list(rows(args.check_replies))
        if not replies:
            raise ValueError("empty reply")
        validate(cases, ledger + replies)
        print(f"{len(replies)} valid replies; ledger unchanged")
    else:
        print(json.dumps(batch(cases, reviewed, args.kind), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
