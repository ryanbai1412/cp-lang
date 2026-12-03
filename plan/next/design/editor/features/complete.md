# Feature: completion

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Contexts

`FileApi::complete(at)` classifies the cursor from the syntax tree, then lists candidates:

| Context (syntax at `at`) | Candidates |
|---|---|
| after `recv.` or `recv.pre` | members by the method-lookup rule (spec R08.1.4): inherent methods and fields, methods of traits in scope that the receiver's type implements, then extension fns whose `self` the receiver fits; a member shadowing an extension fn hides it |
| identifier in an expression | locals in scope (innermost first), params, fns and items of the module, imported items, std prelude |
| type position (`: T`, `<T>`, `-> T`) | types, traits (in bounds), type params in scope |
| `use` path | modules, then items of the module |
| struct literal field `S { f` | fields of `S` not yet given |
| `match` arm pattern | variants of the scrutinee's enum not yet covered |
| statement start | the above plus keywords valid there |
| inside a string, comment or number | nothing |

The receiver's type comes from the typed tree; when the receiver is `Error`, the result is
empty (no guess).

## 2. Item shape

`Completion { label, kind, detail, insert, edits, docs, sort }`: `detail` is the signature or
type in one line, `insert` replaces the identifier prefix range, `edits` holds extra edits (an
added `use` line for an unimported std item, `Safety::Safe`), `docs` the first doc paragraph,
`sort` the rank. No snippets in the first release (`lsp.md` §6).

## 3. Ranking

Lexicographic key: prefix match (exact case, then case-insensitive, then subsequence); context
fit (a member whose result fits the expected type of the hole ranks first, from the checker's
expected type at `at`); scope distance (local, module, import, std); kind (fields and inherent
before trait, before extension); then label. Deterministic.

## 4. Broken code

The contexts must work in the recovery states of `recovery.md` §3: `a.` with nothing after,
`a.` before a newline whose next line is valid, `f(x, ` unfinished, a prefix inside an
unclosed bracket. The typed tree keeps the receiver's type even when the member access itself
is `Missing` (R4).

## 5. Precision

Every label is a name legal at the cursor, and inserting it yields no `E0201` there
(`api.complete-legal`, 100%); locals and params in scope are always offered; an empty prefix
never offers a non-identifier label (today 108 of 477 are, such as `$memo(array)`).

## 6. Acceptance and budgets

Golden cases `tests/editor/complete/` per context; `corpus.completion-replay`: replaying corpus
solutions, the identifier the author typed next is among the candidates at each `.` and
identifier start in ≥ 98% of sites, median rank ≤ 3. Native warm p95 20 ms; wasm p95 60 ms;
at most 200 items returned, `isIncomplete` when cut.
