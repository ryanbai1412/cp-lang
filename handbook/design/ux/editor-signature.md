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
   descending, `p => (p.y, p.x)` for two keys", `here T = Int`. The strip disappears
   as soon as the contestant starts writing the lambda.
4. **Nested calls**: `max(f(│), 3)` shows `f`'s strip; `max(f(x), │)` shows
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
| Start an argument after `(` or `,` on the same line | show the strip if there are parameters to show and Automatic parameter hints is on |
| Ctrl+Shift+Space | request help inside the call, even with automatic hints off |
| Start writing the expression, continue on a new line or leave the editor | clear the strip immediately, without waiting for a reply |
| Type `name:` at the start of an argument | show the matching parameter below the line when automatic hints are on, even out of order. No automatic hint for an unknown label. Ctrl+Shift+Space still works on demand |
| `)` or Esc, or caret leaves the call | closes |
| Completion opens | show both only if there is room; automatic help yields first, per [key ownership](editor-editing.md#who-gets-the-key) |
| Alt+↑/↓ in the focused strip | cycle signatures; in code these keys move lines |
| Click the function name in the strip | opens its hover card, pinned |

## States

| State | What shows |
|---|---|
| The callee didn't resolve | no strip (the diagnostic explains) |
| Analysis running | no stale strip from a previous argument |
| The label has no parameters, e.g. `struct State` | no strip; the declaration is still available on hover |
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

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What the strip must do |
|---|---|---|
| **Editing an old call** | cursor moved back into `dijkstra(g, from: …)` to add `until:` | opens on Ctrl+Shift+Space or on typing `,`; shows which optional arguments are *not yet passed*, each one Tab away |
| **Indexing** | `dist[` | the same strip for an index: "expects `Node`; you have `Int` → `Node(i)`", which prevents the wrong-index-space error before it is written |
| **Type arguments** | `read<`, `Mat<`, `Graph<` | the strip lists the type parameters with what each means and an example |
| **Record and struct literals** | `Edge(` or `(u: …` | fields as parameters, with which remain |
| **A long lambda argument** | the argument spans ten lines | no outer strip inside the body; a nested call gets its own strip |
| **Wrong count or order** | too many arguments, or two swapped | the extra or mismatched argument is marked in the strip with the reason, live, before the error squiggle appears |
| **Operators as arguments** | `step: ` | shows the accepted forms: `(+)`, `max`, a lambda |

### Further improvements

1. **Candidates from scope.** Under the active parameter, list the names in scope whose type
   fits ("fits: `g`, `rev`"), each insertable. It is the bridge between signature help and
   completion, and usually the answer.
2. **The return, on closing.** When `)` is typed the strip shows "→ `Paths<Node, Int>`" for a
   moment before closing, so the user knows what they now hold.
3. **Remembers its size.** Expanded or one-line is a setting, and the last choice persists.
4. **Never covers the line being typed or the completion menu**; it sits above the call and
   flips below only when there is no room.
5. **Named-argument conversion.** A quick action on a call: "name the arguments", for
   readability after the fact.

### New rules

| # | Rule | Check |
|---|---|---|
| S9 | The strip opens for indexing, type arguments and record literals as well as calls | API test per form |
| S10 | In an existing call, unpassed optional parameters are listed and insertable | browser test |
| S11 | The strip never overlaps the caret line or the completion menu | browser layout test at three window sizes |

## Gap from today (2026-12-31)

A plain-text label with the active parameter marked. No colours, meanings, examples, solved
types, optional-parameter list, lambda shapes or error merge. Std docs have no per-parameter
lines (the same gap as hover).

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
