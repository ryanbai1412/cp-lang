# Snapshot review (the "cold reader"): design

> Running: matrix, named reports, two proposed warnings and registry traps.
> Agent-generated cases and reviewer judgments are not part of generation.
> The design below is the target. See [README.md](README.md).

Run `cargo test -p cpl-cases-bin --test diag_rules quality::snapshots -- --nocapture`.
Compare `target/quality/snapshots/` to `tests/quality/snapshots/`. Only candidates
listed in `target/quality/review.tsv` belong to this run. Copy intended changes
individually after reading the diff. This records **what happens**, not approval.
The matrix comes from `quality/catalogue.rs`; `quality/snapshots.rs` adds the
seeded cases and feedback probes. Runtime output is the API trap message and
byte range, not terminal formatting. Independent second errors are tested in
`an_independent_error_survives_each_wrong_turn`, separately from the reader text.

For new feedback controls in `quality/reports.rs`, mark **one** fragment of
the working program with `|` on each side, then give the replacement that
breaks it. The first-error check uses the replacement's actual byte range.
If two changes are needed, isolate them: `wrong-tuple/each` and
`inference/reroot` use the same valid tree but break different parts. Keep the
original combination separately: `reroot/packed-untyped` checks the location
and follows the advice before verifying the remaining tuple error. It does
not count as a one-cause snapshot.

`build-locations` compares the full compiler build with the file's error list
before any fix changes the workspace. Compare sorted `(start, end, code)`
triples, preserving duplicates. Reject missing locations, non-program files
and invalid byte ranges. Comparing the CLI panel with the editor alone is not
enough: both can omit an error attached to a standard library default.

`tests/quality/reader.tsv` pins every failed mechanical check independently
of the rendered snapshot. Recording a new snapshot cannot clear failures in
reporting, location, error count or repair. Apply each offer in isolation:
`fix-checks` means the result compiles, while `fix-restores` requires exactly
the intended text. A different fallback can compile and still miss the intent;
this is not a claim that no other program is valid. When the requirement
calls for a repair, add the case to `requires_repair` so offering nothing
also fails. Compare paired reports directly where the complaint is about
consistency, as in subtraction with an optional on either side.

`run_each_suggested_repair` executes each generated matrix offer alone
against its intended control. Use both `None` and `Some(1)` for optional
operands, enter the edited match arm, and use an outer lookup large enough
for the intended index. Do not execute arbitrary corpus programs here.
Controls must exit successfully and print an answer. Truncation, limits,
cancellation and build failures fail the test, not the baseline.
`tests/quality/repairs.tsv` pins traps (`exits`) separately from different
stdout on normal exit (`answer`). The key is case, input state, error index
and offer index. Matching one input is not proof of equivalence, and a
conditional suggestion that traps is review debt, not necessarily a compiler bug.

For a human decision copy the first two fields (case ID and fingerprint) from
the generated index to `tests/quality/reviews.tsv`. Append, tab-separated,
`approved` or `rejected`, reviewer, date and their exact reason. Remove stale
rows when the candidate or its rubric changes. The fingerprint covers the
exact snapshot bytes and the matching line of `cards.tsv` without its line
ending, each followed by a NUL byte. Changing a card invalidates decisions
for that family. The default is unreviewed. Never bulk approve.

`python3 scripts/reader_batch.py` emits JSON for one unreviewed snapshot per
kind without an approval, chosen by the smallest SHA-256 of the case ID so
wording edits do not shuffle the queue. `--kind wrong-index` lists all pending
contexts for just that kind. Show only `program` and `shown` first (empty
means no output); ask for the next edit, then reveal `answer`, `must` and
`avoid`. A review covers that exact case only, never its neighbours. A rejection
still blocks the milestone even if a different case of the same kind passes.

Use `python3 scripts/reader_batch.py --check-replies replies.tsv` to check
the six fields above against the committed snapshots before copying the new
rows to the ledger. This validates identity and format, not authorship. Review
the diff with the reader's original response and rerun the snapshot test.

## 1. The claim this checker exists to make

> For every kind of mistake, in every kind of place, a person shown only the broken
> program and what the tool printed would know what to do. And a person has looked.

The output checker can pass on a message that is true, complete and well formed and still
does not help. Only a reader can tell. The first design used a model as the reader and
scored it. Ryan's direction, which this document follows: use agents to **generate** the
cases systematically, store each as a **text snapshot** that is quick for a person to
judge, and keep models out of judging and out of CI.

The relevant precedent is Rust's UI testing:
keep the input beside its rendered output and review changes as diffs. Here we also
track which combinations of mistake and context produced those inputs.

## 2. The case and its snapshot

A case is a correct program, one mistake, and what was meant. Its snapshot is one text
file showing exactly what a user would see.

