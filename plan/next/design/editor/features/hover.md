# Feature: hover

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantics

`FileApi::hover(at)` answers for the token that touches `at` (`core.md`: a cursor at the end
of an identifier belongs to it). It returns `Hover` (`core.md` §8):

| Under the cursor | `title` (one line, CP Lang syntax) | `ty` | `docs` |
|---|---|---|---|
| local or parameter | `let x` / `var x` / `x: T` (param), with `lent` when ownership marks it lent | the local's type after inference, domain included (`[0..n]List<Int>`) | none |
| fn name (declaration or call) | the signature as declared, generics and bounds included | at a call: the instantiated signature (`T := Int`) | the doc comment |
| method call `a.f` | the chosen candidate's signature and its owner (`impl Seq for Range`, `extension in mod x`) | instantiated | doc comment |
| type, struct, enum, trait name | the declaration head with fields count/variants | none | doc comment |
| core type (`Int`, `Raw`) | `type Int` | none | its doc in `crates/cpl-driver/src/builtin.doc` |
| field | `field: T` of `Struct` | instantiated by the receiver | doc comment |
| literal | none, unless it has an inferred non-default type (`5` as `Mod`) | the type | none |
| keyword, operator | operator: the trait method it calls (`Add.add` of `Mod`) | instantiated | that method's doc |

`card` is the doc in parts (summary, the rest of the prose, each parameter with the type and
default its head writes and its `param` line, up to three examples, the stated facts, the
`see:` entries): what a client lays out as labelled sections. It is absent for a name with
no doc and no parameters.

`notes` will carry the costs and checks of the cursor's expression; it is empty in the first
release. `decl` is the hovered name's declaration when it resolved.

## 2. Facts read

The typed node at `at` (`body(item)` node map), its resolution (`DeclRef` from `names` or the
chosen method candidate recorded by `body`), the declaration's doc comment from `syntax`,
types printed by the checker's one printer. Never `word_at`, never a re-resolution in `cpl-api`.

## 3. Broken code

On an `Error` type: `title` and `docs` still come from the resolution when the name resolved;
`ty` is absent. On an unresolved name: no hover (the diagnostic says why). Inside `Missing`:
no hover.

## 4. Edge cases

Shadowed locals (the binding in scope at `at`); a generic fn's own type params (`T` shows its
bounds); a closure parameter (inferred type); a name in a `use` line (the module or item);
std items (title and docs from the embedded std); trait default methods (owner is the trait,
`ty` instantiated for the receiver); an ambiguous method call (E0701): hover lists both.

## 5. Acceptance and budgets

Golden cases `tests/editor/hover/` per row of §1 and §4; `corpus.hover-types`.
Budget: requirement `editor.hover-latency`.
