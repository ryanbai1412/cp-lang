# Learn: tour, chapters, guides, recipes, practice

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1 (programs run), R19 (hints link to docs); journeys J1-J3 |

Learn is how an experienced contestant becomes productive in a new language in one sitting.
They are not learning to program. They already think in algorithms and in C++, Java or Python. What
they need is the mapping from what they would write to what CP Lang writes, enough practice
that it sticks, and a reason to believe the switch pays off. Every page should respect that:
show real contest code early, let them run and change it, and get out of the way.

## What good looks like

A Codeforces 1700 opens Learn on a Sunday. Ten minutes in, they have run and edited six small
programs and seen the three ideas that are new (index spaces, optionals, std's graph and
sequence tools). At twenty minutes they solve their first graded problem in the browser, a
real Div 2 A, reading input the CP Lang way. By an hour they have done a BFS, a DP with
`@memo`, and a multitest problem, each time finding what they needed from a hint that opened
the right reference entry. The page shows 6 of 12 done. They come back Tuesday, it remembers,
and they do a full virtual problem from the practice list with their C++ time beside it.

## Who is learning, and what they need

| Reader | Arrives wanting | Needs |
|---|---|---|
| Curious skeptic (2 minutes) | "show me why" | the home page's one program vs its C++, then the tour |
| C++ contestant, first hour | "how do I write what I already write" | side-by-side from C++, runnable, in contest order |
| Python contestant | the same, from Python | the same chapters with Python on the left |
| Mid-switch (week 1) | "how do I do X here" | recipes by task; the idiom table; search |
| Practising | "am I fast yet?" | graded problems, timing, model solutions |
| Stuck on a concept | "what *is* an index space" | one guide per concept, linked from every error and hover that involves it |
| Returning | "where was I" | saved progress, a "continue" button |

## Design principles

1. **Run first, read second.** Every section opens with a program and a Run button. The
   explanation comes after the reader has seen it work and can change it.
2. **Start from their code.** Each new idea is introduced as "you write this in C++/Java/Python;
   here it is in CP Lang; here is what you no longer have to think about."
3. **Contest order, not language order.** Chapters follow what a contestant needs in the
   order they need it: read input → loops and arrays → sorting and searching → DP → graphs →
   math → strings, not types → expressions → statements.
4. **Small steps, each with practice.** A section is one idea and under two minutes. A chapter
   ends with problems that need exactly its ideas.
5. **The docs are the hint.** Hints and solutions link into the reference and recipes, so
   practice teaches where things are found (site/R19).
6. **Honest and checked.** Every program runs (site/R1); every problem has tests; times
   and claims are measured.
7. **Progress without an account**, stored in the browser, exportable.

## The pieces and how they connect

```text
Home ── 2-minute pitch ──▶ Tour (10 min, 6 programs) ──▶ Chapters (12, each: sections + 3 problems)
                                                              │            ▲
                    Idiom table ◀── "coming from C++/Java/Python" ─┤            │ hints link out
                         │                                    ▼            │
                         └────────▶ Recipes (by task) ◀──▶ Reference ◀─────┘
                                                              ▲
Practice (problem sets by topic and rating, timed) ───────────┘
Concept guides (optionals, index spaces, ownership, costs) ◀── linked from errors and hovers
```

## Anatomy of a chapter section

```text
Graphs › Shortest paths                                                  ● ● ○ ○   2 of 4
┌──────────────────────────────────────────────┬────────────────────────────────────────┐
│ C++                              [C++|Java|Python]│ CP Lang                 [▶ Run] [Reset]│
│ priority_queue<pair<ll,int>, …> pq;          │ let r = dijkstra(g, from: [(s, 0)])    │
│ dist[s] = 0; pq.push({0, s});                │ print(r[t] ?? -1)                      │
│ while (!pq.empty()) { … 12 more lines        │                                        │
└──────────────────────────────────────────────┴────────────────────────────────────────┘
 output: 7

What changed
 • The loop is a library call. `r` holds distances, back pointers and order.     [dijkstra ↗]
 • `r[t]` is `?Int`: None when unreachable, so "forgot the INF check" can't happen. [optionals ↗]
Try it   change the weight of edge 0→1 to 1 and run. What is r.path(t)?
                                                              [← BFS]  [Next: negative weights →]
```

- **Left: what they know. Right: editable CP Lang** with output beneath; the left side
  toggles C++/Java/Python and remembers the choice site-wide (a setting).
- **"What changed"**: at most three bullets, each linking to a reference entry or concept
  guide; hovering names in the code shows the real hover card.
- **"Try it"**: one small edit that makes the reader use the idea; no grading, just doing.
- Progress dots; previous/next; the chapter outline on the left with ticks.
- On a phone: stacked, their language collapsed by default.

## Anatomy of a practice problem

