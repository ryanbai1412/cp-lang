# Hover

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Draft for Ryan's review |

Hover answers "what is this, and how do I use it?" without leaving the code. It is read in a
glance mid-contest, so it shows the most useful lines first and stops there.

## What good looks like

Hovering `dijkstra` in `let r = dijkstra(g, [(0, 0)])`:

```text
fn dijkstra(g: G, from: Seq<(V, W)>, ...) -> Paths<V, W, G.Arc>      ← coloured, one line, folded params
   with V = Int, W = Int                                              ← what this call solved, as written types
Shortest distances from (vertex, start distance) pairs.               ← the summary line, nothing else of the prose
dijkstra(g, [(0, 0)]).dist[3]  // Some(7)                             ← first example, coloured
cost O((n + m) log n) · traps never                                   ← facts on one line, math rendered
Docs ↗  ·  Source ↗                                                   ← links
```

Hovering a field `r.dist` shows `Paths.dist: [V]?W` (here `[Int]?Int`) and the field's own
line, never its struct's whole doc. Hovering a local shows `let r: Paths<Int, Int, Arc>`.

## Rules

1. **Signature first, as code**, coloured by the editor's grammar; long parameter lists fold to
   the ones that matter (required, then `...`).
2. **Types as written**, instantiated where the call solved them (`V = Int`); a generic's
   declared name otherwise; never `T0`, `_3` or a module path.
3. **The hovered name's own doc**: a field or method shows its own line; never its parent's.
4. **Prefix of the reference entry** (`ux/docs-reference.md`): summary, first example, facts;
   at most ~10 lines, the rest behind the Docs link.
5. **Links are right or absent**: a std name links its own entry; a name that is the item's own
   member stays code.
6. **Math as math** (KaTeX MathML); never raw TeX.
7. **Stable**: hover never flickers on half-typed code; it shows the last good answer or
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
- No instantiated `V = Int` line for a call; the whole prose shows, not just the summary.
- `Paths`'s doc opens with `O(n) memory.` before saying what it is (std doc order).
