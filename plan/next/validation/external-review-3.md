# Plan review: `plan/next` phases 1–2 (migration.md, gap.md, checks)

Repo `ryanbai1412/cp-lang` @ `2e9bca443` (origin/main, pulled). Scope: components with `phase = 1|2` in `design/components.toml`. I attacked `migration.md` (88 lines), `gap.md` (105 lines), the requirement→check→step mapping, and the §10 "durability decisions" that fold in reviews 1 and 2 (`validation/external-review-2.md` is my second report, copied verbatim; it contains no mapping of its own). Nothing in the repo was edited.

**Labels.** *Verified* = I checked it in the tree or measured it. *Inferred* = my reasoning.

---

## Part A: How my earlier findings were folded in

| Finding | Status @ `2e9bca443` | Evidence |
|---|---|---|
| C1 stage order | **Closed** | `architecture.md:18` `lower -> own.check -> link -> own.lower -> interp`; `backends.md:13,51` interpreter reads `Owned`. |
| C2 return-type inference | **Planned** | `result_type(scc)` in step p1.5. |
| C3 delete first, main red | **Closed** | p2.8 deletion waits on every tool gate, and "nothing allowed red". |
| C4 unchecked requirements | **Not closed** | Requirements cite check names (e.g. `front.check-latency` → `bench.check-cold, counter.check-work`), but **`plan/next/checks.toml` does not exist** (P1) and 0 checks are built (gap.md says so). `cpp.size`, `engine.local-speed`, `site.wasm-size` still have `check = ""`. |
| C5 `cpp.size` | **Open, no step** | No phase 1–2 step mentions emitted size or prelude trimming. |
| H1 trace overhead | Sketch (phase 3+) | Out of scope. |
| H2 release keeps checks | **Open** | `backends.md:153` still says "release keeps checks … adopt prior", while `build.debug-release-agree` says "release does not trap by default" and gets `case.debug-release` in p1.8. That check will test a requirement the design contradicts. |
| H3 wasm vs stress/trace | **Closed in design** | `architecture.md` api row: "run-many/compare and recording (in-process, shared by CLI, LSP, wasm)". |
| H4 std artifact in the loop | **Open** | `db.md` §10 marks it "open, spike S-std-artifact". No step resolves it, yet p1.3 imposes `loop.rebuild`/hook budgets. |
| H5 link rejects | **Closed** | `db.md` §10: "except the closed instance-level list in ir.md 5a". |
| H6/D2 ratchet escapes | **Closed in design, planned in p1.3** | `guardrails.md` §10: per-commit comparison, one ledger, expiry. See P9 for the new escape this creates. |
| H7 grep guards | Partly | p1.3 lists "purity lints, std-name ban". There is still no behavioural test (rename a std module) and no determinism double-run. |
| H8 db in layer crates | **Planned** | p1.5 adds `items::Cx`, `check::Cx`, `own::Cx`. |
| D1 forms + wildcards | Planned | p1.3 counted allowlist; p1.6 `forms.toml`. |
| D3 Backend session | Design (`backends.md` §10) | **No phase 1–2 step builds it**, yet p2.6 (stress on `run_many`) and the api run domain need it (P5). |
| D4 long status | Planned | p1.2. |
| D5 lint format | **Deferred to phase 4** | gap.md: "rule format redesign is phase 4", while p2.7 re-plumbs all 23k lines first (P4). |
| D6 instances by mode | Design | No counter step. |
| D7 api split | Planned | p2.1 core plus api-edit/run/doc. |
| D8 derived artifact version | Design | No step. |
| D9 input-model grammar | Planned | `1ee9224cb`; part of check p1.5. |
| D10 judges.toml | **Deferred to phase 4** | gap.md "keep; judges.toml is phase 4". Meanwhile p2.4/p2.6 re-plumb the 5 crates that hard-code judges (P4). |
| D11–D13 | Planned | p1.3 (`nightly.yml` opens ledger rows; one architecture tree). |
| D14 StmtId | Out of scope | Phase 3. |

---

## Part B: Findings ranked by expected cost

### P1. The plan's machine-checked spine does not exist: there is no `checks.toml`. *Verified*
**Where:** `migration.md` header ("every check named below is a row in `checks.toml` … `tools/design_grid.py` fails if a step there is missing here"); §Audits ("machine-checked by `design_grid.py`"); `gap.md` §Facts ("45 of 68 cite checks (`checks.toml`)").
**Problem:** `git ls-files | grep checks.toml` returns nothing, and `find` finds no file. `tools/design_grid.py:41` does `tomllib.load(open(ROOT / "checks.toml"))`, so it would crash, not validate. Every "each check names a step" claim, every exit "check X built", and the audit line all rest on a file that was never committed. Requirements cite check names that resolve to nothing.
**Cost:** Highest. Without it, no exit is mechanical, and "done" becomes a matter of reading prose.
**Fix:** Commit `checks.toml` (id, step, kind, command, requirement ids, built?). Make `design_grid.py` part of the hook or CI now. `xtask exit` must fail when the file or any row is missing.

