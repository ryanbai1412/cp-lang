# Feature: semantic tokens, outline, folding, formatting

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantic tokens

`highlights() -> Vec<Highlight>` (`core.md` §8). Kinds and modifiers are `lsp.md` §8's
legend; only names get tokens, by what they resolve to, and an unresolved name gets none;
full document only. Sorted, non-overlapping, multi-line tokens split per line by the LSP
adapter.

Built: `FileApi::highlights` (`crates/cpl-api/src/highlight.rs`) and LSP `semanticTokens/full`.
A name's kind comes from its index entry: the key's own kind, or for an item what
`Indexed::item_kind` says it is; `declaration` marks a name that declares, `defaultLibrary` one
naming a std declaration; `readonly` a variable `let` bound and `mutable` one `var` declared,
at every name of it (a `mut` lend is neither). Open: a queued token job is answered at its
revision rather than dropped on the next edit as `lsp.md` §6 says.

## 2. Outline and folding

`outline()`: items with their nested members (struct fields, impl methods, enum variants),
from `items` with `syntax` fallback, so an item with a broken body still shows.
`folds()`: every indented block, multi-line bracket and comment run, from `syntax` only.

## 3. Formatting

`FileApi::format` (`cpl-fmt` over `syntax`, inside `cpl-api`): refuses a file with `Error` nodes (no edits, no error), formats
`Missing` nodes as absent. Idempotent and lossless for comments (`fmt.idempotent`,
`fmt.comments-kept` on the corpus). Returns one edit set of minimal diffs.

## 4. Acceptance and budgets

Golden token dumps per kind; outline goldens for broken files; `fmt.*` checks. Budget: requirement
`editor.complete-latency` (tokens, outline, folds).
