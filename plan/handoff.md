# Handoff: phase 1 and phase 2 of the cpl-driver re-architecture

State on 2026-11-30 (late), for the next session. Time-bound: delete or
rewrite this file once its open items are done. The design lives in
`handbook/design/v2/` (target, steps and `12-reorder.md`); this file is
where the work stands and what to do next.

## Ryan's standing instructions

- Work autonomously; you own the codebase and answer for any slop in it.
- "the thing i care the most about is us making sure we dont slop up the
  codebase given that we already spent all this time deslopping it."
- How to decide (also in `research/phase-2/plan.md`): each fix goes in the
  stage that owns it; fix the cause generally (no per-case patches, no new
  std privilege); delete rather than keep (no fallbacks or shims); nothing
  lands without its test or suite row; simple and fast before clever.
- Editor queries matter a lot (dot completion, hover on broken code).
- Delete the old pipeline as soon as possible; it is not an oracle.
- Do not merge PRs or rewrite pushed history without Ryan's say-so.

## Read first

| What | Where |
|---|---|
| Architecture target and enforcement | `handbook/design/v2/` (00–09), `arch.toml` |
| Phase order and phase-1 exit | `handbook/design/v2/12-reorder.md` (R1–R7, "Order") |
| Ownership model, human-readable | `research/ownership-redesign/5-ownership-from-scratch.md` (Part 2a: three kinds, ten rules) |
| Ownership rules, normative | `spec/core/05-ownership.md`, decisions 755–761 in `decisions.md` |
| Step-back findings | `research/step-back/` (one checker, impl-shaped spec rules, std special surface, old pipeline, survival odds) |
| Phase-2 plan | `research/phase-2/plan.md` |
| Output size guarantee | decision 762: 32 KB hard limit, or the judge's smaller one; warn above half |

## Main is red: fix this first

The blocking `ci` workflow has failed on `main` since at least
2026-12-01 04:56 UTC (all 16 `conform` shards, `test`, `static`), before
the 755–762 spec commits. The conformance lists
(`crates/cpl-driver/tests/passing.txt`, `wrong.tsv`, ...) are stale against
`main`'s own binary. The likely start is the per-item ownership walk
(`66056b285`, and the commit before it that added `ItemLends`). Cases
listed as passing that fail on a clean `main` binary include
`std-seq/rebase-runs-std-rebased`, `std-graph/bfs-lambda-over-grid-cells`,
`std-lazy/lazytreap-bodies` and `std-lazy/lazy-treap-splice-back-empty`.

To get green: run the inventory on clean `main`
(`cargo nextest run -p cpl-driver every_case_has_its_recorded_status
--no-fail-fast`, about 10 minutes on one machine), land the fixes below,
then move only the rows whose new verdict you checked by hand. Do not
re-list a case to make the suite green without checking its verdict.

## Phase 1: what is done

- Spec: decisions 755–756 (generic bodies checked once; `T: Copy`;
  `fields` bounds) and 757–761 (binding kinds, `mut` lend syntax and
  re-lending, generic results lend only at non-plain type arguments,
  last-use closure capture moves, order-free lent storage, no top-level
  `var` in library modules), with conformance cases marked `gap`.
- Decision 762 (32 KB) in spec and handbook; `cpl-judge` and the build
  do not enforce it yet (a `gap` case).
- R7 first cut: `own::item_lends` walks each non-generic body per scope
  over its callees' summaries; `own::after` still says lend verdicts for
  generic instances.

## Phase 1: in flight (on branches, not on main)

**`devin/own-keeps-plain`** (one wip commit on `c80b1182e`): three
compiler fixes, each checked on its cases, not yet diffed against a
clean-main inventory.

1. A generic callee's keep of argument k is dropped at a call where k's
   declared type, with the call's type arguments substituted, can lend
   nothing (`Shape::plain_keep`, `OwnInputs::param_tys`,
   `Bodies::lends_nothing`). Results lend through a type parameter only
   where it is not plain (758). A first version that tested only the
   type arguments (`[T]` at `T = Int` counted as plain) wrongly accepted
   164 cases; a fn value with captures is not plain for keeps.
