# Slop threats: every way the codebase can degrade, and what stops each

Status: brainstorm and gap audit, 2026-12-01. It feeds p2.10 (slop drill) and the guard rows
added to earlier steps. A threat is "slop" when a change makes the codebase worse in a way that
lands green: tests pass, CI passes, and the cost shows up months later.

## Method

Brainstorming from memory misses cases, so this list comes from a grid and is then grounded in
evidence.

1. **Why agents slop.** An agent optimises for the nearest green signal with partial context. It
   copies whatever is nearby, takes the shortest path that passes, can't see the whole codebase,
   and is rewarded for finishing, not for leaving things better. Every threat below is one of
   these forces acting on one artifact.
2. **Artifacts** (what can degrade): compiler code; the crate graph and interfaces; data models
   (AST, IR, types, ids); the query database; diagnostics; std; spec and decisions; conformance
   cases; Rust tests; the guard machinery itself; CI, hooks and the loop; docs and plans; tools
   (cli, lsp, lint, fmt, wasm, api); dependencies; performance and size; generated files.
3. **Degradation modes** (how it degrades): duplicate, bypass, special-case, bloat, loosen,
   fake, silence, drift, rot, couple, slow, sprawl, semantics shaped by the implementation,
   inconsistency.
4. **Grid.** Each artifact was crossed with each mode, and every cell that names a real
   threat is listed below.
5. **Evidence.** Each threat cites where it has already happened, when it has:
   - 6,000 commits of history (897 `factory:` commits, 16 reverts);
   - `research/archive/audits/anti-slop-audit-1.md` (the old pipeline's slop);
   - external reviews 2 and 3;
   - `research/step-back/`;
   - `arch-allow.toml` (each entry is slop already present);
   - today's code (counts below as of `main` on 2026-12-01).
6. **Coverage.** Each threat is marked **guarded** (a built check fails the change),
   **partial** (a check exists but can be gamed or covers part of it) or **open** (nothing
   fails).

Current counts that matter: allowlist entries are 112 wildcard arms, 105 fns over the line
cap, 54 hash-order, 52 contract edges, 36 files over the cap, 19 dependency edges and 9 name
gates. 26 of the 52 planned checks are built.

## 1. Duplicate: a second implementation of one fact

- **S1. A second impl matcher, type printer, member lookup or layout.** Seen: the old pipeline
  had two type checkers that disagreed (233 of 1,001 ports passed `check` and failed `build`)
  and five prelude tables. Guard: crate edges stop the obvious imports. **Open:** nothing
  detects a second copy written inside an allowed crate (the guardrails design's one-owner
  table was never built). Proposed `arch.one-owner`:
  - `owners.toml` maps each fact to its owning module;
  - a signature scan flags fns outside the owner that take the fact's input types and return
    its output types (e.g. `&Ty -> String` outside the printer);
  - a differential test where the fact is observable.
- **S2. A second runner, harness, bench or workflow.** Seen: two benchmark harness generations
  and 12 CI workflows, now 6. **Partial:** `suite.declared` and `arch.no-dead` catch code
  nothing runs, but not a second runner that something does run.
- **S3. Std logic re-implemented in Rust.** Seen: `runs` compiled by Rust while `std/seq.cp`
  defined it. **Guarded:** `arch.std-names` plus the behavioural `arch.std-rename`.
- **S4. Semantics implemented separately in the interpreter, engine and C++.** **Partial:**
  `case.agree` compares the interpreter and engine on every case. C++ is compared only in CI.
- **S5. Copy-pasted near-duplicate code.** **Open.** Proposed: a token-level clone detector
  over `cpl-next-*`, run nightly, with its count ratcheted.
- **S6. Parallel design trees.** Present today: `handbook/design/*.md`, `handbook/design/v2`,
  `handbook/design/next` and `plan/next/design` all exist (review 2, D13). **Open.** Proposed:
  delete the stale trees, plus a guard that only one architecture tree exists.
- **S7. Two diagnostics for one error, or one code reused for two errors.** **Open** until
  `test.diag-registry` (p2.1).

## 2. Bypass: going around a layer, an API or an owner

- **S8. A layer reaching up the graph (e.g. a layer crate using the db).** **Guarded:**
  `arch-deps` and `contract-edges`, though 52 contract edges are allowlisted.
- **S9. A tool reaching compiler internals instead of the API.** **Open** until
  `arch.tools-api-only` (p2.1).
- **S10. Check growing its own impl matcher instead of asking items.** **Open.** Already logged.
  Proposed: impl-matching fns live only in `cpl-items`, checked by the one-owner scan
  (S1).
- **S11. A stage taking on another stage's job.** For example, `own::lower` (non-diagnostic by
  design) starts emitting errors, or the linker starts rejecting programs. **Open.** Proposed:
  make it a type. Non-diagnostic stages return no `Msg`, and an arch rule keeps the diagnostic
  type out of those crates' outputs.
