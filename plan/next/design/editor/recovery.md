# Recovery: what each stage keeps from a broken file

> Status: draft for review (2026-12-03). Part of `README.md`. Reviewed by the checker owner
> and from the editor user's side. Builds on `syntax.md` §3, `diagnostics.md` ("Poison, don't
> guess") and `check.md` §4b.

## 1. Why this is the editor's hardest part

While someone types, the file is broken almost all the time. Every editor answer (hover,
completion, signature help, navigation, highlighting) must come from what the stages reached,
and the most important answers come exactly at the broken spot: completion after `a.`,
signature help inside an unfinished call.

Today the facade answers nothing on a broken file: `Session::front` is
`crate::front(..).ok()?`, so one error anywhere in the program turns every hover, type and
definition into `None`. Hover then re-derives the hovered name by scanning ASCII words
(`word_at`). Both go.

## 2. The rule

Each stage answers for every input, with its diagnostics beside its answer, never instead of
it:

| Stage | Answer on broken input | Invariant (check) |
|---|---|---|
| `syntax` | a lossless tree; `Missing` nodes where a construct lacks a part, `Error` nodes holding tokens that fit nowhere; layout bounds the damage to one statement | `syntax.lossless`, `syntax.recovery-rate` (exists) |
| `items` | every item that has a name; a broken signature part becomes `Ty::Error` for that part only; a broken item's body is still checked against what of the signature parsed | `recover.items-total`: every named item in a mutant has a declaration |
| `body` | a typed tree for every body: a failing expression gets `Ty::Error` and its subexpressions keep their own types; locals declared before the error keep theirs; a `Missing` expression is an `Error` node with its span | `recover.typed-total`: every expression node of a mutant's body has a type (possibly `Error`) |
| `generic` (ownership) | runs on bodies without type errors only; a body with type errors reports no ownership diagnostics | `diag.one-per-cause` (exists) |

The api reads facts only through these answers: `front` returns
`(Front, Vec<Diagnostic>)` and never `Err` for a user error. A fact that comes from an
`Error` type answers empty: hover on it shows the expression with no type, completion on an
`Error` receiver offers nothing (and never guesses).

## 3. The edit states that must answer well

Each is a family of golden cases in `tests/recovery/` with the expected answer at the
cursor (`|`), generated from corpus programs where possible:

| State | Example | Must answer |
|---|---|---|
| member access, no name yet | `let s = a.|` | completion: `a`'s members |
| member prefix | `a.pu|` | completion: members starting `pu` ranked first |
| unfinished call | `f(x, |` | signature help, active param 1; completion of locals |
| unclosed bracket | `let v = [1, 2|` then next line | the next line's statements keep their types |
| missing `:` / bad indent | `if x > 0` (no colon) | items after it and the rest of the body still typed |
| unknown name | `foo(1)` with no `foo` | one diagnostic; the arguments still typed |
| type mismatch | `let x: Int = "a"` | `x` is `Int` for later uses; one diagnostic |
| half-typed signature | `fn f(a: List<|` | the other items typed; `a` is `List<Error>` |
| empty file, one keyword | `fn` | no crash, outline empty, one diagnostic |

Generated families (`recover.mutants`): for the 200 longest corpus solutions, every prefix
cut at a token boundary inside the last function, and every single-token deletion; measured:
no panic, every stage answers, the rate of "hover on an untouched identifier answers the same
type as in the intact program" (target 95% of identifiers outside the damaged statement).

## 4. What the checker must change

- R1. `body` never stops at the first error in a block; each statement is checked with the
  locals in scope (exists for most forms; `recover.typed-total` finds the rest).
- R2. A broken signature poisons only its part (`items`).
- R3. The front query returns its answer with diagnostics, not `Result` (`front`, `Front`).
- R4. Typed nodes keep spans for `Missing` nodes, so the cursor at a missing name finds the
  node (completion and signature help read it).

These are checker work in the checker track; the spike there measures R1–R4 on the mutant
families before the checker design is fixed.
