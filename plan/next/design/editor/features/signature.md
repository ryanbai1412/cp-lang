# Feature: signature help

> Status: built (2026-12-03): `FileApi::signature_at`, `textDocument/signatureHelp`, golden cases `tests/editor/signature/`. A constructor `P(..)` resolves to `Resolution::Type`, or to its `new` when `P` has one; a variant `V(..)` shows its payload's fields. Overloads of a fn's name follow the one the call resolves to; a call no overload takes yet resolves to `Candidates` and shows them all. Replay: `corpus.signature-replay` (`editor_replay.rs`): of 208 calls, 99.5% show the finished call's signature when cut, 97.6% as the active one. Part of `../README.md`.

## 1. Semantics

`FileApi::signature_at(at)` finds the innermost call whose argument list contains `at`
(between its `(` and its `)` or, when unclosed, the end of the statement) and returns
`SignatureHelp` (`core.md` §8).

- `label` is the callee's declared signature, instantiated where the call already fixed type
  params (`T := Int`), unresolved ones left as declared.
- `active_param` counts top-level commas before `at`; a `self` receiver of a method call is not
  a parameter; past the last parameter it stays on the last.
- The callee comes from the typed tree's resolution: for a method call the candidate the
  checker chose; when several candidates still fit (arguments untyped yet), all of them, the
  first one being the checker's best by R08.1.4.
- `active_signature` is the first of those that can take the argument at `at`, which the `(` or
  `,` before it says is coming: by its label, its position, a rest parameter, or, with no label
  written yet, a label-only parameter; the first when none can. A head that writes no
  parameter list (a block struct, a type converted to) can take any.
- A closure argument: keep the outer signature in the parameter list and on the `=>` line.
  On subsequent lines in the body, including blank lines, show only the signature of a
  call being written inside it. Resume the outer signature at the next argument.

## 2. Broken code and edge cases

Unclosed `(`; a trailing comma; nested calls (innermost wins); a call on an `Error` receiver
(no answer); a constructor `S(..)` or variant `V(..)` (fields as params), followed by `S`'s
other way to build one: its `new`s after a conversion `S(x)`, and `S` after a `new` when a `new`
taking nothing makes `S(x)` a conversion; a member conversion `D.m(x)` shows `m`'s struct, and
takes exactly one value; a call of a type converts to it (R07.8.1): a core type or domain
shows its head, an alias its head then the struct it names, with that struct's `new`s
(golden `builds.cp`); an operator call has none; a `@free_form` plain call `f(x, ..)` shows the method form.

## 3. Acceptance and budgets

Golden cases `tests/editor/signature/` for each line of §1–2; replay: at each `(`/`,` typed in
a corpus solution, the answer names the callee the finished program resolves to in ≥ 98% of
sites. Budget: requirement `editor.hover-latency`.
