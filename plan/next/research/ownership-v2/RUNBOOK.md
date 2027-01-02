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

Agreed 2027-01-01 with the link plan (Devin session c96beb66...):

| Part | Owner |
|---|---|
| `cpl-own/src/check/**`, `lower.rs`, `pointers.rs`, release placement in `drops.rs`, `calls.rs`, `escape.rs` | this plan |
| Lend marks out of types and link keys; a representation beside the type in the instance key (P7) | link plan |
| `drops.rs` closure-call expansion moved into link (P10) | link plan |
| Per-item lend summary and per-call requested representation | link plan defines the query shape and link's consumer; this plan produces them from the single analysis at P4 and P5 |
| `lend.rs` and `lend/*` marking | unchanged until P5 produces the summary; link translates marks at its boundary meanwhile |
| `lower::mark_moves`, `move_exchange`, `pointers::lent_binding` | deleted by this plan at P6; they are not moved into the optimizer |
| `lend/yields.rs::borrow_views` | this plan, P9 |

Tell the link plan before landing a change to `lend.rs`, and when the
P5 summary shape is sketched.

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

## Status

| Step | State | Commits |
|---|---|---|
| P0 | landed | 22add4620b |
| P1 | in progress | see `steps/P1.md` |
| P2 | not started | `steps/P2.md` |
| P3 | not started | `steps/P3.md` |
| P4 to P6 | not started | page written when the step before it lands |
| P7, P10 | link plan | |
| P8, P9, P11, P12 | not started | |

## Next action

Finish P1 as listed in `steps/P1.md`, land it, then start P2.

## Decisions needed from Ryan before P5

Questions 1, 2, 3, 5 and 6 under "Open questions" in `tech-debt.md`.
None blocks P1 to P4.
