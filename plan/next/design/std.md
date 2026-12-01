# Design: standard library

Status: design draft, written blind (research/std.md read; prior std designs not); section 7
compares with prior designs.
Requirements owned: `std.one-vocabulary`, `std.views-never-copy`, `std.stated-costs`,
`std.user-impls-honoured`, `std.library-checker-speed`, `lang.std-ordinary` (std side).

## 1. What std is

- Ordinary CP Lang source in `std/`, shipped as snapshot data by `cpl-std` (files + hash) and as
  a precompiled artifact (db design section 4). The compiler knows std only through roles
  (`@role`), intrinsics (`@intrinsic`, one row each in the intrinsic table) and decorators; no
  std name is spelled in compiler code.
- One vocabulary: one name per concept across modules (`len`, `push`, `at`, views), recorded in
  a vocabulary table that lint and docs read; a new public name not in the table fails a check.

## 2. Contracts every public item carries

- Doc comment with signature-level cost (`O(...)`, allocation yes/no) in a fixed syntax the
  checker parses into the item's `cost` fact; `explain` and hover show it.
- Views never copy: any fn returning a view allocates nothing (O7 allocation counter = 0 on
  its cases).
- Generic fns honour user impls: a user type implementing a trait gets the same behaviour as a
  std type (cases instantiate every generic public fn with a user type).
- At least one doc example per public item, run by the case runner.

## 3. Gates

- Every std module checks clean (zero diagnostics) under the new pipeline, blocking, with an
  allowlist that can only shrink (today 190 diagnostics in 15 of 62 modules).
- Library Checker speed: each std algorithm with a Library Checker problem is benchmarked
  nightly against a reference C++ solution; target from the requirement.
- Stated cost vs measured: O7 op counts on doubling inputs fit the stated complexity class.

## 4. Layout and tests

- `std/<module>.cp` for code; per-module cases in `std/tests/<module>/` (accepted programs with
  expected output) plus doc examples; both run by the one runner. `std-models` conformance
  cases are folded into these.
- Size caps per std file like code (today 63 files, 60k lines).

## 5. Alternatives

| Option | Verdict |
|---|---|
| Builtin std in Rust (fast compile, privileged) | violates the small-core principle and user-impls-honoured; rejected |
| Std checked from source each run | 9.4 s / 981 MB today; artifact instead (db design) |
| Stated costs as prose only | not checkable; rejected |

## 6. Gap (research/std.md)

190 diagnostics in 15 modules; no artifact; `seq` views partly built into old lowering; no
per-module test inventory; `T: Copy` rewrite WIP open.

## 7. Differences from prior designs and code

Compared after drafting with `handbook/language/modules-and-powers.md` ("No stdlib privilege"),
`spec/lib/` (inventory, `std-api.snapshot`) and `std/`.

| Prior | This draft before comparison | Decision |
|---|---|---|
| Closed table of roles (option, show, print, write, iteration, todo, prelude, ...), one std filler per role, found only through the table | roles mentioned | adopt; the table is the compiler's whole knowledge of std (with intrinsics) |
| `spec/lib/inventory.md`: C++/Python/Rust/ACL spelling to CP Lang name; doubles as the alias table for `cpl doc` search; tested by cpl-doc | vocabulary table invented | adopt the inventory as the vocabulary source; add the "new public name must be in the vocabulary" check on top |
| `spec/lib/std-api.snapshot`: 2,248 public signatures, CI fails on unreviewed change | not covered | adopt as the std public-surface guard (G4), run by xtask instead of `scripts/ci.py` |
| `/// cost: \(O(n)\)` doc lines already on 2,342 items | fixed cost syntax proposed | adopt the existing syntax; the checker parses it into the cost fact; a public item without one fails |
| `std-models` conformance cases as std's tests | per-module `std/tests/` | keep mine; move cases when the runner lands, not before |
| No clean-check gate, no allocation counter for views, no user-impl instantiation cases, no stated-vs-measured cost check | present | keep mine |
