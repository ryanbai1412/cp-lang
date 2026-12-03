# Feature: diagnostics

> Status: draft for review (2026-12-03). Part of `../README.md`. Builds on
> `plan/next/design/diagnostics.md` (one error per root cause, poison, fixes, rendering);
> this document fixes what the editor shows and when.

## 1. Semantics

`FileApi::diagnostics(depth)` returns `cpl_diag::Diagnostic`s for one file.

- `Depth::Syntax`: the file's `syntax` diagnostics (`E00xx`, `E01xx`).
- `Depth::Full`, a closed list of stages, in this order: syntax; items and names (`E02xx`,
  item-level `E06xx`); body checking (`E03xx`); ownership on bodies without type errors
  (`E04xx`); lints at their `cp.toml` levels, only for items whose bodies check. Never link,
  ownership lowering, optimization or a backend: those run only for `run`, and their errors
  (`E05xx`, link-time instance errors) are reported by `ProgramApi`, not as file diagnostics.
- Diagnostics in a file come from that file's items only. An error in an imported module is
  shown in that module's file, plus one `E0207`-style note at the `use` in the importing file
  when the import itself cannot be read.
- Sorted by `(span.start, code)`; no two equal; one per root cause (`diag.one-per-cause`).
- The program-level check (`api.diag-same-as-program`): for every check case,
  `Full` diagnostics of the root equal the front-half diagnostics `program(root)` reports,
  so the editor and `cpl check` cannot disagree.

## 2. Facts read

`syntax(file).errors`, `items(file).diagnostics`, per item `body(item).diagnostics` and
`generic(item).diagnostics`, lint results per item. Spans are item-relative in the answers and
made absolute by `spans(item)` (`core.md` R1). Nothing is recomputed to produce the list.

## 3. Fixes

A fix is an `EditSet` with `Safety::Safe` (applying it removes the diagnostic and introduces
none, checked by `edit.fix-applies` on every case that has one) or `NeedsChoice` (several
valid edits, such as which import to add; one action per choice, none preferred). A fix never
edits another file in the first release.

## 4. Messages

Messages are the registry's (`cpl_diag` codes), one sentence, naming the user's types with the
checker's one printer; notes and help as `diagnostics.md` §6 renders them. `code_page(code)`
gives `https://cp-lang.org/errors/<code>`; every code has a page (`diag.code-pages`).

## 5. Edge cases

- A file that does not parse at all: syntax diagnostics only, no body diagnostics from damaged
  items (their bodies are `Missing`), later items still checked.
- An error inside a generic body: reported once at the generic body, never per instance.
- A program with no `main` in an untitled document: no diagnostic (a library file is valid);
  `cpl/run` reports it.
- Lints on a file with type errors: none for the items that do not check.
- Duplicate items: one diagnostic at the second, label at the first, both still navigable.

## 6. Acceptance

`api.diag-same-as-program` (all check cases), `api.diag-spans-in-file` and
`recover.mutants` (no panic; spans valid), golden cases `tests/editor/diagnostics/`
(one per code with a fix, plus §5), `edit.fix-applies`, `diag.code-pages`.

## 7. Budgets

Native warm, keystroke inside a body to full list, 500-line file: p95 30 ms. Wasm: p95 150 ms
for 200 lines (fixed by `bench.editor-keystroke`, `core.md` §4).
