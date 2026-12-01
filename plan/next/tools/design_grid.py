#!/usr/bin/env python3
"""Stage-3 exit check: component x required-section grid has no empty cell.

Run: python3 plan/next/tools/design_grid.py   (exit 1 lists every empty cell)
"""
import re, sys, tomllib, pathlib
ROOT = pathlib.Path(__file__).resolve().parents[1]
SECTIONS = {  # required section -> heading pattern
    "responsibilities": r"responsibilit|what .* is\b",
    "interface": r"interface|model|public|types|signature|modules|shape",
    "data flow": r"flow|stages|queries|pipeline|layering|graph|two halves|siblings",
    "invariants": r"invariant|contracts|gates",
    "errors": r"error|diagnos|failure|recovery|crash",
    "budgets": r"budget|size and speed|performance",
    "tests": r"\btests?\b|testing",
    "alternatives": r"alternative",
    "differences": r"differences",
}
MIN_LINES = 4  # non-blank lines under a heading for the cell to count as filled
def sections(text):
    out, cur = {}, None
    for line in text.splitlines():
        if line.startswith("## "):
            cur = line[3:].lower(); out[cur] = 0
        elif cur is not None and line.strip():
            out[cur] += 1
    return out
def main():
    comp = tomllib.load(open(ROOT / "design/components.toml", "rb"))
    reqs = tomllib.load(open(ROOT / "requirements.toml", "rb"))
    reqs = next(v for v in reqs.values() if isinstance(v, list))
    bad = []
    for r in reqs:
        c = comp["req_component"].get(r["component"])
        if c not in comp["components"]:
            bad.append(f"requirement {r['id']}: component `{r['component']}` maps to no design")
    for name, doc in comp["components"].items():
        p = ROOT / "design" / doc
        if not p.exists():
            bad.append(f"{name}: {doc} missing"); continue
        secs = sections(p.read_text())
        for need, pat in SECTIONS.items():
            hits = [n for h, n in secs.items() if re.search(pat, h)]
            if not hits:
                bad.append(f"{name}: no `{need}` section")
            elif max(hits) < MIN_LINES:
                bad.append(f"{name}: `{need}` section has {max(hits)} lines (< {MIN_LINES})")
    for b in bad: print(b)
    print(f"design grid: {len(comp['components'])} components x {len(SECTIONS)} sections, {len(bad)} empty cells")
    return 1 if bad else 0
if __name__ == "__main__":
    sys.exit(main())
