# Reference entry and module page

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, stdlib |
| Status | Draft for Ryan's review |

A reference entry answers, in order: what is it, how do I call it, what does it take and
return, what does it cost, what can go wrong, what else should I look at. It is the one shape
hover, completion and search cut prefixes from.

## What good looks like

`dijkstra`: a one-line summary; a runnable example with its output, editable in place; the
signature, coloured, every type a link; a parameter table where `g: G` reads
`G: WeightedNext<V, W>` with "e.g. `Graph.directed` over `(u:, v:, w:)` edges"; returns
(`Paths<V, W, Arc>`, linked); cost, empty, traps as labelled rows with rendered math; See also
(`bfs`, `zero_one_bfs`, `Paths`, the shortest-path recipe). A module page opens with an
outline (site/R22): purpose, 3-5 start-here items, one example.

## Rules

1. **Order**: summary, example, signature, parameters, returns, facts, See also (site/R4).
2. **Every entry has every part** (site/R26, extended to returns and See also).
3. **Examples run** (site/R1) and show their output; edit-and-run in place.
4. **Types are links**, bounded parameters show their bound (site/R24).
5. **Prose never restates a field**; costs are math; edge cases are code, not sentences.
6. **Members are under their type**; a field has its own line; the outline names entries the
   way code does (site/R25).
7. **C++/Python equivalents** shown on the entry ("C++: `lower_bound`").

## Prior art

- docs.rs (signature first, collapsible impls, source link); pkg.go.dev (runnable examples);
  cppreference (complexity, exceptions, "see also" on every page); Python docs ("Changed in").

## Gap from today (2026-12-31)

- 563 entries lack a summary, example or cost (`web/doc-layout-gaps.tsv`).
- Returns, See also and C++ equivalents aren't required or rendered for every entry.
- Examples don't run in place.
