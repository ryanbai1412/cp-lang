# The optimizer split: runbook

This file says where the optimizer work is and how to continue it.
Whoever carries it on reads this file first and trusts it over memory.
It is updated in the same commit as each step.

## Read before touching code

1. This file, top to bottom.
2. `PLAN.md`.
3. The page of the current step under `steps/`. A step with no page
   is not ready: write the page first, after reading in full every
   file the step touches (`../decls-facade/RUNBOOK.md`, "Writing a
   step page").
4. `../ownership-v2/RUNBOOK.md`, "Who owns what".

Then compare `git log --oneline -20 -- crates/cpl-opt crates/cpl-ir/src/verify.rs crates/cpl-ir/src/verify`
with "Status" below. If they disagree, the log is right.

## Rules

- A pass does not contain a proof. A new safety argument goes in the
  analysis layer with its own tests.
- Optimizer passes run through `pass`.
- A rewrite is deleted on evidence: its fire count is zero on std and
  the corpus, or a general pass passes the cost tests that pinned it.
- No step loses size or speed past the gates in `PLAN.md` section 5.
- No count in `arch-allow.toml` goes up.
- This plan does not edit `cpl-own`.

## Who owns what

| Part | Owner |
|---|---|
| `cpl-opt`, `cpl-ir`'s analysis and verifier rules for optimized code, the engine's inliner, the C++ preparation stage | this plan |
| `cpl-own`; which reads copy, view, lend or move; deleting ownership's own recovery rewrites | the ownership plan |
| `cpl_ir::ir::Walk` | the ownership plan made it; this plan builds on it and adds no second walker |

## Status

| Step | State | Notes |
|---|---|---|
| O0 safety and gates | in progress | verifier checks in place, measurements and differential execution next (see `steps/O0.md`) |
| O1 analysis layer | draft page | `steps/O1.md` |
| O2 summaries | needs research | Q: one record with the ownership plan's lend summary; ask it for the shape when its P5 is sketched |
| O3 general passes | needs research | per pass: what the C++ version proves that the shared layer does not yet |
| O4 recovery deletion | blocked | the ownership plan's P6 |
| O5 one inliner | needs a spike | the frame marker on the engine: every runtime path that reads call chains and stack words |
| O6 program tier | needs research | the rewrite-plan type: globals, entry prologue and epilogue |
| O7 C++ preparation | needs research | read C++ `tokens.rs` and `tokens/*` |

## Gates

**Verifier**: `cargo test -p cpl-ir` (each rule has a fixture that
breaks it).

**Cost tests**: `cargo test -p cpl-cases-bin --test storage_cost`
(suite `cases.storage-cost`).

**Same-ir**, for steps that change no output:
`cargo xtask same-ir <base-rev>`, in the background.

**Before landing**: the touched crates' tests,
`cargo xtask cases --changed --cxx` when the C++ output can change,
then `cargo xtask land` in the background.