```text
Roads to the capital                              Graphs · ~1400 · uses: bfs, optionals      ○ unsolved
┌ statement (rendered math, samples) ──────────┬ editor ───────────────────── [▶ Run samples] [Submit] ┐
│ …                                            │ starter: input reading already written               │
│ Sample 1   in / out                          │                                                      │
│                                              ├ Tests  ✓ sample 1  ✗ sample 2 (diff)                 │
│ Hints  ▸ 1 (idea)  ▸ 2 (which std item ↗)    │                                                      │
│        ▸ 3 (outline)                         │ ⏱ 04:12                                              │
└──────────────────────────────────────────────┴──────────────────────────────────────────────────────┘
After solving: model solution(s) with notes · "what you could have used" (std items you rebuilt by hand)
               · your time, and the same problem's typical C++ time
```

- Uses the playground's test panel (`editor-run.md`); Submit runs hidden tests in the browser.
- **Hints are graded**: idea, then the std item (a link), then an outline; opening a hint is
  recorded, not punished.
- **After solving**: the model solution, and a check of the user's code for hand-rolled
  things std has ("you wrote a BFS loop; `bfs` does this"), which is the most direct teaching
  of the library.
- Problems are original or licensed, tagged by topic, rating and the std items they exercise.

## Worked examples

1. **Home, the two-minute pitch**: one real problem solved in CP Lang beside the C++, running
   in place, with three callouts (shorter, checked, same speed), and one button: "Take the
   10-minute tour".
2. **The tour**: six runnable programs on one scrolling page: read and print; a loop and an
   array with an index space; sort and binary search; a DP with `@memo`; a BFS; a multitest
   wrapper. Each has one "try it". Ends with "Solve your first problem".
3. **Chapter "Reading input"**: the first real chapter, because it is the first thing that
   goes wrong: `read<Int>()`, `read<[n]Int>()`, a grid, multitest, 1-based values into a
   domain. Three problems.
4. **Chapter section**: "Shortest paths", above.
5. **Concept guide "Optionals in 30 seconds"**: the page every `?T` error and hover links to:
   four forms (`??`, `!`, `if let`, `?.`), each runnable, and when to pick which.
6. **Concept guide "Index spaces"**: why `[V]Int`, how to get in and out (`V(i)`, `.ord`),
   what `[n]T` means, 1-based input. This answers a Notion note directly.
7. **Recipe "Grid shortest path"**: a whole program with stdin: read the grid, `adj4`, `bfs`,
   print -1 if unreachable; then **Variants** (0/1 cells → `bfs01`; weighted → `dijkstra`;
   8 directions), each a two-line diff; **Uses** links to every std item; **See also**.
8. **Recipe index**: by task, in contest words ("count occurrences", "coordinate compress",
   "binary search on the answer", "DSU with rollback"), about 60 to cover a Div 2.
9. **Practice set "Graphs I"**: ten problems rising from 1000 to 1700; a progress bar; "next
   unsolved".
10. **Timed virtual contest**: five problems, a clock, standings against your own C++ times;
    the measure of the mission (journey J5).
11. **"Coming from Python"**: the same chapters with Python on the left, plus one page on the
    differences that bite (integer ranges, `let` vs `var`, no negative indices).
12. **Stuck state**: a wrong submission shows the failing sample diff and offers the next
    hint; after three failures, "see a similar recipe".

## Behaviour

| Action | Result |
|---|---|
| Run / Ctrl+Enter in any example | runs in place; edits persist per example until Reset |
| hover or click a name in any example | hover card; click opens the entry in the side panel |
| mark of completion | a section is done when its "try it" program was run after an edit; a problem when Submit passes |
| "Continue" (home and Learn index) | goes to the first unfinished item |
| switch C++/Java/Python | all side-by-sides switch |
| Open in Play | carries the program and its samples to the playground |

## States

| State | What shows |
|---|---|
| Compiler loading | examples show recorded output; Run enables when ready |
| No JavaScript / print | every program and its output are readable |
| Progress storage unavailable | works for the session; a note says it won't be saved |
| Phone | single column; the editor is usable with the key row (`editor-editing.md`) |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| L1 | Every program on a Learn, guide or recipe page runs and shows its real output | site/R1 gate (exists) |
| L2 | Every section opens with a runnable program within the first screen | lint over MDX: a runnable block before the second paragraph |
| L3 | Every chapter ends with ≥ 2 graded problems that pass with the model solution | test running each model solution against its tests |
| L4 | Every hint and "what changed" bullet links to an entry or guide that exists | `links.mjs` (exists) + site/R19 |
| L5 | Every recipe is a whole program with stdin and expected stdout, linked both ways with the items it uses | recipe gate (exists) + backlink lint |
| L6 | Each concept an error or hover links to has a guide (optionals, index spaces, ownership, ranges, costs) | lint: link targets from the diagnostics registry exist |
| L7 | The tour takes a cold reader ≤ 10 minutes and the first problem ≤ 20 | cold walk in each polish pass (`research/polish/catalog.toml`) |
| L8 | Progress persists across reloads and is exportable | browser test |
| L9 | C++/Java/Python toggle switches every side-by-side and persists | browser test |
| L10 | Recipe coverage: the ~60 common contest tasks each have one | list in `plan/`, reported by the coverage report |

