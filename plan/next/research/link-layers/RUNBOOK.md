# Link: runbook

This file says where the link work is and how to continue it. Whoever
carries it on reads this file first and trusts it over memory. It is
updated in the same commit as each step.

## Read before touching code

1. This file, top to bottom.
2. `PLAN.md`.
3. The page of the current step under `steps/`. A step with no page
   is not ready: write the page first, after reading in full every
   file the step touches (`../decls-facade/RUNBOOK.md`, "Writing a
   step page").
4. `../ownership-v2/RUNBOOK.md`, "Who owns what".

Then compare `git log --oneline -20 -- crates/cpl-link crates/cpl-driver/src/linked crates/cpl-driver/src/staged.rs`
with "Status" below. If they disagree, the log is right; fix this file
first.

## Rules

- A step deletes what it replaces. No second pipeline survives a step
  that replaces it.
- No count in `arch-allow.toml` goes up.
- A behaviour-neutral step proves it with the same-ir gate, and the
  instance counts in `tests/instances.tsv` do not grow.
- Queries run through `Db::get`.
- When a step shows the plan is wrong, `PLAN.md` and this file are
  changed before more code is written.

## Who owns what

| Part | Owner |
|---|---|
| `cpl-link` layering, keys, numbering, diagnostics; driver `staged.rs`, `linked/*`, `reached.rs`, `found.rs` | this plan |
| `cpl-own`; lent marks out of types and link keys (`fit_cty`, `to_lookup_ty`, `FuncKey::Lent`, `lent_copy`); closure-call expansion into `canon.rs` | the ownership plan. Tell it before landing anything in link's lent handling |
| `ImplRef`, per-item inputs | the declarations plan (S4b, S5) |

## Status

| Step | State | Notes |
|---|---|---|
| L0 gates | in progress | Link path equality and repeated std work measured. See `steps/L0.md` for the remaining gates. |
| L1 one pipeline | draft page | `steps/L1.md`; correct it from a full read of `staged.rs` and `events.rs` at the time |
| L2 job-free keys | blocked | declarations S4b and S5 |
| L3 symbolic references | needs research | Q: every backend, verifier and tool entry that takes a `Program` and reads a function index or global slot |
| L4 Typer and Maker | page after L1 | a pure move; list each `Making` field and where it goes |
| L5 diagnostics | needs research | Q: for each `errors.push` in `cpl-link`, bug or language limit |

## Gates

**Same-ir**: `cargo xtask same-ir <base-rev>`, in the background.

**Instance counts**: `tests/instances.tsv`, held by the driver's
`instances` tests (`cargo test -p cpl-driver instances`).

**Before landing**: the touched crates' tests,
`cargo xtask cases --changed`, then `cargo xtask land` in the
background.
