# Log

Decisions and evidence, newest last. One line each; details live in the commit.

- 2026-11-30 Ryan: redesign from scratch, avoid path dependence; I own the codebase; < 5 min/hour on tests and process; red main acceptable.
- 2026-11-30 Ryan approved: delete the old pipeline before phase 1 ends (git keeps it); invest in a comprehensive suite as the gate.
- 2026-11-30 Ryan approved order: loop speed, phase-2 facade switch + deletion, phase 1, F1-F6 (to be re-derived in process step 5).
- 2026-11-30 Ryan: no subagents; reviews are self-reviews.
- 2026-11-30 Ryan asked for the process to plan the process: process.md steps 1-7 (derive the plan from a measured gap).
- 2026-11-30 Spike: std declarations in one pass (632725464): print(1) --check 2.5 s / 817 MB -> 0.70 s / 255 MB.
- 2026-11-30 Step 1 done (e10319a1a): 56 requirements + 189 existing use cases; product use cases stay in their docs, never copied.
- 2026-11-30 Step 2 (f330b3bd9): contracts table; every requirement has one component; xtask req enforces it.
- 2026-11-30 Step 3 (25c27789a, gap.md): tools reach the old pipeline through the old AST and `today::` as much as through the facade; lint is the largest port; 57 scripts referenced by nothing.
- 2026-11-30 Ryan: keep `handbook/process/`, read it as deprecated.
- 2026-12-01 Stage 3: every requirement has one owning design, generated from requirements.toml `component`; moved std.views-never-copy to std and lang.std-ordinary to check.
- 2026-12-01 Ryan: old-solution compatibility across upgrades is out of scope for now (journeys F10 dropped).
- 2026-12-01 Ryan: no users; no compatibility constraints anywhere (process.md standing constraint).
- 2026-12-01 Ryan approved inference (774, 775) and `x!` on a place (776); decisions recorded.
- 2026-12-01 Ryan: build the whole signals toolkit (`design/signals.md`) before resuming p1.7; p1.7 resume state in `research/ownership-v2/p17-plan.md`, code on `wip/p1.7`.

## 2026-12-01: requirements name target components directly

`requirements.toml` `component` now names one of the 20 components in `design/components.toml`
(the legacy-name mapping is gone). Moved while doing it, each to the design that must make it
true: `debug.trace`, `debug.replay-overhead` -> trace; `cli.run-latency` -> cli;
`release.reproducible`, `release.platforms` -> distribution; `site.wasm-pure` -> web;
`editor.keystroke-latency` -> lsp; `ci.blocking-time`, `accept.friend-run` -> testing;
`std.library-checker-speed` -> std; `eng.single-owner-process` -> guardrails. Each design's
`Requirements owned` line is generated (`tools/design_grid.py --fix`), so it cannot drift.
`tools.md` is replaced by lsp, cli, fmt, lint, stress, trace, web and distribution designs.

## 2026-12-01: role providers are per program, conflicts are errors

A role (`@role(print)` etc.) has exactly one provider in a program's scope; two is a diagnostic
with a `hiding` fix, none is a diagnostic naming the import. Rejected: first provider wins
(silent, privileges import order) and std-preferred (violates "no privileged stdlib").
- 2026-12-02 Ryan: Devin owns the migration; no one uses the tools, so main may break and regress on the way to the end state.
- 2026-12-02 Ryan approved: delete the old pipeline and old tools now and rebuild the tools on the api (no checker-parity gate, no per-tool port); site, playground and release are off until rebuilt.
- 2026-12-02 p2.9 done out of order (e0ff40be7, 62db08504): 472k lines deleted; `cpl-next-*` renamed to contract names; the case runner's binary is `cpl-dev`.
- 2026-12-28 Ryan: no rewrite; the year architecture is architecture.md "The year architecture": checker cause and solver, driver query-only with an `ide` crate, diag as vocabulary, fixed executor roles with no silent engine fallback, and the tooling foundation (incrementality, contest model, source maps, std artifact, platform CI).
- 2026-12-30 Ryan: one session does all the remaining compiler-core work, in the order of core-plan.md (nightly green, item-relative lines, items I5-I7, std answers free of program and build, std artifact, then the rest); the doc is edited as the work finds more.
