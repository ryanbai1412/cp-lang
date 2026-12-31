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

## Worked examples

**1. A function page: `dijkstra`.** As above; the example block holds 2-3 programs (simple
shortest path, single target with `until`, bottleneck with `step: max`), each with output and a
one-line "why". Parameters are a table with an example value per row. Related: `bfs`,
`bfs01`, `dial`, `bellman_ford`, `floyd_warshall`, each with the case it covers.

**2. A type page: `Paths`.** Summary ("what a shortest-path search found"), one example
reading every field, then a Fields table (name, type, "field · O(1)", one line, how to read it), then
methods grouped by question (distance, route, order), each row with its cost, then "Produced by": every search that
returns it.

**3. A module page: `std/graph`.** "Pick an algorithm" first: a table from the problem
(unweighted, 0/1, non-negative, negative, all pairs, MST, SCC, topo) to the function, then
building a graph (`Graph.directed`, grids with `adj4`), then the full index.

**Is three enough?** Also needed: a trait page (`WeightedNext`: what implements it, how to
make your type one), an operator or syntax page (`??`), and a constant or domain page. A
trait page is where today's docs leave a learner most lost.

## Rules

1. **Order**: summary, example, signature, parameters, returns, facts, See also (site/R4).
2. **Every entry has every part** (site/R26, extended to returns and See also).
3. **Examples run** (site/R1) and show their output; edit-and-run in place.
4. **Types are links**, bounded parameters show their bound (site/R24).
5. **Prose never restates a field**; costs are math; edge cases are code, not sentences.
6. **Members are under their type**; a field has its own line; the outline names entries the
   way code does (site/R25).
7. **Access cost on every member row**: fields say "field · O(1)", methods their `cost:`,
   copies and allocations named (`ux.md` "Access cost is visible").
8. **C++/Python equivalents** shown on the entry ("C++: `lower_bound`").

## Prior art

- docs.rs (signature first, collapsible impls, source link); pkg.go.dev (runnable examples);
  cppreference (complexity, exceptions, "see also" on every page); Python docs ("Changed in").

## Gap from today (2026-12-31)

- 563 entries lack a summary, example or cost (`web/doc-layout-gaps.tsv`).
- Returns, See also and C++ equivalents aren't required or rendered for every entry.
- Examples don't run in place.