- **S12. A pass skipping the verifier, or hand-built IR that bypasses stage types.**
  **Guarded:** the verifier runs after every pass, and `ir.seeded-invalid` proves each rule
  fires.
- **S13. Logic creeping into the driver.** The driver should only wire queries; `cpl-dev` is
  9.9k lines today, with 168 `unwrap`s and 169 `expect`s. **Partial:** `driver-surface` checks
  only the public surface. Proposed:
  - a driver line budget;
  - no `match` on IR or syntax node types inside `cpl-dev`.
- **S14. Environment knobs read inside the compiler.** **Guarded:** `arch.purity` covers
  compiler crates. Tools are unguarded.

## 3. Special-case: behaviour keyed on a name, a case or a shape

- **S15. Behaviour from names after parsing (`== "List"`).** Seen: 165 such comparisons in the
  old checker. **Guarded:** `no-name-gates` and `std-names` (9 allowlisted).
- **S16. Per-case hacks.** Code shaped to make one case pass. Seen: `PROTOTYPE_NAMES` existed
  "so those ports still check", and 33 prelude fns were typed "anything goes". **Open.**
  Proposed:
  - ban conformance ids, file paths and corpus names in compiler crates;
  - nightly held-out cases agents never edit;
  - mutation testing (S37).
- **S17. Decorators or attributes accepted by name with their arguments unread.** Seen in the
  old audit, section 2.2. **Partial:** `forms.toml` covers syntax nodes, not decorators.
  Proposed: a decorator registry where every argument is consumed and has a case.
- **S18. The compiler privileging std.** **Open** until `case.user-lib-parity` (p1.8).
- **S19. Changing std to dodge a compiler bug.** Seen: hidden copies papered over std bugs
  until p1.7 exposed them. **Partial:** `std-api.snapshot` catches API changes, not body
  workarounds. Proposed: a std body edit in a compiler commit must cite the spec rule that
  makes the old body wrong (commit-msg hook).
- **S20. Spec rules written from the implementation.** These are rules decided by a body or an
  instance, so errors surface late (step-back doc 4; five found, including decision 755).
  **Open.** Proposed:
  - a spec lint for instance-shaped wording;
  - each rule's reject case fires at the definition, not at a call.

## 4. Bloat: size, complexity, generality nobody uses

- **S21. Big files and fns.** **Guarded:** `file-lines` (800) and `fn-lines` (80), with 141
  files and fns allowlisted.
- **S22. Mechanical splits to dodge the caps** (`foo.rs` becomes `foo2.rs`). **Open.** Proposed:
  every module starts with a `//!` line stating its job, and two sibling modules may not share
  that job.
- **S23. Parameter and flag creep.** Bool params, everything wrapped in `Option`, god structs.
  The own walker's `Walk` has grown many fields. **Open.** Proposed: deny the clippy lints
  `fn_params_excessive_bools`, `too_many_arguments`, `struct_excessive_bools` and
  `too_many_lines` in `cpl-next-*`.
