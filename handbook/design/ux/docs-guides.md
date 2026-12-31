# Guides and live examples

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1 (programs checked), R5, R21, R24 |

A guide explains one topic end to end (indices, borrowing, strings, input and output, testing,
stress). A live example is the runnable code block every guide, reference entry, error page
and Learn chapter embeds. Learn (`docs-learn.md`) is the ordered course; guides are what the
course, the reference and the error cards link to when a concept needs more than a paragraph.

## What good looks like

A contestant lands on "Index spaces" from an error card. The first screen tells them, in two
sentences and one ten-line program, what an index space is and why it will save them a bug.
They change a number in the program and run it right there; the output changes below the
code. The page's outline lets them jump to "tables keyed by pairs", which is what they needed.
At the end, three links: the reference entries used, a practice problem, the next guide.

## Who arrives

| Arriving from | Question | Answer |
|---|---|---|
| An error card or hover ("what is `[n]T`?") | one concept, now | a deep link to the section, with the answer in its first lines |
| Learn | "more on this" | the guide the chapter summarised |
| Search by task ("read a grid") | a how-to | the section, with a whole program |
| Coming back mid-contest | "how did that go again?" | the summary box and the outline |
| Reading end to end | understanding | a page with one line of argument, not a list of facts |

## The guide page

```
Index spaces                                             8 min · updated for 0.3
In one breath   An index space is a type for "a valid position in this table"…
You'll learn    ▸ declare one ▸ index tables ▸ convert safely ▸ pairs and grids
────────────────────────────────────────────────────────────────────────────
## Why  (the bug it removes, in C++/Java/Python, side by side with ours)
## The idea  (one program, live)
## …sections, each: claim → live example → what to notice → trap callout
## Cheat sheet  (the table to come back to)
## Next        reference entries used · practice · next guide
```

Rules of the form:

- **Answer first.** Every section opens with its conclusion; the explanation follows.
- **One idea per section, one live example per idea.** No section without code.
- **"What to notice"** under an example: two or three bullets pointing at lines.
- **Trap callouts** for wrong-answer mistakes; "Coming from" callouts for habits.
- **A cheat sheet** closes every guide: the page's content as one table.
- **Length:** 5 to 12 minutes. Longer guides split.
- **Every std name links; every concept links to its guide once per section.**

## The live example

```
┌ index.cp ─────────────────────────────── [▶ Run ⌘⏎] [Reset] [Copy] [Open in playground] ┐
│ domain V = 0..n                                                                        │
│ let dist: [V]?Int = bfs(g, from: [V(0)])                                               │
├ input ▾ (editable) ────────────────────────────────────────────────────────────────────┤
├ output ───────────────────────────────────────────────────────────── 3 ms · unchanged ─┤
│ 0 1 1 2                                                                                │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

- It is the real editor: hover, completion, errors, the user's keymap and theme.
- Static until touched: it renders as highlighted text with its recorded output, and loads
  the editor on first focus, so a page of twenty examples costs nothing.
- Output is recorded at build time, so it is shown before any run and can never be wrong.
- Edits persist per example; Reset restores the original; a dot marks an edited example.
- Variants: read-only snippet (no Run), an example with hidden setup (a "show all" toggle),
  an example expected to fail (shows its error card), a side-by-side with another language.
- On a phone: full width, horizontal scroll inside the block, Run under the code.

## Worked examples

1. A concept guide (Index spaces) as above.
2. A how-to (Input and output): task-titled sections, each a whole program with input.
3. A "mental model" guide (Borrowing): diagrams of who holds what, three live failures.
4. A tool guide (Stress testing): terminal blocks with expected output next to code.
5. A fragment example in the reference: one expression, hidden setup, value comment.
6. An example that fails on purpose: the error card renders under it.

## States

Compiler not loaded: recorded output shows; Run reads "Loading compiler…" with progress. Run
fails: the error card, in place. Offline: works once the compiler is cached.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| G1 | Every code block on a guide compiles, and its shown output is what it prints. | build (R1, R21) |
| G2 | Every section has a live example and opens with its conclusion. | lint: a section's first block is one sentence; it contains a code block |
| G3 | Every guide ends with a cheat sheet and Next links. | lint |
| G4 | A page of examples loads no editor code until one is focused. | browser test on bundle requests |
| G5 | A live example has the same hover, completion and keys as the playground. | parity test (R6) |
| G6 | An edit to an example survives a reload; Reset restores it. | browser test |
| G7 | Every concept an error card or hover names has a guide section at a stable anchor. | link check over the registry |
| G8 | Reading time is between 5 and 12 minutes. | word-count lint |

## Prior art

The Rust Book and Rust by Example (editable, runnable blocks); Svelte's tutorial; MDN guides
(answer-first, "see also"); Go by Example (one idea per page, code beside prose); Kotlin docs'
runnable samples; USACO Guide and CP-Algorithms for topic guides contestants already trust;
Diátaxis for keeping how-to, explanation, tutorial and reference apart.

## Open questions for Ryan

1. Which concept guides are missing? My list: ranges and index spaces in one place,
   optionals, numbers and overflow, traits a contestant meets (`Ord`, `Monoid`), `@memo`.

## Gap from today (2026-12-31)

Have: guides for getting started, the tour, types and control, indices, borrowing, strings,
input and output, testing, stress, recipes, the cheat sheet; runnable blocks checked at build
(`live-code.tsx`). Missing: the answer-first shape and cheat sheet on each guide, recorded
output shown before a run, lazy editor loading, persistence and Reset per example, the failing
and side-by-side variants, guides for optionals, numbers, traits and `@memo`, checks G2 to G8.

## Changes

- 2026-12-31: first written.
