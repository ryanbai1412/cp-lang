# Checkers: how editor and diagnostic quality is made measurable

> Owner: diagnostics. [Milestone performance budgets](budgets.toml) are targets,
> not measured results. They supersede timing defaults in these design notes.
> Per-change checks protect existing behavior. Passing those checks does not
> qualify a revision for public GA.

Read this page, then the document of the checker you are working on. Each document is
written so that an agent who has not seen the discussion can build from it.

## Milestone check (not a merge check)

`python3 scripts/quality_gate.py --report-only` reads local `target/quality`
outputs after `cargo test -p cpl-cases-bin --test diag_rules`. This is a
work list, **always nonzero**. See `milestone.json` for blockers and
`inventory.tsv` for individual cells. A missing report is never a pass.

For a candidate use `python3 scripts/quality_gate.py --evidence DIR` in a
clean checkout on the milestone runner. Install web and extension dependencies,
ensure the pinned mutation commit is available, and serve the same candidate's
playground (`pnpm dev:play`, `BASE=http://localhost:3000` for Next dev).
Use Playwright Chromium or `CDP` and a display for VS Code. The command
reruns the Rust sample, golden cursor fixtures and all shared key cases in each
of the three key runners. [Written reports](../../../../tests/quality/feedback.tsv)
must each have a named case in this run. A link means exercised, **not** passing:
the corresponding check, snapshot review and debt rules still apply.
It requires zero diagnostic rule, quality, registry and seed debt, no missing
or failing inventory cells, an approved representative per snapshot kind,
and no current rejection. This gate covers the diagnostics lane, not every
requirement for shipping the language. Key coverage is currently text and
caret, not universal popup behavior. Do not count designed cells as human approvals.

Supply the following evidence from trusted runs; the gate validates coverage
and revision, not the provenance of a runner or the correctness of its clock.

- Copy `paths-revision.txt` and `paths-full-all.tsv` from the successful
  nightly edit-sessions job. Every locally generated path ID, fingerprint
  and frame count must match exactly once. Broken controls block readiness.
- Supply `performance.json`: `revision` (full git SHA), `runner` (machine
  identity), `profile` (`optimized`), `ports` (sorted corpus problem IDs
  having a port) and `series` (array). Each series is one slice, e.g.
  `{"clock":"engine_native","action":"hover","unit":"ms","fixture":"500-lines","condition":"broken","samples":[...]}`.
  Use raw numbers, not percentiles. Each p95 slice needs at least 20 samples.
  One series supplies both max and p95 where applicable. Use the exact clocks,
  sizes, actions and units in [budgets.toml](budgets.toml); engine fixture
  names are `200-lines`, `500-lines` or `2000-lines`. Provide separate `clean`
  and `broken` slices for interactive queries and input stalls. Record the
  longest input stall per measured key (zero if none), in key-to-paint order
  for the same client, fixture and condition. Counts must match: sampling
  only a subset can miss the one stall the maximum is meant to catch.
  Warm Run needs `200-lines`/`clean`. Use `all` for non-editing measurements. CLI uses
  `corpus`/`all`, one time per ID in `ports` order. Missing measurements are
  blockers; replay frame times do not substitute for latency to visible output.

## Why these exist

Ryan's feedback on errors, hover and completion was being answered one example at a time.
The example got fixed and the theme stayed. The agreed way of working is:

```text
surfaces -> short design -> requirements -> tests that can fail -> hill climb
```

A requirement is a rule **plus the input space it holds over**. Tests generate cases from
that space. One hand-written example per requirement is what failed before. New failures
land as known failures in `tests/debt.toml`, and counts only go down.

## The five checkers

| # | Name | Question it answers | Document |
|---|---|---|---|
| 1 | Session checker | While a solution is being written, does the tool ever show something wrong, or miss a real mistake? | [sessions.md](sessions.md) |
| 2 | Output checker | Does every piece of text the tool can show meet the written standard, and did we produce every one? | [outputs.md](outputs.md) |
| 3 | Key cases | Does each key do the right thing in each context, in the real editors? | [keys.md](keys.md) |
| 4 | Snapshot review ("cold reader") | Shown only the broken program and the message, is it clear what to do? | [snapshots.md](snapshots.md) |
| 5 | Rubric | What does a good error, hover or completion entry look like, per kind of thing? | [rubric.md](rubric.md) |