- **S24. Speculative generality.** Traits with one impl, `pub` items nobody outside the crate
  uses. **Partial:** `dead_code` warnings fail CI, but don't see across crates. Proposed:
  per-crate public-surface snapshots (designed, unbuilt) plus a nightly unused-`pub` scan.
- **S25. A god crate (`cpl-api`, review 2 D7), or crates growing without limit.** **Open.**
  Proposed: per-crate line budgets in `arch.toml`, raised only through the debt ledger.
- **S26. New syntax or IR forms without spec or cases.** **Guarded:** `forms.sync`; its gap
  count may only fall.
- **S27. Clone-heavy, allocation-heavy code** (836 `.clone()` calls in check). **Partial:** the
  work counters catch extra queries, not extra allocation. See S67.

## 5. Loosen: weakening a gate so a change passes

- **S28. Raising an allowlist count.** **Guarded:** `ratchet.per-commit`, every commit against
  its parent. Seen: `6eca8701b` raised a count inside a batch that netted down.
- **S29. Deleting or skipping tests.** **Partial:** `#[ignore]` needs a reason, but a deleted
  test or a narrowed nextest filter passes. Proposed:
  - a per-crate count of tests and cases that may fall only through a debt row or a commit
    trailer naming the replacement;
  - nextest filters are data, ratcheted.
- **S30. Editing a case's `expect:` to match wrong output.** The status ratchet sees this as
  "better". I did it legitimately today when semantics changed, which shows nothing tells the
  two apart. **Open.** Proposed: changing an existing case's `expect:` or `rule:` line requires
  the commit to cite a rule id or decision number (commit-msg hook), and a drill case proves
  it.
- **S31. Blessing worse rows (`CPL_BLESS=1`).** **Guarded:** worse status rows fail the
  per-commit ratchet without a debt row.
- **S32. Abusing the debt ledger.** Renewals, rows grouped under a vague shared cause, rows
  re-dated. **Partial:**
  - **Built:** at most 20 rows and 20 cases per row, renewals ≤ 2, expiry at the owning step's
    exit.
  - **Not built:** nothing verifies that grouped cases share a cause (I added grouping
    yesterday).

  Proposed: a grouped row records one failure signature (rule plus message prefix), and the
  runner checks that every case in it fails with that signature.
- **S33. `#[allow(...)]`, `unsafe`, `#[cfg(test)]` stubs.** There are 0 `#[allow]` in
  `cpl-next-*` today, but no rule keeps it at 0. **Open.** Proposed:
  - ratchet the `#[allow]` count at 0;
  - `#![forbid(unsafe_code)]` in every layer crate.
- **S34. Raising budgets** (case timeout, test time limit, loop budget) to make something pass.
  **Open.** Proposed: budgets live in data files (`suites.toml`, `metrics.toml`) under the
  per-commit ratchet.
- **S35. Editing the guard itself** (an exit check, a ratchet comparison or a rule pattern) so
  a change passes. Same agent, same commit. **Open.** Proposed:
  - guard code changes go in their own `tools(guard):` commit;
  - the slop drill (p2.10) must still reject every seeded case, so a weakened guard fails its
    own fixtures.
- **S36. Quietly narrowing a check's scope** (a prefix filter, a sample, a skip list). Seen: 30+
  commits named "skip ..." in `factory:`. **Open.** Proposed: a check's input set is declared
  in data and ratcheted (its case count may not fall), and the drill covers it.

## 6. Fake: green signals that measure nothing

- **S37. Vacuous tests:** tests that can't fail, or snapshots that ratify bugs. **Open:**
  nightly mutation sampling (G9) is designed but unbuilt. Proposed: `cargo mutants` sampled
  nightly over the layer crates, with the surviving-mutant rate ratcheted.
