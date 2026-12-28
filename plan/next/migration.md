# Migration plan, phases 1-2 (process stages 6-8)

Status: executing (Ryan, 2026-12-01: "just execute assuming i approve").
Derived from `gap.md`; every check named below is a row in `checks.toml`, whose `step` field
says which step builds it (`tools/design_grid.py` fails if a step there is missing here).
A step is done only when `cargo xtask exit <step>` passes. Sizes are Devin time:
S < 2 h, M about half a day, L a day or more.

## Strategy per component (stage 6)

Ryan, 2026-12-02: no one uses the tools, so main may break and regress while the migration
heads for the end state. Nothing is ported to keep it working in between.

| Component | Strategy | Why |
|---|---|---|
| cases | done (p1.2) | the one runner through the driver |
| guardrails (xtask, scripts, workflows) | change in place | xtask has arch/req/exit; delete cruft as it dies |
| base, ty, ops, db, syntax, items, check, own, ir, lower, link, opt, interp, engine, cpp | refactor in place | the one pipeline; conformance status is the gate |
| driver (cpl-driver) | refactor in place | remove tool code; the api grows beside it |
| api | build new on cpl-driver/facade.rs | the old facade re-exported old internals |
| cli, contest, lsp, lint, stress, doc, wasm | rebuild on api | deleted with the old pipeline (p2.9, done); porting would keep designs we redo |
| fmt | keep | already on the new syntax |
| old pipeline | deleted (p2.9, 2026-12-02) | git keeps it |

Global rules: build the gate before changing what it watches; guardrails land with the code they
guard; do not port tests whose oracle died.

## Steps (stage 7)

Order (2026-12-02): p1.1-p1.6 done; p2.9 done out of order (old pipeline and old tools deleted,
crates renamed); then p1.7, p1.7a, p1.9, p1.10, p1.8, p2.1, p2.3, p2.4 with p2.2's gates, p2.6, p2.5,
p2.7, p2.8, p2.10, p2.11. Tool steps rebuild on the api; there is no old binary to compare with.

