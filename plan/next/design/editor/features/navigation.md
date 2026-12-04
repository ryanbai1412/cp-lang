# Feature: navigation, references, highlights, rename

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantics

- `declaration_at(at) -> Option<DeclRef>`: the declaration the name under the cursor resolves
  to; a declaration name resolves to itself. Method calls go to the chosen candidate; a trait
  method called through a bound goes to the trait's declaration. A std declaration's
  `DeclRef::at` is in std's module text (`std/graph.cp`), which `Snapshot::source` reads;
  `cpl lsp` in the browser answers it as `file:///std/graph.cp` (lsp.md §3), where the site
  shows the item's docs, and natively answers nothing while std is embedded, not a file. A
  library root has no text (`DeclRef::at` is none): the browser answers root `std` as std's
  directory `file:///std/`, where the site shows std's docs index, and natively nothing.
- `uses(decl) -> Vec<Use>` (`core.md` §8): every name that resolves to `decl` across the
  snapshot's files, including the declaration (`UseKind::Decl`), reads and writes
  (`Read`/`Write`, for highlights). Trait methods: the trait declaration, every impl's method
  and every call resolved to any of them are one rename group.
- `name_at(at) -> Option<(Range, DeclRef)>` for prepare-rename; refuses std and library
  declarations (`RenameError::NotInWorkspace`).
- `rename(decl, to) -> Result<EditSet, RenameError>`: checks `to` is an identifier and not a
  keyword (`InvalidName`), that no use would resolve to a different declaration afterwards and
  no declaration in a scope would collide (`Conflict { at }`), then edits every use. `decl`
  from an older revision is resolved again by `DeclId`: for `rename` a missing one is
  `Stale`, for every other call it answers empty (`core.md` §3a).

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

`corpus.rename` (rename and back yields the original text on corpus programs, the
program still checks with the same diagnostics), golden cases `tests/editor/navigation/`.
Budgets: requirements `editor.hover-latency` (definition) and `editor.navigation-latency`
(references, rename).

## 5. Status

Built: `FileApi::rename` (`crates/cpl-api/src/workspace/rename.rs`) and LSP `prepareRename`/
`rename`. A rename edits the uses the name index records in every workspace file, then tries the
renamed files on a fork of the snapshot's database and keeps the edit only if every name pairs
one to one with the old program's and the diagnostics' codes are unchanged; anything else is
`Conflict` at the first difference. `RenameError` adds `Internal` for a compiler failure on the
renamed program; `Conflict` carries only `at`. Replay: `corpus.rename` (`editor_replay.rs`),
see Open below.

An argument's label names its parameter (`Resolution::Param`) or, in a constructor, its field,
when the label is the parameter's name; a param renamed renames the labels of its calls.

A struct's, a domain's or an alias's name written in a fn's signature, a struct's field types,
an impl's header or a body's annotation is a name too: type conversion records it
(`TyCx::seen`, a `TypeName`), a signature keeps it in `FnDecl::type_names`, a struct in
`StructDecl::type_names`, an impl in `Decls::impl_type_names`, and a body as
`Resolution::Type`. A domain's name read as a value
(`for g in Group`, `V.first!`, `[V]`, `x in V`, `V(x)`) resolves to `TypeRef::Domain`; the
index keys a top-level domain's uses to its `domain` line. A token the checker reads twice
records the same fact once; two different facts for one token stay a bug.

An alias names itself, not the type it stands for (`TypeRef::Alias`), in a type and in a call
(`Z(x)` of `type Z = Mod<p>`).

A type the top level makes under a name, `Z` of `type Z = Mod(p)` or `E` of the product
`domain E = (u: V, v: V)`, is no `Ty::Dom`; decls keeps the statement making it
(`Decls::top_types`), a type writing it records `TypeName::Made` and resolves to
`TypeRef::Made`, and the index keys it to that statement. `Mod` of `type Z = Mod(p)` names the
struct (golden `tests/editor/hover/made-types.cp`). A fn body's own such type has no item: its
binder records `Resolution::BindsType`, a type writing it `TypeName::Body` (`TypeRef::Body`), and
the index keys both to the `DeclKey::Local` of that binder, and the fact's `item_kind` says it
is a type (highlight, completion). Each domain a product writes,
`V` of `(u: V, v: V)`, names that domain (golden `tests/editor/hover/body-types.cp`).

A type renamed to a lower-case name is refused where a use would then parse otherwise
(`Dsu<v>()` reads as `<` and `>`); the replay renames a type to a capitalised name.

Open: a type name in a position no conversion above records is not a name yet, so renaming
it is refused as a conflict, never done partly. 81 of 81 corpus declarations rename and back.
