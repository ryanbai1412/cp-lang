# Research: CLI and contest

## Owes

- `cli.commands`, `cli.json`, `cli.layout`, `cli.run-latency`, `cli.multitest-interactive`,
  `cli.config`, `accept.friend-run`, `release.reproducible`, `release.platforms`.

## Today

- `cpl-cli` 44,590 lines (src 12.2k: `lib.rs` 1,907, `dap.rs` 1,359, `setup.rs` 1,308,
  `toolchain.rs` 983, `report.rs` 980, `commands.rs` 807, `submit.rs` 468, `samples.rs` 460),
  586 tests; the rest is tests and fixtures. Depends on every tool crate and on `cpl-syntax`
  (12 uses) and 35 `cpl_facade::` names.
- `cpl-contest` 7,373 lines, 63 tests (submit, samples, judge flows).
- `cpl-next` has its own small CLI (`cli.rs` 190, `main.rs` 168: `--check`, `--cpp`,
  `--engine`, `--json`, `--judge`, `--trace`, `--std-modules`, `dump-ir`).
- Spec: spec/tools/cli.md (224 lines), cp-toml.md, bundle.md, judge-profiles.md, explain.md.

## Measured

- Slowest CI tests overall are CLI property tests (research/perf/ci-test-times.json):
  `front_end_fuzz` 127.7 s, `seeded_bugs` 118.5 s, `differential` 94.7 s.
- `cpl-next --check print(1)`: 0.8–1.0 s (db note); `cli.run-latency` target unmet.

## Defects

1. CLI crate is a hub depending on every tool, so any tool change rebuilds and retests it.
2. Two CLIs (`cpl`, `cpl-next`).
3. Slow property tests mixed into the CLI crate's test target.

## Questions for design

1. `cli` depends only on `api` and tool crates' library entry points; tool crates never depend
   on each other (wasm currently depends on lint/lsp/stress).
2. Which old CLI tests are product tests (keep, retarget) and which test old internals (drop):
   decided per file from the inventory.
3. `cpl-next` binary deleted once `cpl` runs on the api.