2. Std's bodies are walked against std's globals and reach the program
   through `Sums::to_callers` (no std-local `Global` roots). Before,
   std's `rebase` read as writing the program's globals 0 and 1.
3. Lowering captures a global by address only when it is top-level or
   mutable (lambda parameters and block `let`s in `main` are non-top
   globals), fixing the bfs-lambda E0603.

Still wrong on this branch and on main: the two `std-lazy` cases. Cause:
callers apply a generic body's `Summary.keeps`, and a body walked with a
heap `T` keeps a parameter through its `T`-typed parts (`LazyTreap.take`
pushes `self`'s elements into `mut out`, so `t.to_list()` moves `t`).
Right fix: record, per kept parameter, the type parameters it is kept
through (the stored value's type is `Param(j)`), and drop the keep at a
call where all of those are plain. That subsumes fix 1's keep half.

**`devin/copy-std-wip`**: the `T: Copy` std rewrite (std bodies using
`swap`/`take`/`replace`, `.clone()` where a value is truly duplicated,
domain parameters plain) plus earlier copies of the fixes above. Against
the lists it moved about 58 cases, nearly all ownership errors in std
generic bodies: mod, matrix, tree, segtree, seq, lazy, persistent,
search, graph, dp, window, heap, deque. Rebase it on the keeps fix, then
classify what remains: closure-capture E0603s should go once 759 is
implemented; result-lends-`T` E0602s need body rewrites; `r1` (an
`if let` destructure at last use should move) and `matrix:114` look like
checker bugs.

## Phase 1: still to do

1. Implement 757–761 in the walker, flipping each `gap` case: binding
   kinds (`var` holds owned or read lend, never `mut` lend), `mut` lend
   syntax and re-lending, A2b, last-use capture moves (759),
   order-free lent storage (760), library top-level `var` (761 needs a
   diagnostic code and a `core-11` case).
2. Known checker bugs: a lender cell (`let p = mut m[k]`, lowered as
   `Stmt::Region { lend: true }`) spans the rest of the block, so writes
   after `p`'s last use are E0602 (hashmap `Counter.add`, graph
   `low[p] min= low[u]`); fix in lowering by ending the region at the
   last use. `a[i] min= a[j]` evaluation order. `min=` as the last
   statement of a `()` fn is E0302.
3. `fields` bounds in signatures (756).
4. R7 steps 2–3: generic bodies' verdicts per item, `own::after` keeps
   only copies and drops, a verdict it would reach is an internal error;
   link, own and opt lose their `cpl-diag` edge in `arch.toml`.
5. Phase-1 exit (`12-reorder.md`): every ownership rule in 01–06 has a
   mechanical check or a listed gap.

## Phase 2

Plan: `research/phase-2/plan.md`. In short: cut the facade and the
conformance harness over to cpl-driver in one change ("not built yet"
errors, never an old answer), delete the five old compiler crates the
next commit (one optional old/new discovery sweep before), then fill in
by contest loop: F1 check/run/build/submit, F2 editor queries (hover,
completion including dot completion on broken code, definition,
references, rename, with a malformed-edit suite and latency budget),
F3 stress, F4 debugging, F5 explain and lint, F6 wasm. Correctness is
the three engines agreeing with each other and with each corpus port's
accepted `orig.cpp`; performance is measured against `orig.cpp`.
`cpl-syntax` goes once the tools read the new parser; rename
`cpl-next-*` last.

## Tooling to build early

The full inventory takes about 10 minutes, mostly one g++ compile per
case, debug binaries and about 15 cases sitting at the interpreter's
10 s limit. Worth building before more ownership work:

1. A check-only inventory mode (parse, check, ownership; seconds) that
   compares accept/reject only.
2. A baseline-diff runner: inventory a base commit and a change, print
   only the cases whose verdict changed.
3. Later: reuse engine and C++ results when a case's checked output is
   unchanged; an alert when `main` goes red.

Meanwhile use focused runs (`CPL_NEXT_ONLY=<prefixes>`,
C++ only with `CPL_NEXT_CXX=1`), and run full inventories in the
background on copied binaries.
