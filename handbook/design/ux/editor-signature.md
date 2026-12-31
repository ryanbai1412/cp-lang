# Signature help

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | `plan/next/design/editor/features/signature.md` |

Signature help is the strip that appears while typing a call. It answers one question at a
time: "what goes *here*?" It is the hover card's parameter table, shown one row at a time and
following the caret.

## What good looks like

The contestant types `dijkstra(`. A strip appears above the line: the signature with `g` bold,
and under it one line: "any graph whose arcs carry a weight `w`, e.g. `Graph.directed(es)`".
They type `g, ` and the bold moves to `from`: "sources with their start distance: `[(s, 0)]`".
They type `[(s, 0)], ` and see the remaining parameters are all optional, each with its
default, and that `until:` is the one for a single target. They never opened the docs.

## Who uses it, and what they are asking

| Moment | The question |
|---|---|
| Opening a call | "what does it take, and in what order?" |
| On one argument | "what do I pass here? what type? an example?" |
| After the required ones | "what else *can* I pass? what are the defaults?" |
| A lambda argument | "what are the lambda's parameters and what should it return?" |
| Wrong so far | "which argument is the problem?" |

## Anatomy

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ dijkstra(g, **from: Seq<(V, W)>**, step = (+), until = …, hashed = false)  │  active parameter bold,
│                                                          -> Paths<V, W, A> │  typed; others name only
│ from   sources with their start distance; a vertex given twice keeps the   │  its meaning
│        smaller.            e.g. [(s, 0)]            here (Node, Int) pairs │  an example · solved type
│ optional: step · until · hashed                              2 of 5 ▸ docs │  what remains
└────────────────────────────────────────────────────────────────────────────┘
   dijkstra(g, │
```

- Only the **active parameter** shows its full type; the rest show names (and `= default`),
  so the strip stays one line for most std functions.
- The meaning line is the parameter's doc line, the same text as the hover table.
- An **example value** is shown for every parameter that has one.
- Solved generics appear as soon as earlier arguments fix them (`here (Node, Int) pairs`).
- Code is coloured; the strip sits above the line and never covers what is being typed; it
  moves below only when there is no room above.

## Worked examples

1. **First argument of a std function**: `dijkstra(│`: as above with `g` active:
   "any graph whose arcs carry a weight `w`; e.g. `Graph.directed(es)`", and, since the user's
   scope has a matching value, "in scope: `g`".
2. **A named argument out of order**: `dijkstra(g, [(s, 0)], until: │`: `until` is bold though
   it is fourth; "stop once a vertex with until(v) is settled; e.g. `v => v == t`".
3. **A lambda**: `xs.sort_by(│`: `key: T -> K` active, "what to sort by; e.g. `x => -x` for
   descending, `p => (p.y, p.x)` for two keys", `here T = Int`. Inside the lambda
   (`x => │`) the strip stays and says "return the key".
4. **Nested calls**: `max(f(│), 3)` shows `f`'s strip; moving the caret after `)` shows
   `max`'s. Always the innermost call containing the caret.
5. **A constructor**: `Graph.directed(│`: "edges as `(u:, v:)` or `(u:, v:, w:)` records, or a
   table of them; e.g. `[(u: 0, v: 1, w: 5)]`".
6. **The user's own function**: its signature and the doc comment's parameter lines if any;
   otherwise just names and types.
7. **An argument that is already wrong**: the active parameter's row turns into the error's
   first line ("this is `[V]List<V>`; needs weighted arcs"), with the fix; the strip and the
   diagnostic agree because they are the same data.
8. **All required arguments given**: the strip shows "optional: step · until · hashed"; typing
   a letter offers them by name (`editor-completion.md` example 6).
9. **Several signatures** (a function with two forms): "1 of 2" with ↑/↓; the form matching
   the arguments typed so far is chosen automatically.
10. **Too many arguments**: the strip says "`bfs` takes 2 arguments" on the extra one.

## Behaviour

| Action | Result |
|---|---|
| Type `(` after a callable, or `,` inside a call | strip opens |
| Ctrl+Shift+Space | opens it for the call around the caret |
| Move the caret between arguments | the active parameter follows |
| Type `name:` | the named parameter becomes active |
| `)` or Esc, or caret leaves the call | closes |
| Completion opens | both show: completion below the line, the strip above |
| Alt+↑/↓ | cycle signatures |
| Click the function name in the strip | opens its hover card, pinned |

## States

| State | What shows |
|---|---|
| The callee didn't resolve | no strip (the diagnostic explains) |
| Analysis running | the strip stays as it was; the active parameter follows the caret from syntax alone |
| A very long signature | parameters before the active one collapse to `…` |
| Narrow window | meaning line wraps; the example moves to its own line |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| S1 | Opens on `(` and `,`; follows the caret; innermost call | golden cursor cases (exist for the label) |
| S2 | The active parameter shows its type, meaning and an example | sweep over public std functions: each parameter has a doc line (doc lint, shared with hover H11) |
| S3 | Named arguments activate their parameter | golden |
| S4 | Bounded parameters say the need in plain words | shared with diagnostics D6 |
| S5 | The strip never covers the caret's line | browser test |
| S6 | Coloured, types as written, no internals | shared sweep with hover H2, H4 |
| S7 | Lambda parameters show the lambda's shape and an example | goldens for `sort_by`, `map`, `fold`, `partition_point` |
| S8 | Keys as VS Code | `editor-parity.mjs` |

## Prior art

- **VS Code parameter hints**: placement above the line, active-parameter bold, Ctrl+Shift+Space.
- **rust-analyzer / TypeScript**: active parameter documentation from doc comments.
- **IntelliJ parameter info**: shows all overloads, greys those that no longer fit.
- **Excel's formula bar**: the best-known "what goes here" strip; the reason each parameter
  gets a plain meaning and an example, not just a type.

## Gap from today (2026-12-31)

A plain-text label with the active parameter marked. No colours, meanings, examples, solved
types, optional-parameter list, lambda shapes or error merge. Std docs have no per-parameter
lines (the same gap as hover).

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review.
