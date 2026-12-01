# Research: tests, CI, dev loop

## Owes

- `loop.hook`, `loop.focused`, `loop.rebuild`, `ci.blocking-time`, `ci.cost-visible`,
  `eng.loop-budget`, `eng.comprehensive-suite`, `eng.status-only-improves`, `eng.guardrails`,
  `eng.contracts-enforced`, `eng.ratchets-only-tighten`, `eng.no-dead-weight`,
  `eng.requirements-checked`, `eng.plan-executable`, `eng.rules-short`, `eng.one-owner`,
  `eng.single-owner-process`, `build.debug-release-agree`, `release.reproducible`,
  `release.platforms`, `accept.friend-run`.

## Today

- **Test inventory** (`test-inventory.tsv`, generated: every Rust file with `#[test]`): 3,553
  tests in 388 files. Old pipeline crates hold 1,610 (codegen 720, check 370, interp 183, syntax
  168, prover 124, ir 39, rt 6) and are deleted with it. Tools hold 1,471 (cli 586, lint 263,
  lsp 187, stress 146, fmt 86, conform 78, contest 63, doc 40, wasm 22). The new compiler
  crates hold about 180 unit tests outside `cpl-next` (syntax 99, ir 25, engine 13, decls 8,
  db 7; check 2, lower 0, link 1) plus `cpl-next`'s 186, whose main test is the case runner
  `crates/cpl-next/tests/programs.rs`.
- **Cases**: 5,069 conformance `.cp` files; status in `tests/status.tsv` (parked, uncommitted
  migration) seeded from the old lists; plus 754 failing doc examples in
  `web/doc-examples-failing.tsv` and lint cases in two places.
- **Workflows**: 12 files, 2,174 lines: `full.yml` 938 lines on push; `release.yml` 401;
  `ci-slow.yml`, `debugger-loop.yml`, `dreams.yml`, `bin.yml` on push; `ci.yml` on push/PR;
  `acceptance.yml` cron every 2 h and push; `site.yml` cron twice an hour; `os.yml` scheduled;
  `jetbrains.yml` called; `writable-from-docs.yml` manual. Eight workflows run on every push.
- **Local tooling**: 70 scripts in `scripts/`, 76 `justfile` recipes, xtask commands `allow`,
  `arch`, `check`, `exit`, `full`, `land`, `req`, `rules`, `ws`. Commit hook
  (`.githooks/pre-commit`): `scripts/guard.py` history scan, rustfmt on staged files,
  `cargo xtask arch`. `cargo xtask check` tests compiler crates a change reaches; tools'
  suites only in `full.yml` (xtask/src/check.rs doc).
- Architecture rules: `arch.toml` (groups, edges, caps) + `arch-allow.toml` (allowlist,
  only shrinks per AGENTS.md).

## Measured

- `cargo xtask arch`: 0.73 s warm. `cargo test -q -p cpl-next-syntax`: 6.9 s warm.
- Recorded CI test times (research/perf/ci-test-times.json, 620 tests): six tests take 95–128 s
  each (cli `front_end_fuzz`, `seeded_bugs`, `differential`; lint `corpus_tests` x2,
  `plant_tests`).
- C++ stage: 28.5 s to build one 218 KB case with ASan/UBSan (backends note); this is the
  dominant cost of a full conformance run.
- Full conformance wall time on the new pipeline: not captured this session.

## Defects

1. Eight push workflows with overlapping scope; no declared tiers or budgets.
2. Slow property tests sit in the same `cargo test` targets as unit tests.
3. Compiler crates have almost no unit tests; nearly everything goes through the full case
   pipeline, so a checker change costs a pipeline run per case.
4. Status for cases, doc examples and lint lives in different files and formats.
5. Dead weight unknown: 70 scripts and 76 recipes with no "who runs this" check.
6. Wall-clock assertions in blocking tests (lsp `latency.rs`).

## Decisions

- Commit hook without tests, no pre-push hook: holds (`loop.hook`).
- `xtask` as the one entry point: holds.
- Allowlists that only shrink: holds.

## Questions for design

1. Tier assignment per suite from the inventory, with a budget per tier and a declared
   `suites.toml` so CI and local run the same list.
2. Stage-level harnesses (check-only, IR snapshot) so most cases stop needing C++.
3. Which of the 1,471 tool tests are product tests to retarget through the api, which test old
   internals and go: one decision per file.
4. One status file for every case kind, or one per kind with one format.