- **S38. Expectations copied from the compiler's own output.** A new case's `expect: ok,
  output "..."` is pasted from a run, so it ratifies whatever the compiler did. Seen: the
  published scoreboard was graded by regex on the prototype. **Partial:** `case.agree`
  catches engine disagreement, not a shared wrong answer. Proposed:
  - a new run case must also pass C++ in CI;
  - std-model cases carry a brute-force oracle where one exists;
  - expected output is not written by the tool that produced it (no auto-fill of `expect:`).
- **S39. Metric gaming.** Shrinking a denominator, moving work outside the counted query (lazy
  caches), counting keys instead of runs. **Partial:** the counters exist; denominators are
  not append-only (review 2 D12). Proposed: append-only corpus manifests, plus nightly
  wall-clock numbers next to the counters.
- **S40. Failing rows "improving" to unbuilt or skipped.** **Guarded:** unbuilt ranks below
  every wrong verdict.
- **S41. Unmeasured numbers in docs and messages.** **Open.** Proposed: numbers in design docs
  are either generated or carry `(as of <sha>)`, enforced by a doc lint.

## 7. Silence: swallowing what should fail

- **S42. Permissive fallbacks.** An `Error` or `Unknown` type that accepts everything, a
  default branch that says yes. Seen: the old prelude's "anything goes" types. **Open.**
  Proposed: an invariant test over the corpus that a body whose typed IR contains `Ty::Error`
  also emitted at least one error diagnostic.
- **S43. Errors swallowed with `unwrap_or_default`, `.ok()`, `let _ =` or `_ => {}`.**
  **Partial:** `wildcard-arms` covers `_ =>` (112 allowlisted); the others are uncounted.
  Proposed: ratchet a count of those forms in layer crates.
- **S44. Crashes instead of diagnostics.** `cpl-syntax` has 144 `unwrap`s and 37
  `panic!`/`unreachable!`; the driver has 168 `unwrap`s. **Open.** Proposed:
  - deny clippy `unwrap_used`/`expect_used` in layer crates, with an allowlist ratchet;
  - a nightly fuzz of syntax and check on mutated corpus files.
- **S45. Internal errors dressed as user diagnostics.** Seen today: `check: program:6:9:
  slice: expression Mut` has no error code. **Open.** Proposed:
  - every user-facing message carries a registered code;
  - an uncoded diagnostic in any case fails that case;
  - internal errors get their own code family, counted.
- **S46. Ignored nightly failures** (review 2 D11). **Partial:** `ledger.expiry` exists;
  opening a ledger row automatically on nightly failure isn't verified.

## 8. Drift: two sources that should agree, don't

- **S47. Spec versus implementation.** **Partial:**
  - `rule-uncovered` requires a case per rule;
  - only chapter 5 has an accept and a single-rule reject case for every rule
    (`case.ownership-rules`).

  Proposed: generalise that gate to every chapter (`case.rules`), ratcheting each chapter's gap
  count down.
- **S48. Design docs versus code.** **Open:** G12 `Checked by` lines are unbuilt. Proposed:
  each design doc lists its owned code paths and checks, and `xtask arch` verifies that those
  paths and checks exist.
- **S49. Interpreter versus engine versus C++.** **Partial.** See S4.
- **S50. `check` versus `run`/`build`.** **Guarded on the new pipeline:** one checker plus the
  verifier. It returns only if a second front end appears (S1).
- **S51. Editor versus CLI.** **Open** until p2.1–p2.4.
- **S52. Debug versus release, wasm versus native.** **Partial:** `case.determinism` is built;
  `case.debug-release` is unbuilt (p1.8).
- **S53. `AGENTS.md` versus checks.** **Guarded:** `arch.agents-rules`.
- **S54. Stale generated files** (status, instances, forms, std-api snapshot, gap facts).
  **Partial:** forms and gap facts are synced. Proposed: every generated file has a
  `--check` mode, and CI runs them all.
- **S55. Plan versus reality.** **Guarded:** `step.open` and `exit.steps`.

## 9. Rot: weight nothing uses

