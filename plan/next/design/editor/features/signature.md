# Feature: signature help

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Semantics

`FileApi::signature_at(at)` finds the innermost call whose argument list contains `at`
(between its `(` and its `)` or, when unclosed, the end of the statement) and returns
`Signature { label, params: Vec<Span-in-label>, active_param, docs, owner }`.

- `label` is the callee's declared signature, instantiated where the call already fixed type
  params (`T := Int`), unresolved ones left as declared.
- `active_param` counts top-level commas before `at`; a `self` receiver of a method call is not
  a parameter; past the last parameter it stays on the last.
- The callee comes from the typed tree's resolution: for a method call the candidate the
  checker chose; when several candidates still fit (arguments untyped yet), all of them, the
  first one being the checker's best by R08.1.4, and `active_signature` 0.
- A closure argument: signature help for the outer call stays while the cursor is in the
  closure's parameter list, and switches to an inner call inside its body.

## 2. Broken code and edge cases

Unclosed `(`; a trailing comma; nested calls (innermost wins); a call on an `Error` receiver
(no answer); a constructor `S(..)` or variant `V(..)` (fields as params); an operator call has
none; a `@free_form` plain call `f(x, ..)` shows the method form.

## 3. Acceptance and budgets

Golden cases `tests/editor/signature/` for each line of §1–2; replay: at each `(`/`,` typed in
a corpus solution, the answer names the callee the finished program resolves to in ≥ 98% of
sites. Native warm p95 15 ms; wasm p95 40 ms.