### P2. The phase 1–2 exits only say "no worse", so ~6 weeks of work can finish with zero product progress. *Verified (exits); inferred (cost)*
**Where:** `migration.md` §Steps exits for p1.2 ("equals baseline"), p1.5/p1.7 ("status no worse"), p2.3–p2.7 ("at baseline"); §State ("new pipeline only gets cleaner").
**Problem:** The baseline contains the known product gaps: 570 rows rejected in `check`, 98 in `own`, 34 in `link` (research summary), 190 std diagnostics, `cpp.size` failing on `print(1)` (39.7 KB, measured in pass 1), and a 0.70 s cold check against a 150 ms budget. No step must improve any of them. The checker view coercion that `ownership.md` §3c names as the cause of 20 ownership failures has no step. Milestone 1 acceptance (p2.9) comes after deletion and its exit is "`accept.friend-run` **built** (nightly)". Built is not the same as passing.
**Cost:** Very high. The plan optimizes structure while every product requirement stays red, and the user-facing milestone is not a gate for anything.
**Fix:** Add product steps with exits that require improvement:
- **p1.5a:** the checker view coercion (`Coercion::View`) and std zero-diagnostic. Exit: ≥ N named rows pass, std check clean.
- **p1.9:** C++ prelude-on-demand. Exit: `print(1)` ≤ 32 KB, corpus max ratcheted.

Make `accept.friend-run` **passing** a precondition of p2.8, not a nightly artifact after it.

### P3. The LSP gate compares against the old pipeline's bar, but the new checker rejects programs the old one accepts, so p2.5, and with it deletion, stalls. *Inferred (strong)*
**Where:** p2.2 ("run first against the old pipeline to set the bar"); p2.5 exit ("p2.2 checks no worse than the old bar"); p2.8 depends on p2.5.
**Problem:** Corpus hover-types, completion replay and broken-file checks measure over the accepted corpus. Wherever the new checker returns `Error` (570 conformance rows today, and std itself has diagnostics), hover and completion get worse than on the old pipeline. The bar is unreachable until checker parity exists, and no step delivers it (P2). The result is an open-ended period running two pipelines, which is the most expensive state the plan can be in.
**Fix:** Add a gate before p2.2/p2.5: the new pipeline accepts every program in the editor corpus (I2), with zero diagnostics. Or measure the bar only over programs both pipelines accept, and ratchet that subset upward.

### P4. Wasted work: phase 2 re-plumbs code that phase 4 redesigns. *Verified (deferrals); inferred (size)*
**Where:** `gap.md` phase-2 table (cpl-lint "re-plumb only … rule format redesign is phase 4"; cpl-judge "keep; `judges.toml` is phase 4"); `lint.md` §10 and `distribution.md` §10 (the D5 and D10 decisions).
**Problem:**
- **p2.7 (L) lint:** moves 183 `cpl_syntax::` and 30 `today::` uses (both verified) in a 23.5k-line crate onto api facts. Phase 4 then rewrites the rules into the `@lint`-block format, which §10 says built-ins should use "where they fit".
- **Judges:** p2.4 and p2.6 re-plumb the cli, contest, stress and lsp code that hard-codes judges (5 crates mention `codeforces`). Phase 4 then moves that code to `judges.toml`.
- **Wasm:** `cpl-wasm` depends on `cpl-cli`, `cpl-lint`, `cpl-lsp` and `cpl-stress` (verified in its `Cargo.toml`). Its p2.3 "re-plumb onto api" can't happen before p2.4–p2.7, yet p2.3 depends only on p2.1.

**Fix:**
- **Lint:** port only the rules that have records, rewritten straight into the new format, and delete the rest as ledger rows. Or move the format decision into phase 2.
- **Judges:** do `judges.toml` inside p2.4. It is small (1,381-line crate), and it saves editing those call sites twice.
- **Wasm:** move p2.3 after p2.5–p2.7, or split wasm's own re-plumb from fmt/doc.

