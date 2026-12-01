# Design: ownership

Status: design draft, written blind; section 8 compares with prior designs and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `own.predictable`; serves `std.views-never-copy`, `cost.visible` (copies),
`diag.*` for E06xx, `editor.incomplete-files` (per-item, total).

## 1. Responsibilities

- Legality: every lend, mutation and move in a body obeys spec chapter 5; errors cite one rule.
- Summaries: per fn, which results borrow from which parameters (field paths) and what it
  mutates, computed from the signature, so callers are checked without reading the callee body.
- Explicit copies and drops per instance, so backends never decide ownership.
- Not: type checking (a view assigned to a container type is a checker error), representation
  choice (link).

## 2. Two halves, two places

| Half | Runs on | Key | Output |
|---|---|---|---|
| `own::check(item)` | generic IR of one item, once (R7) | `ItemId` | diagnostics, lend marks |
| `own::lower(instance)` | instance IR after link | `InstKey` | IR with explicit copy/drop |

`own::lower` never reports an error: anything it could reject must be rejected by `check` on
the generic body (whole-program steps do not reject). A test runs `lower` over the corpus and
std and asserts it never produces a diagnostic.

## 3. Model

- Places with field paths; a lend is a (place, mode, region) where the region is the set of
  program points from the lend to the last use of the borrower (non-lexical, as in the spec).
- Conflicts: a write to or move of a place overlapping a live lend; a `mut` lend overlapping any
  other live lend.
- Error placement: report at the conflicting access (the write), with a label at the lend and at
  the later use that keeps it alive. Never at the loop header (measured defect: 7 rows).
- Generic bodies: a type parameter is treated as possibly non-copy and possibly containing
  views unless its bounds say otherwise; so a body accepted once is valid for every instance.

## 4. Invariants and checks

- After `lower`: every non-copy value moved or dropped exactly once on every path (IR verifier).
- Every E06xx cites exactly one rule id; every chapter-5 rule id has an accept case and, where it
  forbids something, a reject case (O10 audit).
- Accepted programs never copy a view's contents (`std.views-never-copy`: O7 counter of
  allocations on view ops = 0).
- Ownership result of a body depends only on its IR and callee summaries (per-item query).

## 5. Tests

- Case suite `ownership/` + `core-05/` with exact code and line (O1).
- Generated: op × place matrix (testing grid) for every place shape and every operation.
- Phase-1 exit audit: every one-owner rule in chapters 01–06 maps to a check or a listed gap.

## 6. Alternatives

| Option | Verdict |
|---|---|
| Check legality per instance after link (today, half) | errors surface at a program's call site in std generic code; rejected |
| Lexical lends | simpler, rejects common contest code (spec chooses non-lexical); rejected |
| Fold ownership into the checker | checker is already 23k lines; ownership needs IR control flow; rejected |

## 7. Measured gap (research/ownership.md)

98 rows fail in own vs 570 in check; half of "ownership" failures are checker view typing;
7 rows misplace E0602 at the loop header; 2 rule ids lack cases; 2 WIP branches of one commit.

## 8. Differences from prior designs and code

Compared after drafting with `representation.md` (summaries, modes), `v2/12-reorder.md` (R7,
phase-1 exit), spec chapter 5 and `cpl-next-own` (4,787 lines, research/ownership.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| Summary derived from the body on demand; mutually recursive fns solved as one group; editing a body without changing its summary rechecks no caller | summary computed from the signature | **adopt prior.** Users write no lend clauses (spec chapter 5 infers them), so the signature cannot carry it. The firewall is the summary's equality (early cutoff), not the signature. Query: `summary(scc)` over call-graph components |
| `Summary { effects, lends, calls, modes, witnesses }` | lends + mutations | adopt the full shape |
| `Mode`: every heap-holding slot is `Own` or `Lend(access, sources)` | not covered | adopt; link picks modes, `own::lower` reads them |
| Call through a function value uses the function type's summary | not covered | adopt |
| Whole-program check kept only as a test that the per-unit answer is never weaker | `lower` never rejects (test) | adopt both tests |
| R7: every E0602/E0603 comes from `own`; whole-program steps never reject | same | same |
| Phase 1 ends when every ownership rule in 01–06 has a mechanical check (crate edge, visibility, lint, test) or a listed gap; conformance held at parity, not hill-climbed | exit audit | same; note "ownership rule" there means one-owner-per-fact, not chapter 5 |
| Error at the conflicting write with labels at lend and use | not in prior | keep mine (fixes the 7 misplaced rows) |
| Generic params assumed non-copy and view-holding unless bounded | not stated in prior | keep mine; needed for check-once soundness |