```text
# tests/snapshots/errors/optional-used-as-value/call-argument/cf1083e.snap
cell: optional-used-as-value / call-argument
status: unreviewed
from: matrix corpus/problems/cf1083e/port.cp seed 1
meant:
    14 |     let i = pos.first_ge(x) ?? n
mistake:
    14 |     let i = pos.first_ge(x)
--- program (around the mistake) ---
    12 | fn count(pos: [Int], x: Int, n: Int) -> Int:
    13 |     // first position not before x
    14 |     let i = pos.first_ge(x)
    15 |     return n - i
--- shown ---
error[E0302]: expected `Int`, found `?Int`
   15 |     return n - i
      |                ^
   = help: ...
--- fix offered ---
none
--- gates ---
on-the-mistake: no (error is on line 15, mistake on line 14)
only-error: yes
fix-restores: no fix
```

(The message text above is illustrative, not recorded output.)

| Part | Rule |
|---|---|
| `cell` | mistake entry / context, from the shared catalogue and inventory |
| `status` | `unreviewed`, `approved`, or `rejected: <reason in Ryan's words>` |
| `from` | `matrix ...`, `newcomer ...`, or `report <link>`: enough to regenerate |
| `meant`, `mistake` | the changed lines, before and after |
| program | at most about 12 lines around the mistake; the whole file is regenerable |
| shown | the tool's output **as rendered for the user**, byte for byte |
| fix offered | the text after applying the first fix, as a diff against `meant`, or `none` |
| gates | computed, section 4 |

A message change rewrites `shown`, and the status of every affected snapshot drops to
`unreviewed`. So a wording change cannot land without its effect being visible as a diff,
and approved means approved for that exact text.

## 3. Where cases come from

Two generators, both run by agents, offline. Their output is committed; nothing at test
time calls a model.

**The matrix.** Mistake entry by feature by context. The entries are the shared catalogue
([README.md](README.md)), above all the valid-syntax class ([outputs.md](outputs.md) work
item O4). For each cell, instances are made mechanically in real solutions. Agents are
used where a mechanical transformation cannot produce a natural instance: an agent is
given the cell ("a wrong callback shape passed to `sort(by:)` inside a lambda") and a
correct program, and writes the mistaken version and the intended one. Each agent-written
case is checked mechanically: the `meant` program checks clean and passes its tests; the
mistaken one differs in one place.

**The simulated newcomer.** An agent is given a corpus problem statement and only the
public docs, and writes a solution, running the checker as it goes. Every program it
submits to the checker that fails is kept, with the program it ended on as `meant`. This
finds mistakes nobody listed. Each kept case is then assigned to a cell; a case with no
cell is a new catalogue entry, which the matrix then applies everywhere. Vary the agent's
background (C++, Python, Rust habits) by instruction. `corpus/newcomer/` already holds
problems used for an earlier newcomer exercise.

**Reports.** Each of Ryan's reports is a case, entered by hand, then assigned a cell the
same way.

**Expected-warning cases.** A mistake where today the tool says nothing (a variable read
before it is set, `ans += char` in a loop). `shown` is empty; the gate "something is
reported" fails. These cannot come from a rule over outputs, since there is no output.

## 4. The gates (mechanical, every commit)

Computed for every snapshot, whatever its status.

| Gate | Passes when |
|---|---|
| on-the-mistake | the first error's span touches the changed text |
| only-error | there is exactly one error for a single mistake |
| build-locations | the build and file report the same nonempty set of errors by code and byte range, with the same multiplicities |
| second-error-kept | for two-mistake cases: after fixing the first, the second is still reported, with the same text as when it is alone |
| fix-restores | if a fix is offered, applying it gives `meant` exactly |
| something-reported | for expected-warning cases: there is output |
| one-cause-at-a-time | for a 2 by 2 table of two independent changes: each cell reports exactly the errors of the changes it contains |

Each gate is a ratcheted count. The two seeded tables on main (a comma after a match arm
with and without a fallback arm; a second dot in a chain) are the first instances.

## 5. Review

Nobody reads ten thousand snapshots, so:

- **One representative per cell** is the review unit, chosen by hash. Ryan marks it
  approved or rejected with a reason. The rest of the cell is covered by the gates and the
  output checker's rules.
- **Review is in cell order**, so neighbours are seen side by side: the same mistake in a
  call argument, a lambda, a match arm.
- **A rejection reason is a rubric line.** It goes into [rubric.md](rubric.md); if it is
  countable it becomes an output-checker rule, which then judges the whole cell.
- **Rejected snapshots are the work queue,** ordered by how many cases share the
  template.

A model may be used for one optional thing: ordering which unreviewed representatives a
person looks at first. It never sets a status.

## 6. Scores and release thresholds

| Number | Release **[default]** |
|---|---|
| Cells with at least one case | 100% of catalogue entry by context cells that are grammatical |
| Gates: on-the-mistake, only-error | 99% of cases |
| Gate: fix-restores | 98% of cases with a fix |
| Representatives reviewed | 100% |
| Representatives approved | 95% |
| Rejected with no linked rubric line or work item | 0 |