### P5. Order gap: the run interface the api needs is not built in any phase 1–2 step. *Verified (no step)*
**Where:** `backends.md` §10 (`trait Backend { caps, start -> Session }`); p2.1 (api-run); p2.6 (stress "re-plumb onto api `run_many`"); gap.md spike (23 missing facade names, including `Job`, `Limits`, `Stop`, `TraceConfig`, `Recording`, `Checkpoint`).
**Problem:** api-run and stress need run control, and the trace/replay names the CLI already uses need sessions. Without a step, p2.1 will expose today's one-shot run, and the session trait becomes a breaking change in phase 3. That is the exact D3 failure the fold was meant to prevent.
**Fix:** Add p1.7a: backend session API over interp and engine (`run`, `step`, `snapshot`/`restore`, `cancel`), with a differential exit (session `run()` equals the old one-shot on every case). p2.1 depends on it.

### P6. The measuring sticks arrive after the refactors they should watch. *Verified*
**Where:** p1.8 ("depends p1.3 … runs in gaps between p1.4–p1.7"); §Global rules ("build the gate before changing what it watches").
**Problem:** The cold-check bench, edit-work counters, diagnostic metrics, debug/release and C++ speed benches are all in p1.8. p1.4–p1.7 (crate reshaping, `Cx` traits, IR stage types, ownership split) change exactly what those checks measure, but the checks may not exist until after. A 2× regression in check latency or emitted size from `Func<S>` or `Cx` indirection would land unmeasured. This breaks the plan's own global rule.
**Fix:** Split p1.8. The counters and benches that cover p1.4–p1.7 (`counter.check-work`, `bench.check-cold`, emitted bytes, engine ops) become p1.3b, before p1.4. Only checks for unrelated requirements stay "in gaps".

### P7. Exit checks that don't prove what their step claims. *Verified (text); inferred (gaming)*

| Step | Exit | Why it doesn't prove it | Stronger exit |
|---|---|---|---|
| p1.1 | baseline "regenerates byte-identically" | Proves determinism, not completeness. Tool tests with timeouts or wall clocks can't be byte-identical, so they'll get excluded. | Case-key set equals the discovered set; flaky tests listed explicitly as ledger rows |
| p1.2 | `case.conformance` "equals baseline" | Equal verdicts on a smaller case set also "equal" if dropped cases aren't keys | Key-set equality plus case count printed and ratcheted |
| p1.6 | "verifier passes on every case" | The verifier is written in the same step; a weak verifier passes trivially | Seeded-invalid IR fixtures, each rejected by exactly one verifier rule |
| p1.7 | `case.ownership-rules`; "status no worse" | Attack #8 admits it is gated on rule cases, not the corpus | Plus corpus `own` rows no worse per (case, stage, config) |
| p2.1 | `arch.tools-api-only` "for api crates" | True by construction for brand-new crates | Count of tool→old-crate edges, falling per step |
| p2.3–p2.7 | "their tests at baseline" | Porting tests lets the porter delete hard ones | Per-suite test count and assertion count non-decreasing; mutation sample on the moved code |
| p2.7 | lint "listed losses" allowed | The list is written by the porter | Each loss a ledger row with expiry, reviewed in the erosion report |
| p2.9 | "`accept.friend-run` built" | Built ≠ passes | Passes, and gates p2.8 (P2) |

### P8. gap.md has factual errors. *Verified*

| Claim | Actual (@ `2e9bca443`) |
|---|---|
| `guard.py` is "referenced by nothing", so delete it in phase 1 | **Referenced by `.githooks/pre-commit`.** Deleting it breaks the commit hook. (`ci_unstick.py` is genuinely unreferenced; `retry.py` is referenced by `handbook/guidelines/ci-checklist.md`.) |
| "Scripts (69 files) and workflows (12)" | `scripts/` has **72** entries. `.github/workflows` has **13**: `verdicts.yml` appears in neither the fold list nor the keep list, so it has no disposition. |
| `cpl-dev` has "the one inverted edge" (facade, conform, judge) | `cpl-dev` also depends on `cpl-env`, `cpl-wait` and `cpl-contract`. `cpl-contract` is scheduled for deletion in p2.8. p1.4's exit (`arch.contracts`) can't pass while these remain, and the step doesn't mention them. |
| cpl-wasm: "re-plumb only, api only", size M | It depends on `cpl-cli`, `cpl-lint`, `cpl-lsp`, `cpl-stress`. It is the last tool that can move, not an early M. |
| cpl-cli "depends on no `cpl-next-*` crate except the new syntax" | True, but it also depends on `cpl-conform`, which p1.2 rewrites. The cli→cases edge isn't in the plan. |
| Line counts (cpl-lsp 9,952 / 10,201; cpl-stress 16,247 / 4,056; cpl-lint 23,825 / 6,492; cpl-driver 8,849 / 7,802; old pipeline 211,762) | `src/**.rs` / `tests/**.rs` give lsp 13,418 / 4,810; stress 17,940 / 499; lint 23,467 / 0; cpl-driver 10,492 / 3,650; old pipeline 224,860. The method isn't stated (probably `#[cfg(test)]` moved), so the numbers can't be regenerated or checked. |
| Lint: 183 old-AST and 30 old-checker uses; tools: 321 `cpl_syntax::`, 103 `today::` | Confirmed (183 / 30 / 321 / 103). |