## Prior art: what we take, what we leave

- **A Tour of Go**: short pages, an editor beside each, runs in place. The model for
  sections.
- **Rustlings / Exercism**: small graded exercises with hints. Taken; Exercism's "community
  solutions after solving" is the model for "what you could have used".
- **USACO Guide**: organised by contest topic with problem sets by difficulty, progress
  tracked in the browser. The model for chapters and practice sets.
- **CP-Algorithms**: task-first pages contestants already search for. The model for the
  recipe index.
- **Kotlin Koans, Svelte tutorial**: an exercise is complete when the code works, detected in
  the browser. Taken.
- **"Rust for C++ programmers", "Kotlin for Java developers"**: start from their code. Taken
  as the side-by-side.
- **Advent of Code / Codeforces virtual contests**: the clock. Taken for timed sets.
- **Left out**: video, badges and streaks, accounts.

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What Learn must offer |
|---|---|---|
| **The expert who wants to skip** | a 2200 who won't read chapters | "Test out": each chapter's problems are reachable directly; solving them ticks the chapter. A placement set of five problems suggests where to start |
| **Bringing a template** | years of personal C++ library | a guide "Bring your template": paste it, and each piece is matched to what std has (via the idiom table), ending in a short list of what truly needs porting |
| **Fluency, not knowledge** | knows the idioms, still slow | timed drills: "write a lower bound", "read a grid", 30-60 seconds each, auto-checked, with your times improving; speed is the product |
| **Learning from your own mistakes** | week one | a personal "errors you met" list (from this browser) with a two-minute drill for each concept that recurred |
| **Upsolving a real contest** | after Codeforces round | import a problem with Competitive Companion into practice: your own cases, the clock, the same tools |
| **Reading good solutions** | learning by example | a browsable library of real contest problems solved in CP Lang (the corpus), each beside its C++, searchable by technique and std item |
| **Five minutes a day** | staying warm | a daily problem at the user's level, one click from home |
| **Back after a month** | forgot the details | a one-page refresher (the cheat sheet of *our* forms) and "what changed since you were last here" |
| **A coach or a team** | training others | a shareable problem set link; progress exportable as a file; no accounts |
| **Learning the tools** | never found hover or Ctrl+K | a five-minute "use the editor" walk: hover, completion, fixes, tests, search |

### Further improvements

1. **Measure the funnel.** Time to first run, to first solved problem, and drop-off per
   section, from cold walks (and from usage if logging is approved); the slowest step is the
   next thing to fix.
2. **Every section asks one question back**: "Was this clear? yes / no (what was unclear?)".
3. **Predict, then run**: some "try it" steps ask what the program will print before running
   it; a wrong prediction is the moment a concept is learned.
4. **Mistakes as lessons**: sections on the errors a newcomer will meet (optional printing,
   index spaces) show the error on purpose and fix it with the quick fix, so the first real
   one is familiar.
5. **Paths**: "from C++", "from Java" and "from Python" are different orders through the same sections,
   plus a 30-minute "contest-ready" path for people in a hurry.
6. **Model solutions show the revision**: for some problems, the solution is shown as two or
   three steps (first idea, then the change), because revising is part of the mission.

### New rules

| # | Rule | Check |
|---|---|---|
| L11 | Every chapter's problems are reachable and solvable without visiting its sections | browser test |
| L12 | Each drill's reference answer passes its check within the stated time budget when typed by the test | browser test |
| L13 | Every corpus solution shown on the site compiles and passes its tests | existing corpus suites, linked |
| L14 | The cold-walk times for the tour and first problem are recorded each pass and do not rise | polish catalog |

## Open questions for Ryan

1. **Chapter list and order**: I propose Reading input · Loops, arrays, index spaces ·
   Sorting and searching · Strings · Math and mod · DP and `@memo` · Graphs · Trees · Data
   structures · Greedy and two pointers · Testing and stress · Contest workflow. Change?
2. **Problems**: original problems only (safe), or statements linked from Codeforces with our
   own tests?
3. **Side-by-side default**: C++ (proposed), with Java and Python one click away?

## Gap from today (2026-12-31)

Have: Learn chapters with runnable checked programs, guides, four recipes, practice problems
with hints linking to docs. Missing: the tour, side-by-side from C++/Java/Python in chapters,
"try it" steps, in-browser grading with hidden tests, saved progress and "continue", graded
hints, post-solve "what you could have used", concept guides for optionals and index spaces as
link targets, ~55 more recipes, timed sets. `@memo` was only explained in the Testing guide
(fixed with a recipe this pass).

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
