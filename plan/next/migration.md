# Migration plan, phases 1-2 (process stages 6-8)

Status: draft for Ryan's checkpoint. Nothing here executes before he approves it.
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
| driver (cpl-next) | refactor in place | remove upward edges and tool code |
| api (cpl-facade) | rewrite beside, swap per tool | old facade re-exports old internals; new one starts from cpl-next/facade.rs |
| cli, lsp, contest, lint, stress, doc, wasm | re-plumb in place, one tool at a time | their tests are the gate; internals redesign is phase 4 |
| old pipeline | delete | after every tool's gate passes |

Global rules: build the gate before changing what it watches; guardrails land before or with
the code they guard; one component mid-swap at a time; do not port tests whose oracle dies.

## Steps (stage 7)

| Step | Change | Depends | Size | Exit (`xtask exit <step>`) |
|---|---|---|---|---|
| p1.1 baseline | one background run records today's verdicts: every conformance case on the new pipeline, every tool test on the old, into `plan/next/baseline/` (generated) | - | S | baseline files exist and regenerate byte-identically |
| p1.2 cases | `cases` crate: one case format, one runner through the driver, long-format `tests/status.tsv`, `xtask cases --changed`; interp vs engine agreement on every case | p1.1 | L | `case.conformance` equals baseline; `case.agree` built; one-prefix hot loop < 30 s |
| p1.3 guardrails | per-commit ratchets, `tests/debt.toml`, `arch.contracts` from the contracts table, purity lints, std-name ban, counted wildcard-arm allowlist, `suite.declared`, `req.linked`, `exit.steps`; AGENTS.md rules each cite a check; delete unreferenced scripts; `ci.yml` blocking < 10 min, one `nightly.yml` that opens ledger rows | p1.2 | L | every p1.3 check in checks.toml built; hook < 10 s |
| p1.4 driver | cpl-next loses edges to cpl-facade and cpl-conform; its CLI, oracle bin and lists move to cases or go | p1.3 | M | `arch.contracts` |
| p1.5 crate shape | rename to contract names; merge ops/prim/rt; `items::Cx`, `check::Cx`, `own::Cx`; unify/solve move to items; `result_type(scc)` | p1.4 | L | `arch.contracts`; status no worse |
| p1.6 IR stages | `Func<S>` stage types, verifier after every pass, `forms.toml` with sync check | p1.5 | M | verifier passes on every case; forms sync |
| p1.7 ownership | split `own::check` / `own::lower`; fold own-keeps-plain, copy-std-wip; decisions 757-761; interp reads `Owned` | p1.6 | L | `case.ownership-rules`; status no worse |
| p1.8 phase-1 checks | build remaining phase-1 checks (diag metrics, counters, cold-check bench, debug/release, input model, user impls, library parity, C++ speed bench) | p1.3 | L | every phase-1 requirement's checks built |
| p2.1 api | api core + api-edit, api-run, api-doc on the driver; one JSON schema; one edit engine; incremental counter | p1.5 | L | `arch.tools-api-only` for api crates; `test.json-schema`; `counter.edit-work` |
| p2.2 editor gates | corpus completion replay, hover-types, broken files, cursor cases, run first against the old pipeline to set the bar | p1.2 | M | the four checks built; old-pipeline baselines recorded |
| p2.3 fmt, doc, wasm | re-plumb onto api | p2.1 | M | their tests at baseline; no old-crate edge |
| p2.4 cli, contest | re-plumb onto api; drop `migrate`; absorb wait and env | p2.1 | L | `test.cli-commands`, `test.layout`, `case.no-cxx`, `case.multitest-interactive` |
| p2.5 lsp | re-plumb onto api | p2.2, p2.1 | L | p2.2 checks no worse than the old bar; `case.cost-facts`; keystroke counter |
| p2.6 stress | re-plumb onto api `run_many` and input model | p2.1 | M | stress tests at baseline |
| p2.7 lint | re-plumb onto api facts (183 old-AST, 30 old-checker uses) | p2.1 | L | lint cases and records at baseline |
| p2.8 delete | delete cpl-syntax, cpl-check, cpl-ir, cpl-interp, cpl-codegen, cpl-prover, cpl-facade, cpl-contract, cpl-conform; arch bans their names | p2.3-p2.7 | S | crates gone; every gate above passes |
| p2.9 acceptance | friend-run scripted acceptance against the new binary | p2.8 | M | `accept.friend-run` built (nightly) |

p1.8 runs in gaps between p1.4-p1.7 when a step is blocked. p2.2 can start as soon as p1.2 lands.

## State after each step

| After | Works | Red, and does it block the next step? |
|---|---|---|
| p1.1 | everything as today | nothing new |
| p1.2 | new status file and runner; old lists still present | old `cpl-next` lists duplicate status (no; deleted in p1.4) |
| p1.3 | guardrails on every commit; one blocking CI, one nightly | ratchets may flag existing debt: each becomes a ledger row (no) |
| p1.4-p1.7 | new pipeline only gets cleaner; tools untouched on old pipeline | none expected; a verdict loss is a ledger row with expiry |
| p2.1-p2.7 | each tool moves alone; others stay on the old facade | the moving tool's tests until its gate passes (blocks only that tool) |
| p2.8 | one pipeline | nothing allowed red: deletion waits for every gate |

## Attack (stage 8)

Pre-mortem: six weeks on, the migration failed or made a mess. Causes and guards:

| # | Cause | Guard |
|---|---|---|
| 1 | api turns into the old facade (re-exported internals, god crate) | split api crates; `arch.tools-api-only`; module edges in arch.toml from p2.1 |
| 2 | lint's re-plumb stalls deletion | lint is last before p2.8 but may land with listed rule losses as ledger rows; deletion waits for listed, not zero, loss |
| 3 | baseline is wrong (stale lists) | p1.1 records actual runs, never the lists |
| 4 | test time creeps past 5 min/hour | `--changed` runner; `ci.wall`; `bench.loop`; nightly for slow suites |
| 5 | agents re-add shims or duplicate facts | p1.3 guardrails land before any compiler refactor |
| 6 | ratchets leak inside batches | per-commit comparison (D2) |
| 7 | a refactor in p1.5-p1.7 silently loses verdicts | status per (case, stage, config) compared per commit |
| 8 | ownership work balloons | p1.7 is gated on rule cases, not on full corpus; > 2x size triggers re-plan |
| 9 | editor quality drops on the new pipeline unnoticed | p2.2 sets the old-pipeline bar before p2.5 |
| 10 | plan rots | re-plan triggers below; `log.md` entry for each |

Audits:

- Requirements: every phase 1-2 requirement cites checks; every check names a step here
  (machine-checked by `design_grid.py`).
- Artifacts: every crate, test group, script and workflow has a verdict in `gap.md`.
- Loop: no step needs a full suite in the foreground; focused loop < 60 s throughout.

Re-plan triggers: a step over 2x its size; a measurement contradicting an assumption; a new
requirement; an interface change; a guardrail that must loosen. On a trigger, update this file
and `log.md` before continuing.