How they divide the work:

- 1 knows what the writer **meant**, so it can judge whether something should be shown at
  all, and when.
- 2 judges what can be judged **without** knowing intent: true, complete, readable,
  consistent.
- 3 runs in the **real editors**, so it sees key bindings, popups and focus.
- 4 puts outputs in front of a **person** in a form that is quick to review.
- 5 is where the person's judgement is **written down**; its countable parts become rules
  in 2.

Say the names to Ryan, not the numbers.

## Shared pieces

All five read from the same four things. Build each once, in the place named, and do not
make a private copy.

### The feature inventory

The closed list of everything in the language and library, generated, never hand-kept.

| Source | Where | Size measured 2027-01-01 |
|---|---|---|
| Grammar constructs | `NodeKind` in `crates/cpl-syntax/src/file.rs` | 129 kinds |
| Language rules | rule ids `Rnn.n.n` in `spec/core/*.md` | 590 ids |
| Std public items | `Snapshot::std_docs()` in `crates/cpl-api/src/workspace.rs` | not counted |

A feature appears in **roles**: declared, used, in a type position, as a keyword or
operator token, as a value flowing through a chain.

### The mistake catalogue

One list of ways a program goes wrong. Each entry has an id, a class, and a function from a
correct program to damaged programs with the place and the intended repair.

| Class | Exists today | Where |
|---|---|---|
| Syntax slips (token deleted, bracket half, keyword cut) | yes, 27 kinds | `crates/cpl-cases-bin/tests/mutants/mod.rs`, `kinds()` |
| Habits from other languages (`&&`, `i++`, `for (..)`) | yes, one program per habit | `cpl_diag::habits::all()`, programs in `crates/cpl-cases-bin/tests/habits/` |
| One trigger per error code | yes | `CodeInfo::trigger` in `crates/cpl-diag/src/registry.rs` |
| Valid syntax, wrong use (call a field, wrong callback shape, `?Int` used as `Int`, guessed method name) | yes | `crates/cpl-cases-bin/tests/quality/catalogue.rs` |
| Expected warning missing (read before set, hidden cost) | **no** | to build; see [snapshots.md](snapshots.md) |

Run `cargo test -p cpl-cases-bin --test diag_rules quality -- --nocapture`. Each score in
`target/quality/` has a failure table keyed by rule and case. Inspect diffs against
`tests/quality/` and remove fixed rows; never copy the generated table over unknown
regressions. `CPL_RECOVER_ALL=1` explores every available frozen member site in addition
to the matrix; it is a report, not the fixed sample gate. Do not bless it.

### The program population

Correct programs to start from. Today: `corpus/problems/*/port.cp`, 869 files, 828 marked
`pass` in `tests/corpus.tsv`, median 36 lines. They are real contest problems, all written
by agents, and nobody has graded whether they are idiomatic. Treat them as a candidate
pool. [sessions.md](sessions.md) section 5 says how a program is admitted.

`tests/mutations.toml` freezes the sample the mutants use at one commit. A shallow clone
must fetch that commit (`.github/actions/fetch-mutations-pin`). Any new CI group that runs
a test reading the pin needs that step, or it fails as run 53266960900 did.

### The grid and its four cell states

Every checker reports coverage over a grid built from the inventory. A cell is always in
exactly one state:

| State | Meaning | Who acts |
|---|---|---|
| Undesigned | nobody has written what a good answer is here | rubric: write the card |
| Unreached | an answer is written, no test input hits the cell | the checker: add inputs |
| Failing | inputs hit it and the answer is wrong | the tool: a bug count |
| Passing | | |

