# Completion and auto-import

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Draft for Ryan's review |

Completion answers "what can I write here?" and saves typing. It must offer only what compiles
(decision 513), best first, and never cost more keystrokes than it saves.

## What good looks like

Typing `xs.so` offers `sort`, `sort_by`, `sorted` with their one-line summaries; `Enter`
accepts `sort(` and opens signature help. Typing `two_co` at the top level offers `two_color`
from `std.graph`, and accepting it adds `use std.graph.{two_color}` (or extends an existing
`use std.graph.{...}`). Typing `lower_bound` offers `first_ge` labelled "C++ lower_bound".
`use std.` offers modules; `use std.graph.` offers that module's public names.

## Rules

1. **Only what the checker accepts** at the cursor; never a member that doesn't resolve.
2. **Rank by likelihood**: type-specific members before blanket ones, used-in-file names
   before the rest of std, exact prefix before fuzzy.
3. **Auto-import** for every public std name after two typed letters; the edit merges into an
   existing `use` line.
4. **Foreign names find ours**: an idiom alias (`lower_bound`, `Counter`) offers the CP Lang
   item, labelled with the alias.
5. **Detail = type + summary**; the docs panel is hover's content (`ux/editor-hover.md`).
6. **Snippets** for calls with required arguments; tab moves through them; an accepted
   snippet keeps its import edit.
7. **Keys as VS Code**: Ctrl+Space opens, Tab/Enter accept, Esc closes; no popup while typing a
   number or inside a string or comment.

## Prior art

- rust-analyzer: flyimport (auto-import on completion), postfix completions (`.if`, `.match`).
- VS Code TypeScript: auto-import with module shown in detail; ranked by relevance.
- IntelliJ: ranks by usage statistics and expected type.

## Gap from today (2026-12-31)

- Foreign-name completion (rule 4) doesn't exist; aliases live only in search.
- Ranking by expected type and in-file usage doesn't exist.
- Postfix completions (`.dbg`, `.max!`) are an open idea.
