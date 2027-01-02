# Ownership migration: runbook

This file is the single place that says where the ownership migration
is and how to continue it. Whoever carries it on, including the same
agent after losing its context, reads this file first and trusts it
over memory. It is updated in the same commit as each step.

## Read before touching code

1. This file, top to bottom.
2. `tech-debt.md`: the five debts, the measurements, steps P0 to P12.
3. `rfc-0005-code.md`: the target types and per-crate changes.
4. `bindings.md`: the language rule the analysis implements.
5. The page of the current step under `steps/`.
6. `read/own-summary.md`, then the notes in `read/own.md` and
   `read/check.md` for the files the step touches. They are notes of a
   full read of `cpl-own` and `cpl-check` at commit 22add4620b; a
   note older than the file it describes is checked against the file.

Then compare `git log --oneline -20 -- crates/cpl-own crates/cpl-check crates/cpl-ir`
with "Status" below. If they disagree, the log is right; fix this file
first.

## Rules

Ryan's constraints, in his words: "write super high quality code",
"code that will last a year", "not slop anything up", and the subset
is fine "as long as we don't get more tech debt".

- A step deletes what it replaces in the same commit.
- No second code path, no shadow analysis in the compiler, no fallback
  that silently copies. Old and new are compared offline, by building
  before and after.
- No count in `arch-allow.toml` goes up. No wildcard arm over IR nodes.
- A behaviour-neutral step proves it with the digest gate below.
- One logical change per commit; a step lands once, when finished.
- A flow-sensitive check keeps its own match over statements: those
  arms are the rules. Only pure traversals use the shared walk.
- When a step shows the plan is wrong, the plan is changed here and in
  `tech-debt.md` before more code is written.

## Who owns what

This plan owns the whole migration, P1 to P12 (Ryan, 2027-01-01:
"can you also just own doing it?"). That includes lend marks leaving
types and link keys (P7) and closure-call expansion moving into link
(P10).

A separate audit session (Devin session c96beb66...) wrote a link plan
that is the input for P7: types stay plain through link, a
representation (which fields, elements and payloads are borrowed)
travels beside the type, and the instance key is type arguments plus
that representation. Its plan is `link-plan.md` here, as received on 2027-01-01; sections E and F are the input, and E wins where it disagrees with A to D. It
implements none of this; it tells this plan before landing anything in
`cpl-own` or in link's handling of lends.

Fixed points for P7, agreed with that session:

- The representation is derived from the analysis's decisions. Nothing
  consults it to make an ownership decision.
- It covers container elements and enum payloads, not only fields.
- `tests/instances.tsv` counts do not grow.
- `lower::mark_moves`, `move_exchange` and `pointers::lent_binding`
  are deleted at P6. They are not moved into the optimizer.
- No temporary translation of marks at the link boundary: `lend.rs`
  marking stays as it is until P7 replaces it in one step.

## Gates

All commands run from the worktree that holds the change.

**Digest gate** (behaviour-neutral steps). Generated C++ for every
corpus port must be identical before and after:

```sh
find corpus/problems -name port.cp | sort > target/ports.list
cargo build -p cpl-cases-bin
target/debug/cpl-dev emitted --batch target/ports.list --digest > target/digest-after.txt
# the same two commands on the base commit give target/digest-base.txt
diff target/digest-base.txt target/digest-after.txt   # must print nothing
```

About four minutes for 869 ports; run it in the background. The base
digest is taken again whenever main moves under the step.

**Copy census** (steps that should remove copies):
`cpl-dev code FILE --made` lists each compiler-made deep copy with
its use, root and the compiler temporary behind it. The corpus totals
are in `tech-debt.md` under "Corpus attribution".

**Every step:** `cargo xtask check`, the touched crates' tests,
`cargo xtask cases core-05` (the ownership chapter), then commit,
then `cargo xtask land` in the background.

**Diagnostic gate** (P4): build before and after, run both over the
ports and the conformance cases with the ownership log on, and diff
the diagnostics and the decision events (move, lend start, lend end,
write). Empty diff.

## Research before steps

Ryan, 2027-01-01: "please take your time to do research". A step does
not start until the research step before it has its note committed
under `research/` here. A prototype is thrown away; only its note
lands.

| Research | Before | Done when the note says |
|---|---|---|
| R1: prototype deciding every read before link, on generators and closures | P2 | done: `research/R1.md`. Keep decisions per return edge. Check parameter modes at fn conversion and loans across suspension |
| R2: read `link-plan.md` and the link code it touches | P2 | done: `research/R2.md`. The check reads the lend marks, so R3 covers stored loans, and the lend summary is produced at P7, not P5 |
| R3: design the single analysis: state, join, every current error mapped onto it | P4 | `steps/P4.md` at the level of type definitions |
| R4: design resolved reads and moves out of fields and payloads | P5 | `steps/P5.md`, with Ryan's answers to the open questions in `tech-debt.md` |
| R5: design the representation beside the type | P7 | `steps/P7.md`, checked against `tests/instances.tsv` on the corpus. A trace build changes an instance's hidden parameters (`cpl-link/src/values.rs`), so whatever is keyed per instance is keyed by that mode too, or computed before they are added |

R1 comes first because the whole order rests on it: if a decision
made on generic code does not hold for every instance, P5 and P6
change shape.

## Status

| Step | State | Commits |
|---|---|---|
| P0 | landed | 22add4620b |
| P1 | done | 7753bc7242, 24038626cd, 844ea46135, 81b3b77c70, 03161810ca; what stays hand-written and why is in `steps/P1.md` |
| P2 | done, including argument modes through generic IR | `steps/P2.md` |
| P3 | in progress, tag reads, indexed holds, fields of read parameters, indexed method receivers and constructor widening covered | `steps/P3.md` |
| P4 to P6 | not started | page written when the step before it lands |
| P7 to P12 | not started | |

## Next action

P3: check R11 for explicit `mut` arguments and assignment keys. Then
remove the remaining receiver trials (place pairs and `for` walks). The 119
remaining sites are classified in `steps/P3.md`. Run every conformance chapter before landing, not only
`core-05`. See `steps/P3.md`.
R1 and R2 are complete. R3 follows P3.

Carry the R1 counterexamples into the following gates:

- R3 models a suspended walk as a loan live across the caller's loop body.
  Include global roots and their projections. Compare with the verifier's
  coverage of local loans.
- R4 checks modes on conversion to a fn value. The result of a call
  may be either owned or lent. Preserve each return's decision under
  its guard and specify how a caller consumes both alternatives.
- P5/P6 test guarded and runtime-mixed returns, direct and multi-member
  calls, and stable versus replaced sources across suspension. Require
  source diagnostics for conflicts, no internal errors and no hidden
  snapshots. R5 must cover representation of mixed results.

## Decisions needed from Ryan before P5

Questions 1, 2, 3, 5 and 6 under "Open questions" in `tech-debt.md`.
None blocks P1 to P4.