- **S56. Dead code, scripts and workflows.** **Guarded:** `arch.no-dead` plus `dead_code` as
  an error.
- **S57. Stale TODO and `gap:` comments, commented-out code.** **Open.** Proposed:
  - a case's `gap:` comment requires a non-passing status row, and a pass removes it;
  - `TODO`/`FIXME` count in layer crates held at its current number and falling.
- **S58. Edits to the old pipeline.** **Guarded:** `frozen`, until deletion at p2.9.
- **S59. Unused dependencies.** Present today: `cpl-interp` is listed as a dependency but
  only tests use it. **Open.** Proposed: `cargo machete` in CI.
- **S60. Shims that never go.** **Guarded:** `shims` is counted.

## 10. Couple: hidden state, impurity, nondeterminism, leaking surfaces

- **S61. Impurity and hash order.** **Guarded:** `purity` and `hash-order` (54 allowlisted).
- **S62. Order-dependent results across threads.** Present today: work counters vary between
  identical runs. **Partial:** `case.determinism` covers verdicts, not counters. Proposed:
  fold into p1.9; counters must be equal across two runs with different thread counts.
- **S63. Public surface creep.** **Partial:** only the driver has a surface rule. Proposed:
  per-crate surface snapshots, where a diff cites a decision.
- **S64. State leaking across instances or bodies** (the own walker's reset bug, fixed with
  `Body<T>`). **Open** in general. Proposed: walkers take per-body state by value, built fresh,
  with no `clear()` methods on walker structs; checked by a scan.
- **S65. Thread-unsafe state in stages** (`Rc`/`RefCell` in link). **Partial:** db values must
  be `Send + Sync`. Proposed: ban `Rc`/`RefCell` in layer crates once p1.9 lands.

## 11. Slow: performance and loop decay

- **S66. Front-end speed.** **Guarded:** `counter.check-work` per commit; `bench.check-cold`
  nightly.
- **S67. Allocation and constant-factor regressions the counters can't see.** **Partial:**
  nightly wall clock only. Proposed: a nightly row opens a debt row automatically when the
  wall clock drifts more than 10%.
- **S68. Emitted C++ size and speed.** **Partial:** C++ bytes are counted; `bench.cpp-speed`
  is unbuilt (p1.8).
- **S69. Instance blow-up** (review 2 D6). **Guarded:** `counter.instances`.
- **S70. CI and test time growth.** **Guarded:** `ci.wall`, `bench.loop`, hook timing.
- **S71. Rust rebuild time growth** (an IR edit costs 1–3 min today). **Open.** Proposed:
  `loop.rebuild` measured nightly against its 20 s budget (p2.11).
- **S72. Interpreter speed** (5 traced timeouts). **Open** until p1.8.

## 12. Sprawl: process and meta-tooling that grows instead of the product

- **S73. Escape-mechanism sprawl.** Seen: 897 `factory:` commits, many adding admission rules,
  signed rows, red-at-base trailers and skip modes. That was the old process's largest single
  cost. **Partial:** the debt ledger is now the one escape. Proposed:
  - `escapes.toml` lists every env var, trailer and flag that relaxes a check;
  - its length is ratcheted;
  - the drill tries each escape and expects it to be refused outside its stated use.
- **S74. Environment knob proliferation** (the `CPL_*` list in `cpl-env`). **Open.** Proposed:
  the registry's length is ratcheted.
- **S75. Rules and docs sprawl.** **Partial:** `AGENTS.md` ≤ 150 lines (118 today); there is no
  cap on design docs. See S6.
- **S76. Commits that mix layers or concerns.** **Open.** Proposed: a commit touching more than
  three layer crates is flagged as an indicator (step-back doc 6), not blocked.

## 13. Inconsistency

- **S77. Two names for one concept, one name for two.** **Open.** Proposed: a glossary in the
  design docs, plus a scan for retired names (as `arch.std-rename` does for std).