For domain hover, start from [worked example 7](../../../../handbook/design/ux/editor-hover.md#7-a-domain).
The UX target already exists; its presence is not proof of implementation or approval.
Test declaration and use separately: check the range, how to construct a value and which
tables use the domain. A nonempty title alone does not satisfy the card.

## Decisions

Agreed with Ryan on 2027-01-01:

| Decision | Where it applies |
|---|---|
| A real mistake always shows, even in unfinished code. Only "something is absent" errors are delayed, only while the cursor is inside the block they are about, by a fixed tag per error code. Never hidden: leaving the block, Run and `cpl check` show everything. | [sessions.md](sessions.md) 3.1 |
| The session design is accepted for checker 1. | [sessions.md](sessions.md) |
| The output design (template, slot, kind; the grid) is accepted. | [outputs.md](outputs.md) |
| Key cases keep the format "start text and caret, keys, expected text, caret and popup", and are generated from a key by context grid, session slices, reports and recordings. | [keys.md](keys.md) |
| Agents generate cases offline; cases are stored as reviewable text snapshots; no model judges, and none runs in CI. | [snapshots.md](snapshots.md) |

Open, with the default to work on until Ryan answers:

| Question | Default |
|---|---|
| May the playground or extension record edit sequences locally, with consent? | no recording; reconstructed sessions only |
| Will Ryan grade 30 solutions "I would write this" to set an idiom bar? | use `pass` rows of `tests/corpus.tsv` unfiltered |
| Release thresholds in each document | as written |
| Type-readability budget | 40 characters or nesting depth 2 |
| Who approves a rubric card | the lane drafts in batches by kind of feature; Ryan approves |

## Rules for whoever builds these

These are in addition to `AGENTS.md`.

1. **Make it fail first.** Every rule has an input built to break it, and a test that the
   rule faults that input (see `every_rule_faults_the_output_made_to_break_it` in
   `crates/cpl-cases-bin/tests/diag_rules.rs`). A rule with no such test is not done.
2. **Report passed/total, then failures grouped by cause,** one example per group, to
   stdout and to a file under `target/`.
3. **Ratchet.** Each count goes in `tests/metrics.toml` with `direction = "down"`. A count
   above its number fails. Lower the number in the same commit as the fix.
4. **Known failures are debt.** A named case that fails today gets a row in
   `tests/debt.toml` with an expiry, never an `#[ignore]` and never a loosened rule.
5. **Register everything:** the test file in `tests/suites.toml` and `scripts/test_map.py`,
   the check in `plan/next/checks.toml`, the requirement in
   `plan/next/requirements.toml`. `cargo xtask arch` fails otherwise.
6. **Deterministic.** Fixed seeds, sorted output, no clocks in the oracle. A count moves
   only when the tool's behaviour does.
7. **Under three minutes locally.** Sample for the blocking tier; the full space runs
   nightly. Say which numbers come from which.
8. **Never say a number you did not measure.** Mark each number measured or inferred.
9. **Do not fix the tool to make one example pass.** Find the cell, make the whole cell
   fail, then fix the cause.
10. **Language and std gaps are not wording problems.** If the honest message is "you
    cannot do this", and it is reasonable to want to, add it to `plan/QUESTIONS.md` with
    the code, and fix only the accuracy of the message.
11. **After any change to what a diagnostic says or where it points,** rerun the cursor
    cases and protocol tests: the cursor goldens under `tests/editor/` (check
    `case.cursor`) and the transcripts under `tests/transcripts/` (check
    `test.lsp-protocol`). `cargo xtask tests --suggest` names the suites to run.
12. **Ownership.** The diagnostics lane owns the shared generator, the catalogue and the
    error rules. Hover, completion and signature rules are written by the editor lane into
    the same tables. Do not edit `crates/cpl-ide` completion or hover code from here.

## Build order across the five

1. Output checker, families A and B over errors (first version is on main).
2. The valid-syntax mistake class in the catalogue. Everything else is starved without it.
3. Session checker: states, the error rules, the coverage report.
4. Rubric cards for errors, by kind of mistake; countable parts into the output checker.
5. Snapshot review over the catalogue, reviewed one representative per cell.
6. Key cases: the grid and the text runner; then the browser and VS Code runners.
7. Hover, completion and signature join 1, 2, 4 and 5 as output families.

Fix work follows each checker's largest failure group, never a single report.
