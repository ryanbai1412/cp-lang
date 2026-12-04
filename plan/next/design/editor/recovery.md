# Recovery: what each stage keeps from a broken file

> Status: draft, review 4 folded in (2026-12-03, `~/reviews/recovery.md` of session
> `4aad73a5`: 54 half-typed files, a 30-step replay and 62 deletions probed against the
> facade). Part of `README.md`. Builds on `syntax.md` §3, `diagnostics.md` ("Poison, don't
> guess") and `check.md` §4b.

## 1. Why this is the editor's hardest part, and where today fails

While someone types the file is broken almost all the time, and the most important answers
come exactly at the broken spot: completion after `a.`, signature help inside an unfinished
call.

Today `front` answers on broken files (it fails only on a db error): with a syntax, type,
name or ownership error elsewhere, answers on untouched code are right, and warm and cold
sessions agree on every replay step. What is wrong is **coverage and identity at and near the
damage**:

- expressions near the damage get no type, or `<error>` when a type is known
  (`foo(a + 1)` with unknown `foo`: `a + 1` is `<error>`);
- some damage loses a whole body (a `fn` header missing `:`, `-` of `->` or `)`; type
  arguments `List<` swallowing the next line);
- positions resolve by name scanning (`word_at`: hover on `xs.len` shows the free `len`) or
  by the first of equal spans (`print(b)`: `b` answers `Tuple1<Int>`, the argument pack);
- a pattern position answers its enclosing block (`let b| = 3`);
- internal diagnostics (`E9999`, "global never filled") and zero-width diagnostics at offset
  0 reach the user in ordinary edit states;
- one cause gives several diagnostics (`print("{x")`: 3).

## 2. The rules

- R1. **Each stage answers for every input**, diagnostics beside its answer, never instead:

| Stage | Answer on broken input |
|---|---|
| `syntax` | lossless tree; `Missing` where a construct lacks a part, `Error` holding tokens that fit nowhere |
| `items` | every named item; a broken signature part is `Ty::Error` for that part only |
| `body` | a typed tree for every body: a failing node is `Ty::Error`, its subexpressions keep their types, locals keep theirs; a call whose callee resolved keeps the callee's type when arguments are missing or wrong; a call refused before its arguments checked (unknown callee or member) still checks each argument that names something; a form the checker refuses unbuilt (`[n] value`, a table over no domain) still checks its parts for their names, dropping what they say |
| `lower` | a generic body for every typed body: an error-typed node lowers to a trap at its own span; a refusal at a node whose subtree holds an error-typed node is dropped, since the check error explains it |
| `generic` (ownership) | only bodies without type errors; others report nothing |

- R2. **Answers come from the node at the offset**: the innermost node, a user-written node
  over a desugared one at equal spans, a pattern position answering the binding's type.
  Never name scanning.
- R3. **Every `Ty::Error` carries its cause**: the diagnostic that introduced it or the
  `Missing`/`Error` node. Later stages suppress by cause, not by span overlap. `E9999`, and a
  zero-width diagnostic at offset 0 not caused by text there, are bugs.
  Until the checker carries causes, a body's "error type no diagnostic explains" check sees
  only its own body's diagnostics, so the driver says that `E9999` only in a run with no
  other diagnostic (`Msg::unexplained`); the checker redesign replaces it with the cause.
- R4. **One diagnostic per cause**: every diagnostic span intersects the damaged statement or
  is a use of a name it declares.
- R5. **Fixed parser readings** for the states the table below names:
  - type arguments end at the newline that ends the item header (`fn f(a: List<` gives
    `a: List<Error>`, the body typed);
  - a line at or left of an unclosed bracket's indent ends the bracket, whatever its first
    token;
  - a missing `:` on a `fn`, `struct`, `impl` or `if` header still reads the indented body;
  - a never-closed diagnostic names the innermost opener and carries a fix inserting the
    closer where layout ended it.
- R6. **Depth**: the parser and checker use an explicit stack or a depth cap with one
  "nested too deep" diagnostic, so native and wasm stack sizes cannot give different answers;
  growth is linear in nesting depth (`perf.hostile-growth`).
- R7. **Positions**: between tokens and at end of file `type_at` is `None`; a cursor at the
  end of an identifier belongs to it (`lsp.md` §4).

## 3. The edit states that must answer well

Golden cases in `tests/recovery/`, cursor `|`, each pinning the answer and the full
diagnostic list (`// expect-diags:`). Review 4's 40 cases are the starting set; the families:

| State | Example | Must answer |
|---|---|---|
| member access, no name | `let s = a.|` | `a`'s members; diags: one E0103 |
| member prefix | `a.pu|` | members starting `pu` first, no globals |
| unfinished call | `g(x, |` | signature `g(a: Int, b: Int)`, param 1; one E0101 |
| unknown callee | `foo(a| + 1)` | `Int`; one diagnostic |
| unclosed bracket | `let v = [1, 2` ⏎ `3` | one E0101; `3` its own statement |
| header missing `:` | `fn f(a: Int) -> Int` ⏎ body | one E0103; body typed |
| broken arrow | `fn twice(n: Int) > Int:` | one diagnostic; body and uses typed |
| half-typed signature | `fn f(a: List<|` | `a: List<Error>`, other items typed |
| type mismatch | `let x: Int = "a"` | `x: Int` for later uses; one diagnostic |
| incomplete `let` | `let b = a +` | one E0102; `b: <error>`, silent; no E9999 |
| lambda without body | `xs.map(x => )` | one E0102; nothing else |
| decorator at EOF | `@cache` | one diagnostic |
| `use` prefix | `use std.|` | modules; one E0103 |
| argument identity | `print(b|)` | `Int`, never `Tuple1<…>` |
| binding position | `let b| = 3` | `Int`, at top level and in bodies |
| lone `\r` | `let x = 1\rprint(x)` | error at line 0 col 9; `print` on line 1 |
| empty or one keyword | `fn` | one diagnostic, outline empty, no empty labels |

## 4. What the checker must change

R1–R4 and R7 are checker and api work in the checker track; R5–R6 are parser work. The
checker spike measures them on the mutant families (`testing.md` §1) before the checker
design is fixed, and the rows of `testing.md` §5 gate every change after.