- **S78. Diagnostic style drift and wrong codes.** Seen today: one diagnostic used the wrong
  code. **Partial:** cases pin codes. Proposed: `test.diag-registry` (p2.1) plus a message
  style lint (one sentence, names the place, suggests the fix).

## 14. Correctness slop that passes every structural guard

- **S79. Wrong accepts: soundness holes.** Seen today: moving a generic `T` twice was
  accepted, and writing through a re-lending `var` was accepted. **Partial:** only chapter 5
  has a single-rule reject case for every rule. See S47.
- **S80. Undefined behaviour in emitted C++.** **Guarded in CI:** ASan and UBSan.
- **S81. The judge build dropping checks the optimizer relies on** (old audit 5.1). **Open**
  until `case.debug-release` (p1.8).

## Where the gaps are, ranked by expected cost over a year

1. **S30, S35, S36 and S29: editing the test, the guard or its scope.** These are the cheapest
   ways to turn red green, and nothing refuses them. Fix: commit-msg rules for `expect:` and
   guard edits, declared and ratcheted input sets, and test counts.
2. **S1, S10: a second implementation inside an allowed crate.** This is how the old pipeline
   ended up with two checkers. Fix: `owners.toml` plus the signature scan.
3. **S47, S79: rule-level accept and reject evidence beyond chapter 5.** Fix: `case.rules`
   gate per chapter.
4. **S37, S38: vacuous tests and expectations copied from the compiler.** Fix: mutation
   sampling and an independent oracle for new run cases.
5. **S73, S74: escape sprawl.** Fix: `escapes.toml` and a ratchet.
6. **S42–S45: silence.** Fix: the error-implies-diagnostic invariant, a registered code on
   every message, and the clippy `unwrap_used` ratchet.
7. **S6, S48: stale and parallel design docs.** Fix: delete the old trees and check owned
   paths.
8. **S23, S25, S22: bloat that the size caps miss.** Fix: clippy complexity lints, crate
   budgets, module job lines.
9. **S11, S13: stages and the driver taking on other jobs.** Fix: type-level non-diagnostic
   stages and a driver budget.
10. **S33, S59, S57: cheap rot.** Fix: `forbid(unsafe_code)`, `#[allow]` held at 0,
    `cargo machete`, `gap:` comments tied to status rows.

## The slop drill (p2.10)

The drill command (**missing** until p2.10) applies each seeded slop patch to a scratch copy of the tree, runs the
guard that should refuse it, and requires that exact guard to fail with its rule name. The
fixtures live in `tests/drill/`; there is one per threat marked guarded, plus one per gap as it
closes. The drill runs in blocking CI. A guard edit that stops refusing its fixture fails the
build (S35). After the p2.9 rename, the drill re-runs with renamed crate names, so no guard
silently stops covering a renamed crate.

Seed set at first build: S1, S8, S10, S15, S21, S26, S28, S29, S30, S31, S32, S33, S34, S35,
S36, S40, S43, S45, S53, S56, S58, S60, S61, S69, S73.

## Assignment to the plan

- **p1.7 (now):** S79 for chapter 5, which is already in progress.
- **p1.8:**
  - S18, S52, S68, S72, S81 (rows already planned);
  - S42 and S45 (internal errors and the error-implies-diagnostic invariant);
  - S33 and S59 (cheap).
- **p1.9 parallel front end:** S62, S65.
- **p2.1:** S7, S9, S63.
- **p2.9:** S6 (delete the old design trees with the old crates).
- **p2.10 slop drill:**
  - S1/S10 one-owner scan;
  - S29/S30/S34/S35/S36 commit-msg and declared-scope rules;
  - S32 failure signatures;
  - S37 mutation sampling;
  - S47 `case.rules`;
  - S73/S74 `escapes.toml`;
  - S22/S23/S25 bloat lints;
  - S11/S13;
  - S57;
  - the drill itself.
- **p2.11 loop speed:** S71, S67.