**Fix:** Generate gap.md's facts with a script (`xtask gap`: line counts with a stated method, dependency edges, reference counts) and diff them in CI, so the table can't rot. Fix `guard.py` and `verdicts.yml` before p1.3 deletes anything.

### P9. The debt ledger's 7-day expiry clashes with multi-day steps, and renewal is a new free escape. *Inferred*
**Where:** `migration.md` §State ("a verdict loss is a ledger row with expiry"); `guardrails.md` §10 (7-day expiry, rows past expiry fail CI).
**Problem:** Steps p1.5, p1.7 and p2.4–p2.7 are L, and P3's stall can last weeks. Rows will expire mid-step and block everything, or be renewed by editing the date. Nothing counts renewals, so renewal replaces `regress:` as the free escape.
**Fix:** Ledger rows carry `opened`, `renewals` and `step`. Renewals are capped (e.g. 2) and shown in the erosion report. A row tied to an active step expires when the step's exit runs, not on a calendar date.

### P10. The rename in p1.5 collides with the old crates and adds churn. *Verified (collision); inferred (churn)*
**Where:** p1.5 "rename to contract names"; `architecture.md` ("two crates called `check` is a standing trap"); the old `cpl-check` and `cpl-syntax` live until p2.8.
**Problem:** The contract names (`check`, `syntax`, `ir`, `interp`) collide with old crates that exist until p2.8. Either p1.5 picks temporary names (two renames) or creates the trap the architecture warns about. At 500–900 commits a day (measured in pass 2), a workspace-wide rename mid-plan conflicts with every open branch.
**Fix:** Rename in p2.8, in the same commit that deletes the old crates. p1.5 keeps `cpl-next-*` names and does only the structural work (`Cx`, merges, `result_type`).

### P11. Plan rot: the re-plan triggers and the "one mid-swap" rule are unmeasurable. *Inferred*
**Where:** §Re-plan triggers ("a step over 2× its size"); §Global rules ("one component mid-swap at a time"); `process.md` ("one person and one agent").
**Problem:** Nothing records when a step starts, so "over 2×" can never fire. "One component mid-swap" has no check, and the commit rate (pass 2: 484–922 a day) suggests more than one agent is working. `gap.md` is "as of 28ce92a39" and is already off (P8).
**Fix:** `xtask step start|exit <id>` writes `plan/next/steps.tsv` (start, exit, commit). CI fails when two steps are open, and the erosion report flags any step over 2× its size. Regenerate gap facts per step (P8).

### P12. Missing steps for already-decided items. *Verified (absent)*
- D8 derived artifact version and S-std-artifact (H4): no step, yet `db` is phase 1 and p1.3 sets loop budgets.
- D6 instance counters: no step.
- H7 behavioural "rename std" test and determinism double-run: not in p1.3.
- H2: no step resolves the release-checks contradiction before `case.debug-release` is built.

**Fix:** Add them to p1.3/p1.6 or to the new p1.3b, each with a `checks.toml` row.

---

## The 5 plan changes I'd make first

1. **Make the spine real.** Commit `checks.toml`, run `design_grid.py` and `xtask exit` in CI, generate gap.md's facts by script, and fix the `guard.py`/`verdicts.yml` errors before p1.3 deletes anything (P1, P8).
2. **Gate before refactor.** Move the latency, size and work counters out of p1.8 into a p1.3b ahead of p1.4. Replace the weak exits with key-set equality, seeded-invalid IR, non-decreasing test and assertion counts, and "passes" instead of "built" (P6, P7).
3. **Add product-progress steps with exits that require improvement.** Checker view coercion plus clean std (p1.5a), C++ prelude-on-demand to 32 KB (p1.9), and "new pipeline accepts the editor corpus" before p2.2/p2.5. Make a passing `accept.friend-run` a precondition of p2.8 (P2, P3).
4. **Cut the wasted work.** Rebuild lint rules straight into the new format (port only rules with records), do `judges.toml` inside p2.4, move wasm after lsp/stress/lint, and build the backend session API (p1.7a) before api-run and stress (P4, P5).
5. **Make the plan self-policing.** Record step start/exit, enforce one open step, cap ledger renewals and tie expiry to step exits, and rename crates only in the p2.8 deletion commit (P9, P10, P11).
