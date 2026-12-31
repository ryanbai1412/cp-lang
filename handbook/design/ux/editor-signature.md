# Signature help

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Draft for Ryan's review |

Signature help answers "what goes in this argument?" while typing a call.

## What good looks like

In `dijkstra(g, |` the popup shows `dijkstra(g: G, from: Seq<(V, W)>, step: M = (+), ...)` with
`from` bold, and below it `from`'s one-line description: "(vertex, starting distance) pairs". A
labelled argument (`until: |`) bolds its parameter wherever it sits.

## Worked examples

1. `dijkstra(g, |`: `from` bold; under it "sources with their start distance; a vertex given
   twice keeps the smaller" and `from: Seq<(V, W)>` with `here W = Int`.
2. `dijkstra(g, [(s, 0)], until: |`: `until` bold even though it is the fifth parameter;
   "stop once a vertex with until(v) is settled".
3. `xs.sort_by(|`: shows `key: T -> K` with "e.g. `x => -x` for descending", because the
   question here is the lambda's shape.

**Is three enough?** Also needed: a nested call (`max(f(|), 3)` shows `f`'s help), a
constructor (`Graph.directed(|`), and a user function with a `///` doc.

## Rules

1. Opens on `(` and `,`, closes on `)` or Esc; never covers the line being typed.
2. The active parameter is bold and its own description shows under the signature.
3. A bounded type parameter shows its bound (`g: G` where `G: WeightedNext<V, W>`), as the
   reference's parameter table does.
4. Overloads (several signatures) are cycled with the arrow keys, best match first.
5. Code is coloured; types as written (`ux/editor-hover.md` rule 2).

## Prior art

- VS Code and TypeScript parameter hints; rust-analyzer's active-parameter docs.

## Gap from today (2026-12-31)

- No parameter description, no bounds, no colour; the label is plain text.
