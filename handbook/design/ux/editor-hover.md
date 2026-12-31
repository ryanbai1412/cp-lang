# Hover

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Draft for Ryan's review |

Hover answers "what is this, and how do I use it?" without leaving the code. It is read in a
glance mid-contest, so it shows the most useful lines first and stops there.

## What good looks like

Hover is the reference entry, laid out as a card: a glance at the top three lines answers
"what is this", and the rest is organised sections the reader scrolls when they want them.
Verbose is fine when every line helps and the sections make it scannable. The card is at most
60% of the window tall, scrolls inside, and keeps its links clickable.

**1. A std function: `dijkstra` in `let r = dijkstra(g, from: [(s, 0)])`**

```text
fn dijkstra(g: G, from: Seq<(V, W)>, step = (+), until = v => false, hashed = false)
    -> Paths<V, W, G.Arc>                                       here V = Node, W = Int
Shortest distances from each (vertex, start distance) pair, over non-negative weights.

Parameters
  g        any graph whose arcs carry a weight w: Graph.directed(es) over (u:, v:, w:) edges
  from     sources with their start distance; a vertex given twice keeps the smaller
  step     how a path's cost grows by one arc: + (sum, default), max (bottleneck path)
  until    stop once a vertex with until(v) is settled (single target: until: v => v == t)
  hashed   hash maps instead of dense tables, for unbounded states like (Int, Int)

Returns Paths: r[v] or r.dist[v] distance (?W) · r.back[v] previous step · r.path(v) the route
        · r.iter() reached vertices in settling order

Example
  domain V = 0..3
  let es: [0..3](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 5), (u: 0, v: 2, w: 1), (u: 2, v: 1, w: 2)]
  let r = dijkstra(Graph.directed(es), from: [(V(0), 0)])
  r[1]          // Some(3): 0 → 2 → 1 beats the direct edge of 5
  r.path(V(1))  // Some([0, 2, 1])

cost O((n + m) log m) · empty from: every distance None · traps a negative weight
Related bfs (unweighted) · bfs01 (0/1 weights) · dial (small int weights) ·
        bellman_ford (negative weights) · floyd_warshall (all pairs) · recipe: grid shortest path
Docs ↗ · Source ↗
```

**2. A field of a std type: `dist` in `r.dist[v]`**

```text
Paths.dist: [V]?W                                              here [Node]?Int
The distance to each vertex: Some(d), or None if no source reaches it (or the search stopped
at until first).
Read it as r[v] (same thing) or r.dist[v] ?? -1 to print unreachable as -1.
field · O(1) to read (a stored table, filled by the search)
Other fields of Paths: back (previous step on a shortest path) · order (settling order, via iter)
Paths ↗
```

**3. A local whose type is the surprise: `best` in `let best = r[t]`**

```text
let best: ?Int                                                 Optional: Some(x) or None
From r[t] (Paths.get): None when t is unreachable.
Use it as   best ?? -1   (default)   ·   best!   (trap if None)   ·   if let d = best: ...
```

**Is three enough?** No: hover targets come in about ten kinds and each answers a different
question. Three cover the shape; every kind needs one golden case:

| Hovered | Shows (beyond the signature line) |
|---|---|
| std function | example 1 |
| std type | summary, fields with one line each, the 3-5 most used methods, example, related types |
| field | example 2 |
| method | as a function, plus "on `Paths`" and the receiver's instantiated type |
| local or parameter | example 3: type as written; how to use an optional, domain index or lent view |
| user function | its signature, its own `///` doc, the inferred costs if known |
| domain | its range (`0..n`, `n` from line 3), what indexes it, how to get an `Int` (`.ord`) |
| keyword or operator (`?`, `??`, `!`, `@memo`, `lends`) | a one-paragraph explanation and link to the guide |
| std module in `use` | its purpose and start-here items |
| literal or collection literal | the type it was given here (`[(u:, v:, w:)]` → `[0..3](u: V, v: V, w: Int)`) |

## Rules

1. **Signature first, as code**, coloured by the editor's grammar; long parameter lists fold to
   the ones that matter (required, then `...`).
2. **Types as written**, instantiated where the call solved them (`V = Int`); a generic's
   declared name otherwise; never `T0`, `_3` or a module path.
3. **The hovered name's own doc**: a field or method shows its own line; never its parent's.
4. **The reference entry, as a card** (`ux/docs-reference.md`): signature, summary, then
   labelled sections (Parameters, Returns with the fields it gives, Example, facts, Related).
   The first three lines stand alone; the card scrolls within 60% of the window.
5. **Examples are real programs**: several lines with setup, each result commented with why,
   not one compressed expression.
6. **Related items** (the std `see:` fact): neighbours by problem ("negative weights →
   `bellman_ford`") and the recipes that use the item.
7. **Instantiation is shown**: the `here V = Node, W = Int` line for a generic call or field.
8. **Links are right or absent**: a std name links its own entry; a name that is the item's own
   member stays code.
9. **Math as math** (KaTeX MathML); never raw TeX.
10. **Stable**: hover never flickers on half-typed code; it shows the last good answer or
   nothing, never an internal error.

## Prior art

- rust-analyzer: signature block, then docs; "Go to" links; instantiated generic arguments on
  hover of a call.
- TypeScript in VS Code: the type as the program writes it, instantiated at the use.
- Kotlin/IntelliJ quick docs: summary first, full doc on demand.

## Gap from today (2026-12-31)

- A field showed `[T0]?T1` (fixed locally: declared names) and its struct's whole doc (fixed
  locally: only the hovered name's own doc).
- Hover code was plain text (fixed locally: coloured by `cpHighlight`).
- `back` in `Paths`'s doc linked to `std/range`'s `back` (open: own members must not autolink).
- No instantiated `V = Int` line; no Parameters, Returns-fields or Related sections; examples
  are single compressed lines from `example:` facts.
- Std docs have no `see:` fact; related items exist only as prose links.
- No golden hover per target kind; `web/tests/intelligence.mjs` checks content, not layout.
- `Paths`'s doc opens with `O(n) memory.` before saying what it is (std doc order).