| Step | Change | Depends | Size | Exit (`xtask exit <step>`) |
|---|---|---|---|---|
| p1.1 baseline | one background run records actual verdicts (never the old lists): every conformance case on the new pipeline into `tests/status.tsv`, every tool test on the old into `plan/next/baseline/` | - | S | case-key set equals the discovered set; flaky tool tests listed as debt rows |
| p1.2 cases | `cases` crate: one case format, one runner through the driver, long-format status, `xtask cases --changed`; interp vs engine agreement on every case; cli's `cpl-conform` edge moves to cases | p1.1 | L | `case.conformance`: same key set and count, no verdict worse; `case.agree`; one-prefix loop < 30 s |
| p1.3 guardrails | per-commit ratchets; `tests/debt.toml` (rows carry `opened`, `step`, `renewals` <= 2; a row tied to a step expires at that step's exit); `xtask step start/exit` writing `steps.tsv`; `xtask gap`; arch contracts, purity, std-name ban, wildcard allowlist, suite/req/exit links; AGENTS.md rules cite checks; new hook replaces `guard.py`; delete `ci_unstick.py`, `retry.*`; `ci.yml` < 10 min, one `nightly.yml` that opens debt rows | p1.2 | L | every p1.3 row in checks.toml built; hook < 10 s |
| p1.3b measuring sticks | cold-check bench, check work counter, corpus front-end bench, emitted-bytes and engine-op counters: before any refactor they watch | p1.3 | M | `bench.check-cold`, `counter.check-work`, `bench.corpus-front` built and recorded |
| p1.4 driver | cpl-driver drops facade, conform, judge, contract, env, wait edges; its CLI, oracle bin and lists move to cases or go | p1.3b | M | `arch.contracts` |
| p1.5 crate shape | merge ops/prim/rt; `items::Cx`, `check::Cx`, `own::Cx`; unify/solve move to items; `result_type(scc)`. Names stay `cpl-next-*` (renamed at p2.9) | p1.4 | L | `arch.contracts`; status and counters no worse |
| p1.5a checker progress | view coercion (`Coercion::View`, ownership.md 3c) and the remaining std diagnostics | p1.5 | M | `std.clean`; the named view-coercion rows pass |
| p1.6 IR stages | `Func<S>` stage types, verifier after every pass, `forms.toml` with sync check, instance counters | p1.5 | M | `ir.seeded-invalid`; verifier passes on every case; `counter.instances`; forms sync |
| p1.7 ownership | ownership v2 (decision 763) in six steps, `plan/next/research/ownership-v2/p17-plan.md`: signatures, lent type-argument marks, body rules, std, lower, gate; `own::check` the only error path | p1.6 | L | `case.ownership-rules`; generated rule x kind x context grid; callee-edit test; corpus `own` rows no worse per (case, stage, config) |
| p1.7a backend session | `Backend::start -> Session` (run, step, snapshot/restore, cancel, call) over interp and engine | p1.6 | M | `case.session-agree` |
| p1.8 other phase-1 checks | diag metrics, debug/release, input model, user impls, library parity, C++ speed bench | p1.3 | L | every remaining phase-1 row built |
| p1.9 parallel front end | `cpl-db`: sharded memo locks, waiting on a key another thread computes, cycle settlement independent of thread order; link builds each instance as its own query (no `Rc`/`RefCell` in layer crates; cpl-check excepted, p1.10 K5 closes it) | p1.7 | M | `case.parallel-agree`: verdicts and work counters equal at 1 and N threads |
| p1.10 checker and items | the checker migration (`design/check.md` 8) and `Decls` replaced by queries (`design/items.md` 7a), one interleaved list: K0, K0.5, I0, I1, K1, K2, I2, I2b, K3a-c, I3, K4, K4b, K5, I4, K6a, K6b, K6c, I5, K7, I6, K8, I7, K9; closes once, at K9. Done: K0 (2026-12-04, d608eac17..786297639; the nightly ratchet baselines come from the first scheduled nightly), K0.5 (2026-12-04, ef36ac2f8), I0 (2026-12-04, the five `incr.*` baselines in check.md 9), I1 (2026-12-04, the `Decls` field table in items.md 2a; a comment reruns no `lends`), K1 (2026-12-04, 4dc62eee7; facts keyed by `NodeRef`, `spans(item)`, top-level markers; `Domains`' sentinel left for after the lower split), K2 (2026-12-04; origin-bearing variables, remembered failures, `close`; `check.no-open-after-close` built), K3a (2026-12-28; `Ty::Error(Cause)` with `Cause::Pending` in every crate; `check.error-pending` built at 133) | p1.7 | L | `recover.far` falls with no stability row falling; `recover.no-internal`, `recover.no-internal.hidden` 0 from K3b, `check.one-fact`, `check.no-open-after-close`; `check.error-pending` 0; every `incr.*` at target; `arch.no-decls-reach` 0 |
| p1.11 library artifact base | `design/std-artifact.md` A0-A2: identity rules, per-library inputs, `cpl-build-id`; `Db::export`/`preload`; `cpl-persist` codec | p1.7 | M | `libart.codec-roundtrip`, `libart.corrupt`, `libart.deterministic`, cpl-db preload tests |
| p1.12 library artifacts | `design/std-artifact.md` A3-A6: export and load per library, test harness preloads, wasm asset, CLI and LSP cache, library bodies | p1.10 (I6), p1.11 | L | every p1.12 `libart.*` row, `syntax.item-parse-equal`; `editor.cold-start` green |
| p2.1 api | api core + api-edit, api-run (on sessions), api-doc; one JSON schema; one edit engine; edit counter | p1.5, p1.7a | L | `test.json-schema`; `counter.edit-work`; tool-to-old-crate edge count printed, falling from here on |
| p2.2 editor gates | corpus completion replay, hover-types, broken files, cursor cases: built with the lsp, bars set on the new lsp and ratcheted upward | p2.1 | M | the four checks built; bars recorded |
| p2.2a editor release | api thin slice, lsp, wasm and the site deploy on it (`design/editor/`), then the first-release features widened | p2.1 core, W1 | L | `smoke.playground`, `lsp.wasm-agree`, `wasm.size` |
| p2.3 cli, contest | rebuild on api; `judges.toml` replaces hard-coded judges in the same change; drop `migrate`; absorb wait, env | p2.1 | L | `test.cli-commands`, `test.layout`, `case.no-cxx`, `case.multitest-interactive` |
| p2.4 lsp | rebuild on api | p2.1 | L | p2.2 checks at their bars; `case.cost-facts`; keystroke counter |
| p2.5 stress | rebuild on api `run_many` and `input_model` | p2.1 | M | `stress.planted`, `test.wa-loop` |
| p2.6 lint | rebuild on api facts; rules return one at a time, each with its records | p2.1 | L | `lint.records`, `lint.planted`, `lint.noise` |
| p2.7 fmt, doc, wasm | doc and wasm rebuilt on api, fmt kept; site and release workflows return; wasm last | p2.3-p2.6 | M | `case.doc-examples`, `docs.fresh`, `wasm.size`, `fmt.pure` |
| p2.8 acceptance | friend-run scripted acceptance on the rebuilt `cpl` | p2.7 | M | `accept.friend-run` passes |
| p2.9 delete, rename | done 2026-12-02 (e0ff40be7, 62db08504): old pipeline, cpl-facade, cpl-conform and the tools on them deleted; `cpl-next-*` renamed to contract names | p1.6 | S | crates gone |
| p2.10 slop drill | a `drill` xtask command (**missing** until this step): one seeded slop patch per guarded threat in `validation/slop-threats.md`, each refused by exactly its guard; the open gaps ranked there get guards (one-owner scan, `expect:`/guard-edit commit rules, declared check scopes, failure signatures on grouped debt, mutation sampling, `case.rules` per chapter, `escapes.toml`) | p2.8 | L | `drill.slop` |
| p2.11 loop speed | full front-end-only corpus run < 3 min local; one changed case < 10 s; one-line compiler edit rebuild < 20 s | p1.7 | M | `bench.loop-full` |

p1.8 runs in gaps when a step is blocked. p2.11 runs whenever the loop costs more than 5 min/hour.
Phase 3 (not here): C++ size (`print(1)` 39.7 KB vs 32 KB). The std artifact moved to p1.11 and p1.12.

## State after each step

| After | Works | Red, and does it block the next step? |
|---|---|---|
| p1.1-p1.6 | new pipeline, cases runner, guardrails | debt rows (no) |
| p2.9 (done) | the compiler through `cpl-dev` and the case runner | no `cpl` binary, editors, site or release until p2.3-p2.7 (no) |
| p1.7-p1.9 | the compiler accepts more, ownership v2 complete | a verdict loss is a debt row tied to its step |
| p2.1-p2.7 | each tool returns on the api | the tool being built (blocks only that tool) |
| p2.8 | one pipeline, every tool | nothing |

## Attack (stage 8)

Pre-mortem: six weeks on, the migration failed or made a mess. Causes and guards:

| # | Cause | Guard |
|---|---|---|
| 1 | api turns into the old facade (re-exported internals, god crate) | split api crates; `arch.tools-api-only`; module edges in arch.toml from p2.1 |
| 2 | the lint rebuild balloons | rules return one at a time, each with its records |
| 3 | a rebuilt tool regresses what the old one did unnoticed | each tool step's checks are written from its spec, not from the old tool |
| 4 | test time creeps past 5 min/hour | `--changed` runner; `ci.wall`; `bench.loop`; nightly for slow suites |
| 5 | agents re-add shims or duplicate facts | p1.3 guardrails land before any compiler refactor |
| 6 | ratchets leak inside batches | per-commit comparison (D2) |
| 7 | a refactor in p1.5-p1.7 silently loses verdicts | status per (case, stage, config) compared per commit |
| 8 | ownership work balloons | p1.7 is gated on rule cases, not on full corpus; > 2x size triggers re-plan |
| 9 | editor quality is never measured | p2.2's gates are built with the lsp, their bars ratchet upward |
| 11 | phase 1-2 finishes with structure but no product progress | p1.5a and p1.7 exits require named rows to pass; p2.8 acceptance closes phase 2 |
| 12 | debt rows expire mid-step or get renewed forever | rows tied to steps; renewals capped at 2 and reported |
| 10 | plan rots | re-plan triggers below; `log.md` entry for each |

Audits:

- Requirements: every phase 1-2 requirement cites checks; every check names a step here
  (machine-checked by `design_grid.py`).
- Artifacts: every crate, test group, script and workflow has a verdict in `gap.md`.
- Loop: no step needs a full suite in the foreground; focused loop < 60 s throughout.

Re-plan triggers: a step over 2x its size (from `steps.tsv`); a measurement contradicting an assumption; a new
requirement; an interface change; a guardrail that must loosen. On a trigger, update this file
and `log.md` before continuing.