## 7. What this checker cannot tell us

- Whether real users succeed. The only real measure is what they do next after an error
  (the editor design's error-to-fix rate, which needs usage logging).
- Anything about a mistake that is in no cell: the newcomer generator and reports are the
  only way in.
- Timing and while-typing behaviour: the session checker.

## 8. Decisions for Ryan

| # | Decision | Default |
|---|---|---|
| 1 | Models judge nothing and do not run in CI | agreed 2027-01-01 |
| 2 | Budget for generation runs (agents writing cases) | measure on 20 cases first, then ask |
| 3 | How review happens | a batch of representatives as one text file per kind of mistake, marked up inline |

## 9. Building it

Read [README.md](README.md) "Rules for whoever builds these" first.

### 9.1 Where things are

| Thing | Path | Exists |
|---|---|---|
| Seeded tables and the first gates | `crates/cpl-cases-bin/tests/diag_rules.rs` (`seeded_tables_give_one_error_per_change`), fixtures in `crates/cpl-cases-bin/tests/seeded/` | yes |
| Their known failures | `tests/debt.toml`, item `diag-seeded: ...` | yes |
| Habit programs with intended fixes | `crates/cpl-cases-bin/tests/habits/*.cp` (134), checked by `habits.rs` | yes |
| Mutation kinds | `crates/cpl-cases-bin/tests/mutants/mod.rs` | yes |
| Rendering one program's errors | `cargo xtask run FILE.cp --check` prints `check: program:LINE:COL: CODE: message` and `= help:` lines | yes |
| Snapshots | `tests/snapshots/errors/<entry>/<context>/<name>.snap` | no |
| Snapshot test | `crates/cpl-cases-bin/tests/snapshots.rs` | no |

### 9.2 Work items, in order

**N1. The renderer.** Decide the one text form a snapshot's `shown` uses. It must be what
the user sees, with the source line and caret: use `cpl_api::render_diagnostics` from
`crates/cpl-api/src/render.rs`, as `crates/cpl-cli/src/check.rs` does. If the editor card shows different text from the command
line, snapshot both under separate headings; that difference is a finding for the output
checker's family F.
*Done when:* a unit test renders one registry trigger and the text matches what the
command line prints for it.

**N2. The snapshot file and the test.** Write, read and regenerate `.snap` files. The test
regenerates `shown`, `fix offered` and `gates` for every snapshot and fails on any
difference; a bless switch, as `cargo xtask cases --bless` has for the conformance cases,
rewrites them and resets changed ones to `unreviewed`.
*Done when:* the six seeded cells (four match, two chain) exist as snapshots, and changing a message in
the compiler makes the test fail with a readable diff.

**N3. Gates over all snapshots,** each a count in `tests/metrics.toml`.
*Done when:* counts are recorded and the seeded debt row is expressed through them.

**N4. Matrix cases from existing generators.** One representative plus a small sample per
(mutation kind, context) and per habit. These are syntax-level, so expect them to be
rejected mostly for cascades.
*Done when:* every existing catalogue entry has snapshots and the cell table prints.

**N5. Matrix cases for the valid-syntax class,** as soon as [outputs.md](outputs.md) O4
has entries. This is the set Ryan most needs to see.

**N6. Agent-written instances.** A playbook for a child session: given a cell and a
correct program, produce `meant` and `mistake`; the harness verifies and writes the
snapshot. Run on 20 cells, measure cost and how many instances pass verification, report
to Ryan before scaling.

**N7. The simulated newcomer.** A playbook for a child session: a problem statement, the
public docs only, no access to the corpus solution; keep every failing check. Start with
the problems in `corpus/newcomer/`.

**N8. The review batch.** A command that writes the unreviewed representatives of one
mistake entry into one file in cell order, and one that reads statuses back from a marked
copy.

### 9.3 Traps

- **Show what the user sees.** A snapshot of an internal debug form teaches nothing. If
  the playground shows a card with a "More" section, the snapshot shows both parts.
- **Keep them small.** A 170-line program with one error is unreadable in review. Cut
  context; keep the regenerating recipe in `from`.
- **Determinism.** Snapshots are bytes. No paths that differ by machine, no timings, a
  stable order for multiple errors.
- **Agent-written cases drift toward what agents get wrong, not what people get wrong.**
  Keep them labelled by source, report by source, and weight reports and recordings
  higher when choosing representatives.
- **The newcomer must not have seen the answer.** Do not give it the repo. Give it the
  rendered docs and the checker.
- **Do not approve on Ryan's behalf.** An agent may mark a snapshot `rejected` with a
  reason; only a person's review sets `approved`.
- **Churn.** A change to a shared phrase invalidates hundreds of approvals. That is
  intended: the representative is re-reviewed once and the rest follow the gates.

### 9.4 What to ask Ryan

Review batches. The budget after N6's measurement. Any rejected snapshot where the honest
message is "the language cannot do this": that goes to `plan/QUESTIONS.md`.
