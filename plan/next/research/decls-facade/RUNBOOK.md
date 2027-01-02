# Declarations and the driver facade: runbook

This file says where the declarations work is and how to continue it.
Whoever carries it on, including the same agent after losing its
context, reads this file first and trusts it over memory. It is
updated in the same commit as each step.

## Read before touching code

1. This file, top to bottom.
2. `PLAN.md`: what is wrong, the target design, the steps.
3. The page of the current step under `steps/`. A step with no page
   is not ready: write the page first (see "Writing a step page").
4. `read.md` and `read-identity.md`: what was read and how closely.
   A note older than the file it describes is checked against the file.

Then compare `git log --oneline -20 -- crates/cpl-items crates/cpl-driver/src/front crates/cpl-driver/src/db_items`
with "Status" below. If they disagree, the log is right; fix this file
first.

## Rules

Ryan's bar: a design that lasts a year, causes fixed and not symptoms,
and Devin accountable for anything that lands.

- No permanent dual system. A new query is built beside the collector,
  proven equal by the differential test, its consumers are switched,
  and the old path is deleted in the step that removes its last reader.
- A step deletes what it replaces. A step is not done until its
  ratchet counts have fallen and `cargo xtask step exit` passes.
- No count in `arch-allow.toml` goes up.
- A `DbItems` view never reads a whole per-scope or per-module answer
  directly; it reads a query cut off by value, or
  `tests::early_cutoff` fails.
- Queries run through `Db::get`. No stage crate does IO, clocks, env
  or hash-order work.
- A behaviour-neutral step proves it with the same-ir gate below.
- When a step shows the plan is wrong, `PLAN.md` and this file are
  changed before more code is written.
- The language change (PLAN 2.7) follows
  `handbook/process/handbook-and-rfcs.md`: RFC, handbook and spec
  together, a `decisions.md` entry.

## Who owns what

| Part | Owner |
|---|---|
| `cpl-items`, driver `front*`, `db_items*`, `std_said.rs` | this plan |
| `cpl-own`, and lend marks in types and link keys | the ownership plan (`../ownership-v2/RUNBOOK.md`); tell it before landing anything there |
| `cpl-link` layering, `ImplRef`'s consumer | the link plan (`../link-layers/RUNBOOK.md`) |

## Status

| Step | State | Notes |
|---|---|---|
| S0 gates | ready, not started | `steps/S0.md` |
| S1 identity | ready, not started | `steps/S1.md` |
| S2 module queries | needs research | Q: which of `ModuleRead`'s fields can be per item (`ItemForms`); read `decls/read.rs`, `module_answer.rs`, `scope.rs` in full |
| S3a local item queries | needs research | Q: for each builder in `collect.rs::layer`, its exact inputs; read `decls/{members, method_index, decl_tables, inputs, restate, context, probe, alias_where, fn_ty}.rs` (not read) |
| S3b struct sets | needs research | Q: the lattice and where `StructSetsOf` already is one |
| D domain rule | needs research | decided (signature only) and measured, PLAN 2.7. about 185 edits in std. Q: the fix's text and where it writes the bound; `keys`' recursion without a fixpoint |
| S4a lookup | needs research | Q: every consumer of each index and whether build order differs from source order there |
| S4b coherence | needs a spike | `read-coherence.md` says what exists, what is still cross-item, the spike and its pass condition. Read the files it lists, then run the spike |
| S4c records, constants | needs research | Q: does check or link enumerate record shapes; how a row trait is met (`synth.rs`); the over-26-fields case |
| S5 consumer contract | needs research | `read-facade.md` holds the read of `db_items` (all files; method bodies of `db_items.rs` 330 to 739 skimmed). Left: find what still checks without keys (finding 17); measure a `Cx` read; decide `RowOwnersOf` in S3a |
| S6 deletion | blocked on S5 | read `cpl-persist` before the artifact change |

An earlier items migration left steps `p1.9`, `p1.10` and `p1.11`
open in `plan/next/steps.tsv`. Steps on one chain are never open
together, so S0 begins by finding what each was and closing or
superseding it.

## Gates

All commands run from the worktree that holds the change.

**Same-ir gate** (behaviour-neutral steps):
`cargo xtask same-ir <base-rev>` builds `cpl-dev` at the base and at
the checkout and compares diagnostics, emitted programs and every
lowering answer over the conformance cases, the driver's programs and
the corpus. A cold base build is over three minutes: run it in the
background.

**Differential test**: `crates/cpl-driver/src/tests/front_equal.rs`
holds every answer folded from item signatures equal to the one
collection made, for std and a set of programs. Each new query joins
it before any consumer reads the query.

**Early cutoff**: `cargo test -p cpl-driver early_cutoff`. Counts are
lowered when they fall and never raised.

**Ratchets**: `cargo xtask arch`; `[decls-reach]` in
`arch-allow.toml` counts lines that reach into `Decls`.

**Before landing**: the touched crates' tests,
`cargo xtask cases --changed`, then `cargo xtask land` in the
background.

## Writing a step page

A step page is written just before the step, after reading in full
every file the step touches. It has: the files and what changes in
each; the commits in order, each green alone; the exact gate
commands; what is deleted and the ratchet that proves it; what to do
when the gate fails; and what would show the plan is wrong. A page
written from signatures only is not a page.
