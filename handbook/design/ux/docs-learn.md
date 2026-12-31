# Guides, Learn, recipes and practice

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

Learn answers "how do I think in CP Lang?" for a contestant who already knows C++ or Python;
recipes answer "how do I do this contest task?"; practice answers "can I do it myself?".

## What good looks like

A C++ contestant reads a 10-minute tour, solves three graded problems in the browser, and by
the end has written a multitest solution with input reading, a DP and a graph search. Each
chapter is short, every program runs in place, each ends with 2-3 problems graded in the
browser with hints that link into the reference, and progress is saved. Recipes ("grid BFS",
"topo sort with a cycle check") are whole runnable programs linked from the entries they use.

## Worked examples

1. **Chapter "Graphs in CP Lang"**: opens with a 10-line BFS program to run; then "if you
   write C++" side by side; then one new idea per section; ends with three graded problems
   (grid BFS, shortest path, detect a cycle) with hints that open the relevant entry.
2. **Recipe "Grid shortest path"**: one whole program reading `n m` and a grid, `adj4`,
   `bfs`, printing `-1` when unreachable; links to each std item; "variants": 0/1 cost cells
   (`bfs01`), weighted cells (`dijkstra`).
3. **Practice problem**: statement, starter code, sample tests run in place, "Submit" grades
   hidden tests, the solved state saved; after solving, the model solution and the idioms it
   used.

**Is three enough?** Also: the 10-minute tour, a "coming from Python" page, and the
fast-I/O and multitest pages a contestant needs on day one.

## Rules

1. **Show, run, then explain**: every concept opens with a program the reader can run.
2. **From what they know**: each chapter maps the C++/Python habit to ours.
3. **Graded practice** at each chapter's end, hints into the docs (site/R19), saved progress.
4. **Every program is checked** (site/R1).
5. **Recipes are linked both ways** with the entries they use.

## Prior art

- Rustlings and Exercism (graded exercises, hints); the Go tour (runnable, short pages);
  USACO Guide (contest-task organisation); Kotlin Koans.

## Gap from today (2026-12-31)

- No in-browser grading or saved progress for Learn.
- Few recipes (grid BFS, topo with a cycle check, counting, memoized DP).
