# Learner and contest UX design

| | |
|---|---|
| Kind | Design |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31): the best UX we can find, from first principles and prior art; each spec ends with its gap from today |
| Describes | every surface a learner or contestant touches in the browser and editors: `web/`, `crates/cpl-lsp` presentation, `editors/` |

The journeys (`handbook/product/journeys.md`) say which moments matter; they don't say what a
good hover, search result or reference entry looks like. Without that, each surface drifts on
its own: one hover in polish pass 2 showed `Paths.dist: [T0]?T1`, the whole `Paths` doc for one
field, `back` linked to an unrelated page, and code with no colour. This document maps every
surface, and `ux/` holds one short spec per surface that says what it is for and how it looks.

## What good looks like

A contestant meets one item, say `dijkstra`, in five places: search, its reference entry,
hover, completion and an error. Each answers the question they brought there, in the same
words and order: what it is, how to call it, what it costs, what can go wrong. Code is coloured
as the editor colours it, every std name is a link, math reads as math, and nothing shows the
compiler's internals (`T0`, `g.impl`, module paths). A learner who knows C++ or Python never
needs to know our name for a thing to find it.

## How it works

1. **Journeys rank surfaces.** A surface on a contest-time path (hover, completion, errors,
   search) is polished before one a learner meets once.
2. **One spec per surface** (`ux/*.md`): the questions a user brings, content order, formatting,
   states (loading, empty, error, phone), one good and one bad example, and its rules.
3. **Shared presentation.** An item's content order is defined once, by the reference entry
   (site/R4); hover, completion and search results are cuts of it, never a second layout.
4. **Rules become checklist rows with checks.** Each spec's rules join
   `handbook/guidelines/site-checklist.md` (or `editor-checklist`, rows `ed/R*`, when the editor
   rules outgrow it) with a browser test, a lint or a golden. A rule with no check is marked
   `review`.
5. **Polish passes test the specs** (`research/polish/PROTOCOL.md`). A finding either fixes the
   code or changes the spec; a new kind of finding adds a rule.

---

# Reference

## Surface map

| Surface | Spec | Journey | Main checks today |
|---|---|---|---|
| Hover | `ux/editor-hover.md` | J2, J5 | `web/tests/intelligence.mjs`, `crates/cpl-api` hover tests |
| Completion and auto-import | `ux/editor-completion.md` | J5 | `web/tests/intelligence.mjs`, `cpl-lsp` transcripts |
| Signature help | `ux/editor-signature.md` | J5 | `crates/cpl-api` signature tests |
| Diagnostics and quick fixes | `ux/editor-diagnostics.md` | J5, J7 | conformance cases, `handbook/guidelines/errors-checklist.md` |
| Editing keys, Find, Format | `ux/editor-editing.md` | J5 | `web/tests/editor-parity.mjs` (site/R23) |
| Run, input, output, C++, Share | `ux/editor-run.md` | J6, J9 | `web/tests/*` browser suites |
| Search | `ux/docs-search.md` | J2, J5 | `web/tests/search-quality.mjs`, `search-tasks.mjs` (site/R18) |
| Reference entry and module page | `ux/docs-reference.md` | J2, J5 | `web/scripts/gen-ref.mjs` (site/R4, R22, R24-R26) |
| Guides, Learn, recipes, practice | `ux/docs-learn.md` | J2 | `web/scripts/gate.mjs` (site/R1, R19) |
| C++/Python idiom table | `ux/docs-idioms.md` | J2 | `search-quality.mjs` alias queries |
| Settings: keymap, theme, font, editor options, everywhere | `ux/site-settings.md` | all | none yet |
| Site shell: navigation, loading, theme, phone | `ux/site-shell.md` | all | site/R7, R11, R14, R17 |

## Shared rules

- **One item, one shape.** Summary, example, signature, facts (cost, empty, traps), See also, in
  that order everywhere; a surface shows a prefix of it.
- **Types as written.** `?Int`, `[n]T`, `(A, B)`, a generic's declared name (`V`); never `T0`,
  `_3`, `std.optional.Optional`, `g.impl`.
- **Code is coloured** by the editor's grammar (`cpHighlight`) wherever it appears.
- **Std names link** to their entry (site/R24); a name that is the item's own field or method
  stays code or links within the item, never to another module's same-named item.
- **Access cost is visible.** Wherever a member appears (completion row, hover, reference
  entry, search result), it says what reading it costs: "field · O(1)" for a stored field,
  the method's `cost:` for a call ("`path(t)` · O(path length)", "`tight(g)` · O(n + m)"),
  and a copy or allocation is named ("copies: O(n)"). A member read without parentheses that
  does work (a computed property) is marked as one, so it never passes for a field. Costs come
  from the std `cost:` fact; a member without one is a site/R26 gap.
- **Math reads as math** (KaTeX where HTML renders; plain `O(n log n)` in plain text); raw TeX
  never shows.
- **No dead ends.** Every surface links on: hover to its entry, an error to its explanation, a
  search miss to the idiom table.

## Changes

- 2026-12-31: written after the polish-pass-2 hover findings; Ryan asked for surface specs.
