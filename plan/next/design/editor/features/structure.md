# Feature: semantic tokens, outline, folding, formatting

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantic tokens

`highlights() -> Vec<Highlight { span, kind, mods }>` covering identifiers by what they
resolve to: kinds `namespace, type, typeParameter, struct, enum, enumMember, interface
(trait), function, method, property (field), parameter, variable, keyword, number, string,
comment, operator`; mods `declaration, readonly (let), mutable (var), defaultLibrary (std),
lent`. The legend is fixed in `lsp.md` and append-only. Syntax-only tokens (keywords,
literals, comments) come from `syntax` and stay correct on broken code; resolved kinds come
from `names` and `body` and are absent for unresolved names. Sorted, non-overlapping,
multi-line tokens split per line by the LSP adapter.

## 2. Outline and folding

`outline()`: items with their nested members (struct fields, impl methods, enum variants),
from `items` with `syntax` fallback, so an item with a broken body still shows.
`folds()`: every indented block, multi-line bracket and comment run, from `syntax` only.

## 3. Formatting

`cpl-fmt` over `syntax`: refuses a file with `Error` nodes (no edits, no error), formats
`Missing` nodes as absent. Idempotent and lossless for comments (`fmt.idempotent`,
`fmt.comments-kept` on the corpus). Returns one edit set of minimal diffs.

## 4. Acceptance and budgets

Golden token dumps per kind; outline goldens for broken files; `fmt.*` checks. Tokens for a
500-line file p95 20 ms native, 60 ms wasm; folds and outline p95 5 ms.
