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
