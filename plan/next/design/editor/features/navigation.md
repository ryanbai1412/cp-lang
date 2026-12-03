# Feature: navigation, references, highlights, rename

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantics

- `declaration_at(at) -> Option<DeclRef>`: the declaration the name under the cursor resolves
  to; a declaration name resolves to itself. Method calls go to the chosen candidate; a trait
  method called through a bound goes to the trait's declaration.
- `uses(decl) -> Vec<(FileId, Span, UseKind)>`: every name that resolves to `decl` across the
  snapshot's files, including the declaration (`UseKind::Decl`), reads and writes
  (`Read`/`Write`, for highlights). Trait methods: the trait declaration, every impl's method
  and every call resolved to any of them are one rename group.
- `name_at(at) -> Option<(Span, DeclRef)>` for prepare-rename; refuses std and library
  declarations (`RenameError::NotInWorkspace`).
- `rename(decl, to) -> Result<EditSet, RenameError>`: checks `to` is an identifier and not a
  keyword (`InvalidName`), that no use would resolve to a different declaration afterwards and
  no declaration in a scope would collide (`Conflict { at }`), then edits every use. `decl`
  from an older revision is resolved again by `DeclId`; gone means `Stale`.

## 2. Facts read

`names` resolutions per item and the body resolutions recorded by `body` (locals and methods);
a per-snapshot index `uses_of(DeclId)` built from them as a query over all files (incremental
per item). No text search.

## 3. Broken code and edge cases

Names inside items with type errors still resolve (resolution precedes checking); unresolved
names are no use of anything. Shadowing; a local captured by a closure; struct fields in
literals, patterns and access; enum variants in patterns; names in `use` lines; a rename to a
name that a nested scope already uses (Conflict); a declaration inside a generic body;
renaming a std name is refused.

## 4. Acceptance and budgets

`edit.rename-roundtrip` (rename and back yields the original text on corpus programs, the
program still checks with the same diagnostics), golden cases `tests/editor/navigation/`.
definition p95 10 ms; references and rename on a 2 000-line workspace p95 50 ms native,
150 ms wasm.
