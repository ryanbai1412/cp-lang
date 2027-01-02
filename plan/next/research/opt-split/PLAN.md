# The optimizer split: plan

Scope: `cpl-opt`, the engine's inliner and cleanup pass, the C++
emitter's decisions, and the IR verifier's rules for optimized code.
Designed from the code at main `c00fe744f3`. `RUNBOOK.md` says where
the work stands; `read.md` what was read.

## 1. What exists, and what is wrong

There are three optimizers.

| Where | Runs for | What it does |
|---|---|---|
| Shared, 6 passes (`facts`, `localize`, `borrow`, `last`, `fold`, `forward`) | every backend, per instance | check removal, global localizing, copy elision, last-use moves, branch folding, temp forwarding |
| C++ submission, about 15 passes | C++ only, whole program | wrapper bypass, fn merging, constant parameters, constant folding, leaf inlining, three kinds of forwarding, dead code, strength reduction, about ten storage rewrites |
| Engine | engine only | its own inliner during code generation, then jump threading, copy propagation and dead stores on register code |

1. **General optimizations exist only for C++.** Inlining, constant
   propagation, dead code removal and fn merging are in the submission
   pipeline. The engine has a second inliner. The interpreter has
   neither.
2. **Every pass carries its own proof.** Three purity predicates,
   three "is this local private" analyses, three variants of use
   counting, two last-read proofs, two value analyses that do not feed
   each other, and at least six whole-program summaries of what a fn
   may touch (`readers`, `invariant::closed`, `literals::Insts`,
   `walks::stable`, `payloads::globals`, `facts`' foreign writes).
   "The source is stable until the copy's last use" is proved by hand
   four times; "the result borrows a parameter's storage" is
   recognised five times, in three crates.
3. **Passes are windows over syntax.** The IR is structured, with no
   def-use or liveness. Passes match shapes such as "a `let` whose
   local is mentioned exactly twice, followed within 8 statements by a
   consumer". A new program shape needs a new pattern: 58 commits in
   three days added 5,600 lines and 62 cost tests.
4. **About 2,100 lines undo ownership's copies.** Ownership lowering
   copies by default; `headers`, `snapshots`, `payloads`, `walks` and
   `indexed` each prove, shape by shape and for C++ only, that a copy
   was not needed. The ownership plan fixes the cause; section 4.
5. **Three kinds of work share one pipeline.** (K1) optimizations any
   backend wants. (K2) rewrites valid only under the C++ storage
   convention, where a moved-from local is empty and a frame guard
   releases it. (K3) shaping C++ source: nesting expressions under C++
   evaluation-order rules, branchless forms, one shared literal, one
   cell for write-only buffers.
6. **Hidden contracts.** Most rewrites fire only when an expression
   has no source line, because a trap's reported line is observable.
   Nothing states the rule; each pass re-encodes it.
7. **The verifier cannot check what the passes do most.** A removed
   check is matched to a proof by `(func, kind, site)`, which several
   checks share. Nothing checks that a copy turned into a borrow has a
   stable, live source.
8. **Order is a hand-written sequence** with constraints in comments.
   The driver sequences three C++ optimizer entries (submission,
   write-only, shared literals), and identical fns are merged twice:
   on IR in `submission.rs` and on tokens in the C++ printer.

What is not debt: the engine's `peep.rs` works on flat register code
after layout with its own liveness, and stays. The C++ printer
rendering up to eight variants and picking by byte budget is a
legitimate size policy, and stays as one named module.

## 2. Target design

### 2.1 Four layers

| Layer | Unit | Contents |
|---|---|---|
| Analysis | expression, fn | one effect table, def-use and liveness, local privacy, value facts, the loan query |
| Summaries | instance, as a query | what a fn reads, writes, keeps, returns, and whether it returns |
| Mid-end | instance, then program | every K1 optimization, written once against the two layers above, for every backend |
| Backend lowering | backend | K2 and K3 for C++; register cleanup for the engine |

The rule that keeps this stable: **a pass does not contain a proof.**
It asks the analysis layer and rewrites. A new safety argument is
added to the analysis layer once, with its own tests.

The aim is shared facts, not identical generated code across backends.

### 2.2 Analysis

- **Effects.** One exhaustive function from an expression or statement
  to: places read, places written, may trap and at which origin, may
  call, may suspend, allocates. No catch-all arm.
- **The observability rule, stated once.** A trap is observable as
  (kind, source line). An operation with an origin is not duplicated,
  not removed unless proven not to trap, and not moved across another
  observable effect. Passes ask `movable(e, across)`.
- **Def-use and liveness on the structured IR.** One backward dataflow
  over blocks, loops iterated to a fixpoint, built on `cpl_ir::ir::Walk`
  (the ownership plan made it public). No SSA.
- **Privacy.** One answer to "can anything else observe this local or
  place".
- **Value facts.** One lattice, exact scalars and linear inequalities,
  one transfer function. Check removal and branch folding read it.
- **The loan query.** `loan_ok(source, from, to)`: the source is not
  written, moved or released between two points.

### 2.3 Summaries

`summary(instance)` is a per-instance query with a least fixpoint for
recursion. Per parameter and per global: read, written, retained,
returned from. For the fn: may trap, may suspend, never returns,
deterministic, total with no observable allocation, result borrows
from parameter k, type-derived no-alias. The six whole-program
analyses are projections of it. The ownership plan's lend summary and
this are one record per fn, produced by the ownership analysis for the
borrowing part.

### 2.4 Mid-end

- **Per instance, cached.** Value propagation and branch folding, dead
  code, one forwarding pass, strength reduction, check removal, one
  inliner, loop-invariant reuse.
- **Per program, at the job.** Wrapper bypass, identical-body merging,
  constant parameters, fixed flag fields, literal hoisting. They
  produce a rewrite plan applied to instances; the plan can add
  globals and a prologue and epilogue to the entry. One driver entry
  per tier.

Passes are declared as data (name, tier, needs, invalidates); the
runner orders them. `--opt-limit` bisects every pass in every tier.

**One inliner.** An IR transformation with the backend supplying the
budget. The engine needs an inlined-frame marker (it models call
chains, stack words and enter and exit events); C++ needs a site to
origin remap. A place accessor is inlined as a place, which retires
four of the five "result borrows a parameter" recognisers.

### 2.5 Backend lowering

- **C++.** A preparation stage in `cpl-cpp` owns K2 and K3.
  `cpl-opt` exports nothing C++-specific. Token-level fn merging is
  kept only if a size measurement shows it finds what IR merging
  cannot.
- **Engine.** Keeps `peep.rs`, compare-jump fusion and origin tables.
  Its inliner goes once the shared one covers it.
- **Interpreter.** The reference interpreter runs unoptimized
  canonical IR, so the oracle does not depend on the optimizer.

### 2.6 Correctness

- Every pass runs through `pass` with the verifier after it. A fault
  is a value that becomes an internal diagnostic naming the pass. No
  assertion in the pipeline.
- One proof covers one removed check.
- The verifier holds, independently of any pass, that a lent local's
  source is not written or released while the local is live.
- A standing differential test: optimized and canonical IR give the
  same output and the same trap (kind and line) on the interpreter.

### 2.7 Non-goals

No SSA or CFG rewrite of the IR. No demand that backends emit the same
code. No removal of a C++ optimization the size and speed gates show
is needed.

## 3. Steps

| Step | What | Estimate | State |
|---|---|---|---|
| O0 | Safety and gates: faults as diagnostics, proof accounting, the loan-live rule, fire counters, `opt_preserves`, baselines, ratchets | 2 weeks | done, `steps/O0.md` |
| O1 | Analysis layer; the six shared passes ported onto it | 3 weeks | ready to page, `steps/O1.md` is a draft |
| O2 | Summaries as a query; the six analyses become projections | 2 weeks | needs research: the shape shared with the ownership plan's lend summary |
| O3 | General passes move to the mid-end, one per landing | 3 weeks | needs research per pass |
| O4 | Recovery rewrites deleted as they stop firing | 2 weeks | blocked on the ownership plan's P6 |
| O5 | One inliner | 3 weeks | needs a spike: the frame marker on the engine |
| O6 | Program tier | 2 weeks | needs research: the rewrite-plan type |
| O7 | C++ preparation stage; size policy named | 2 weeks | needs research: read C++ `tokens/*` |

The estimates are untested. O0 to O2 change no output. O3, O5 and O6
are independent after O2. O7 is last.

Rollback: a pass is moved or replaced in its own landing with the old
code present until its gate passes, then deleted in the same step. If
a general pass cannot match a pattern file on the gates, the pattern
file stays, with a note saying what analysis it would need.

## 4. What the ownership plan owns

The ownership plan (`../ownership-v2/`) makes the pre-link analysis
resolve every read to copy, view, lend or move, so lowering stops
copying by default. It measured that 2,333 of 2,742 compiler-made
copies left after optimization on the corpus come from that default.
So:

- This plan does not build a general copy-removal pass and does not
  move ownership's `mark_moves`, `move_exchange`, `lent_binding` or
  `borrow_views` anywhere. The ownership plan deletes them.
- The C++ recovery files (`storage`, `copies`, `results`, `headers`,
  `snapshots`, `payloads`) and the shared `borrow` and `last` are
  deleted as they stop firing, each gated on its `storage_cost` tests.
  O0's counters give the evidence.
- What still fires after that is one of the four transforms decision
  767 sanctions, written over `loan_ok`, or is listed as residue.
- This plan does not edit `cpl-own`.

## 5. Gates for every step

C++ size and runtime on the corpus within 1%; compile time no worse;
the 62 `storage_cost` work-budget tests unchanged; engine runtime no
worse; the loan-live rule and `opt_preserves` pass.

## 6. Done means

- One effect table, one liveness, one privacy analysis, one summary
  query, one inliner.
- Every K1 optimization runs for every backend.
- `cpl-opt` contains nothing C++-specific, and an arch check keeps it
  so.
- No assertion in the pipeline; one proof per check; the differential
  test is standing.
- Account for each section 1 finding in the step pages. O1 and O2
  identify which analysis replaced each local proof and summary. O3 and
  O4 account for every bounded statement window and recovery rewrite,
  including shapes seen only in storage tests. O5 compares stacks, traps
  and event locations across the inlining boundary. O6 and O7 measure
  function merging at both IR and token level and test pass ordering.
- Each retained special case needs a reason and a regression test or
  measurement. Flag any deferral to Ryan before closing the migration.
