# Migration plan, phases 1-2 (process stages 6-8)

Status: executing (Ryan, 2026-12-01: "just execute assuming i approve").
Derived from `gap.md`; every check named below is a row in `checks.toml`, whose `step` field
says which step builds it (`tools/design_grid.py` fails if a step there is missing here).
A step is done only when `cargo xtask exit <step>` passes. Sizes are Devin time:
S < 2 h, M about half a day, L a day or more.

## Strategy per component (stage 6)

| Component | Strategy | Why |
|---|---|---|
| cases (cpl-conform) | rewrite beside, swap | old harness is pipeline-bound; the new one must reproduce baseline verdicts before the old is deleted |
| guardrails (xtask, scripts, workflows) | change in place | xtask already has arch/req/exit; extend, delete cruft |
| base, ty, ops, db, lower | refactor in place | already match contracts |
| items, check | refactor in place | 38k lines that mostly survive; conformance verdicts are the gate |
| own | refactor in place | two one-commit branches plus a written fix; gate is `case.ownership-rules` |
| ir | refactor in place | add stage types and verifiers; verifier runs on every case |
| driver (cpl-driver) | refactor in place | remove upward edges and tool code |
| api (cpl-facade) | rewrite beside, swap per tool | old facade re-exports old internals; new one starts from cpl-driver/facade.rs |
| cli, lsp, contest, lint, stress, doc, wasm | re-plumb in place, one tool at a time | their tests are the gate; internals redesign is phase 4 |
| old pipeline | delete | after every tool's gate passes |

Global rules: build the gate before changing what it watches; guardrails land before or with
the code they guard; one component mid-swap at a time; do not port tests whose oracle dies.

## Steps (stage 7)

Folded in external review 3 (`validation/external-review-3.md`): gates before refactors,
product-progress steps, stronger exits, no double work on lint and judges, the backend session
before the api, renames only at deletion.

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
| p1.9 parallel front end | `cpl-db`: sharded memo locks, waiting on a key another thread computes, cycle settlement independent of thread order; link builds each instance as its own query (no `Rc`/`RefCell` in layer crates) | p1.7 | M | `case.parallel-agree`: verdicts and work counters equal at 1 and N threads |
| p2.1 api | api core + api-edit, api-run (on sessions), api-doc; one JSON schema; one edit engine; edit counter | p1.5, p1.7a | L | `test.json-schema`; `counter.edit-work`; tool-to-old-crate edge count printed, falling from here on |
| p2.2 editor gates | corpus completion replay, hover-types, broken files, cursor cases; bar measured on the old pipeline over files both pipelines accept, that subset ratcheted upward | p1.2 | M | the four checks built; bars recorded |
| p2.3 cli, contest | re-plumb onto api; `judges.toml` replaces hard-coded judges in the same change; drop `migrate`; absorb wait, env | p2.1 | L | `test.cli-commands`, `test.layout`, `case.no-cxx`, `case.multitest-interactive` |
| p2.4 lsp | re-plumb onto api | p2.1, p2.2 | L | p2.2 checks no worse on the shared subset; `case.cost-facts`; keystroke counter |
| p2.5 stress | re-plumb onto api `run_many` and `input_model` | p2.1 | M | stress tests at baseline, test and assertion counts not lower |
| p2.6 lint | rules with records move to api facts; the rest are deleted, each a debt row (format redesign stays phase 4) | p2.1 | L | lint cases with records at baseline; one debt row per dropped rule |
| p2.7 fmt, doc, wasm | re-plumb onto api; wasm last since it links cli, lint, lsp, stress | p2.3-p2.6 | M | their tests at baseline; wasm size ratchet; no old-crate edge |
| p2.8 acceptance | friend-run scripted acceptance on the new binary | p2.7 | M | `accept.friend-run` passes at least as far as on the old binary |
| p2.9 delete, rename | delete cpl-syntax, cpl-check, cpl-ir, cpl-interp, cpl-codegen, cpl-prover, cpl-facade, cpl-contract, cpl-conform; rename `cpl-next-*` to contract names in the same commit; arch bans the old names | p2.8 | S | crates gone; every gate above passes |
| p2.10 slop drill | `xtask drill`: one seeded slop patch per guarded threat in `validation/slop-threats.md`, each refused by exactly its guard; the open gaps ranked there get guards (one-owner scan, `expect:`/guard-edit commit rules, declared check scopes, failure signatures on grouped debt, mutation sampling, `case.rules` per chapter, `escapes.toml`) | p2.9 | L | `drill.slop` |
| p2.11 loop speed | full front-end-only corpus run < 3 min local; one changed case < 10 s; one-line compiler edit rebuild < 20 s | p2.9 | M | `bench.loop-full` |

For every port step (p2.3-p2.7): per-suite test count and assertion count may not fall.
p1.8 runs in gaps when a step is blocked. p2.2 can start as soon as p1.2 lands.
Phase 3 (not here): C++ size (`print(1)` 39.7 KB vs 32 KB), cold start, std artifact.

## State after each step

| After | Works | Red, and does it block the next step? |
|---|---|---|
| p1.1 | everything as today | nothing new |
| p1.2 | new status file and runner; old lists deleted | nothing new |
| p1.3-p1.3b | guardrails and benches on every commit; one blocking CI, one nightly | existing debt becomes debt rows (no) |
| p1.4-p1.8 | new pipeline gets cleaner and accepts more; tools untouched on old pipeline | a verdict loss is a debt row tied to its step (no, but must clear at the step's exit) |
| p2.1-p2.7 | each tool moves alone; others stay on the old facade | the moving tool's tests until its gate passes (blocks only that tool) |
| p2.8-p2.9 | one pipeline | nothing allowed red: deletion waits for every gate |

## Attack (stage 8)

Pre-mortem: six weeks on, the migration failed or made a mess. Causes and guards:

| # | Cause | Guard |
|---|---|---|
| 1 | api turns into the old facade (re-exported internals, god crate) | split api crates; `arch.tools-api-only`; module edges in arch.toml from p2.1 |
| 2 | lint's re-plumb stalls deletion | only rules with records move; each dropped rule is a debt row |
| 3 | baseline is wrong (stale lists) | p1.1 records actual runs, never the lists |
| 4 | test time creeps past 5 min/hour | `--changed` runner; `ci.wall`; `bench.loop`; nightly for slow suites |
| 5 | agents re-add shims or duplicate facts | p1.3 guardrails land before any compiler refactor |
| 6 | ratchets leak inside batches | per-commit comparison (D2) |
| 7 | a refactor in p1.5-p1.7 silently loses verdicts | status per (case, stage, config) compared per commit |
| 8 | ownership work balloons | p1.7 is gated on rule cases, not on full corpus; > 2x size triggers re-plan |
| 9 | editor quality drops on the new pipeline unnoticed, or the old bar is unreachable | p2.2 sets the bar over files both pipelines accept; p1.5a raises acceptance |
| 11 | phase 1-2 finishes with structure but no product progress | p1.5a and p1.7 exits require named rows to pass; p2.8 acceptance gates deletion |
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
