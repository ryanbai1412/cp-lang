# Corpus: real problems, solved

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1, R5 |

The corpus is every contest problem ported to CP Lang, each beside the C++ it came from. It
is the site's proof ("does this hold up on real problems?") and its largest set of examples
("show me a real segment tree with lazy propagation in use").

## What good looks like

A contestant who doubts the language opens the corpus, filters to problems rated 2000 and up
tagged "data structures", and opens one they have solved. Their C++ instinct is on the left,
the CP Lang solution on the right, with matching parts lined up. They hover a name on the
right and get the same card as in the playground. One click opens it in the playground with
the samples loaded. Later, learning `SegTree`, the reference entry sends them to three corpus
problems that use it.

## Who arrives

| Arriving as | Question | Answer |
|---|---|---|
| Skeptic | "is it shorter, and as fast?" | per-problem and overall: lines, tokens, run time against C++, verdict |
| Learner of a technique | "a real use of X" | filter by std item, technique, tag |
| From a reference entry | "used in" | deep link to the line that uses the item |
| Solved this problem themselves | "how would CP Lang do it?" | search by contest and letter (`cf1234c`) |
| Studying idiom | "how did the port rethink it?" | the port's notes: what changed in approach and why |
| An LLM or tool | examples in bulk | each solution as plain text at a stable URL |

## The index (`/corpus`)

A table, not cards: problem, source and rating, tags, techniques, std items used, lines (CP
Lang / C++), time against C++, status. Filters for each column, a search box, sort by any
column, the filter state in the URL. A header line gives the totals: how many problems, the
median size and speed ratios.

## A problem page

```
cf1234c  Pipes                         Codeforces Round 590 · 1500 · dp, implementation
Statement ↗ (link to the judge; never copied)          [Open in playground] [Copy] [C++ ↔ Java ↔ Python]
┌ C++ (original) 41 lines ──────────────┬ CP Lang 17 lines ─────────────────────────────┐
│ …aligned by section, linked scrolling │ …hover, go to definition, links to std        │
└───────────────────────────────────────┴────────────────────────────────────────────────┘
What changed     • the grid is `[R, C]Cell`, so no bounds checks by hand
                 • the two-row DP became a fold over columns
Uses             `Grid`, `fold`, `adj4` → reference        Technique: DP over columns → guide
Measured         1.02× the C++ time · 0.9× memory · accepted on all tests
Frictions        what was awkward when porting, and the fix that shipped
```

- Statements are linked, never reproduced.
- The comparison aligns sections (input, core, output) and can be read as a diff of ideas.
- "What changed" is the port's rethink note: the reason the page teaches anything.
- Every name in the CP Lang pane is hoverable and linked, as everywhere.

## Worked examples

1. A short ad hoc problem: 6 lines against 20; the note is one bullet.
2. A graph problem: Dijkstra with a twist; "Uses" links `dijkstra`, and the reference entry
   links back.
3. A heavy data-structure problem: where a custom monoid is defined; a link to the guide.
4. A port that is not shorter: said plainly, with why.
5. A port with an open friction: the friction is shown, with its status.
6. Filter: "uses `SegTree`, rating ≥ 1900", sorted by size ratio.

## States

No match: the nearest tags and a cleared filter. A port that fails its check today: marked,
never hidden. Phone: the two panes become tabs.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| C1 | Every corpus port has a page; its program is the checked file, not a copy. | generated from `corpus/`; build test |
| C2 | Every number on a page (lines, time, verdict) is measured by CI, with its date. | generated from the recorded check |
| C3 | "Uses" is derived from the program, and each reference entry's "used in" is its inverse. | generator test |
| C4 | No statement text is stored or shown. | lint on the corpus pages |
| C5 | Filters and sort live in the URL and survive reload and back. | browser test |
| C6 | Code panes have the playground's hover and links. | parity test |
| C7 | Every page has a "What changed" note. | lint; gaps in a shrink-only list |

## Prior art

Rosetta Code (same task, many languages); Exercism community solutions; AtCoder and
Codeforces submission views; Advent of Code solution galleries; the Benchmarks Game (measured
size and time side by side); GitHub's split diff.

## Open questions for Ryan

1. Show the original C++ in full on the site, or link to it? It is your own and public
   submissions' code; I would show it only where the licence is clear.

## Gap from today (2026-12-31)

Have: a list of problems and a page per problem with both programs. Missing: filters, tags
and techniques, "Uses" and the inverse links, measured numbers on the page, aligned panes,
"What changed" notes, hover in the panes, all checks but C1.

## Changes

- 2026-12-31: first written.
