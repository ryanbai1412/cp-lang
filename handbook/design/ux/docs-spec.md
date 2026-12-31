# Spec pages: the normative text, made readable

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R2, R5, R8, R24 |

`/docs/ref/core` is the language specification, rendered from `spec/`. Most users should
never need it: the guides teach and the reference answers. It is for the moment a guide's
answer is not exact enough, and for people building tools or porting hard code.

## What good looks like

A contestant wonders exactly when an index conversion is checked. Search sends them to the
rule itself, highlighted, with a one-line plain summary above the normative sentence and a
runnable example beneath it. A banner offers the gentler guide. They read the one rule, see
its example pass and its counter-example fail, and leave. They did not have to read a chapter.

## Who arrives

| Arriving as | Question | Answer |
|---|---|---|
| From a guide or error ("the exact rule") | one rule | a deep link to the rule's anchor, highlighted |
| Disputing behaviour | "is this a bug or the rule?" | the rule, its conformance cases, "report a mismatch" |
| Tool author, LLM | the whole grammar and semantics | stable rule IDs, a single-page and plain-text form |
| Curious about design | "why is it like this?" | link to the decision and the design chapter |
| Landed here by search, wanted help | a gentler answer | the banner to the matching guide, first |

## Design principles

1. **Guide first.** Every spec page opens with "Looking to learn this? Read the guide", and
   search ranks guides and std entries above spec pages for task queries.
2. **A rule is the unit.** Each rule has an ID (`R04.3.2`), an anchor that never changes, a
   plain one-line summary, the normative text, an example and, where it forbids something, a
   counter-example with its error.
3. **Everything links both ways.** Rule ↔ error code ↔ guide section ↔ conformance cases ↔
   decision. A std name or a term links to its entry or its glossary definition.
4. **Normative and informative look different.** Rules are set apart; notes and rationale are
   visibly secondary and collapsible.
5. **Stable.** A rule's ID and URL outlive rewording; a removed rule leaves a stub saying what
   replaced it.

## Anatomy of a rule

```
R04.3.2  Converting an Int to a domain is checked                        [#] [copy link]
In short     `V(i)` traps unless `i` is inside V's range.
Rule         A conversion expression `D(e)` where … (normative text)
Example      ▶ runs, shows output        Counter-example  ▶ shows error E0431 → its page
Why          two sentences · decision D-0412 ↗        Guide: Index spaces › Converting ↗
Checked by   12 conformance cases ↗                    Since 0.2 · changed 0.3
```

Chapter pages: an outline of rules with their one-line summaries (the chapter is readable
from the outline alone), a terms box, previous and next. Grammar productions are highlighted,
and each nonterminal links to its production.

## Worked examples

1. A checked-conversion rule, as above.
2. A grammar production with linked nonterminals and three accepted strings.
3. A rule with a counter-example and its error page.
4. A library rule (`spec/lib`) linking the std entries it governs.
5. A changed rule: "changed in 0.3", the old text one click away.
6. The single-page form for search-in-page and for LLMs.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| P1 | Every rule has an ID, a stable anchor and a one-line summary. | lint over `spec/`; gaps in a shrink-only list |
| P2 | Every example and counter-example behaves as shown. | build runs them (R1) |
| P3 | Every error code links the rule it enforces, and that rule links back. | generator test over the registry |
| P4 | Every rule that conformance cases cite links to them, and each case's rule exists. | existing spec-rules checks, surfaced |
| P5 | Every spec page opens with a link to its guide, where one exists. | lint |
| P6 | Rule anchors never disappear: a removed ID keeps a stub. | check against the previous release's ID list |
| P7 | For task queries, a spec page never outranks the guide or std entry. | search benchmark (exists in part) |

## Prior art

The Rust Reference and the Ferrocene spec (rule IDs, tests per rule); the Go spec (one
readable page, linked grammar); ECMAScript (stable anchors, linked nonterminals); the Python
language reference; the C++ draft (`eel.is`, stable section names); MDN's "specifications"
table linking guide and spec both ways.

## Open questions for Ryan

None that block.

## Gap from today (2026-12-31)

Have: spec chapters rendered with a banner to the tour, links to design chapters, rule IDs in
the text, conformance cases citing rules. Missing: a plain summary per rule, per-rule anchors
with copy link, examples and counter-examples beside rules, the two-way links to errors and
cases on the page, the chapter outline of summaries, the single-page form, checks P1, P3,
P5, P6.

## Changes

- 2026-12-31: first written.
