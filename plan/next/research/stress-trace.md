# Research: stress, trace, replay

## Owes

- `debug.wrong-answer-loop` (stress finds and shrinks a failing input fast),
  `debug.input-model` (one model from `read()` types drives validation, stress, shrinking),
  `debug.trace`, `debug.replay-overhead`, `cli.multitest-interactive`.

## Today

- `cpl-stress` 17,940 lines, 146 tests: `spec/walk.rs` 2,049, `shrink.rs` 1,406, `program.rs`
  1,244, `judge.rs` 1,107, `spec.rs` 1,076, `cli.rs` 1,021, `spec/syntax.rs` 929. Uses
  `cpl_syntax::` 56 times and 32 `cpl_facade::` names: its input model is derived from the old
  AST, not from checker types.
- Trace: `cpl-driver/src/trace.rs` 139 lines in the new driver; the CLI's trace, live view and
  DAP debugger (`cpl-cli/src/trace.rs`, `live.rs`, `dap.rs` 1,359) run on the old pipeline.
- Spec: spec/tools/stress.md 25 lines, spec/tools/trace-debug.md 46 lines: thin compared with
  the code.

## Measured

- No timing of the wrong-answer loop exists for either pipeline.

## Defects

1. Input model lives in stress over old syntax instead of in the checker (check note,
   `debug.input-model`).
2. Trace/replay/DAP are old-pipeline only; the new engine emits events
   (`crates/cpl-driver/src/tests/events.rs`) but nothing consumes them in tools.
3. Spec is far thinner than behaviour; tests are the real spec.

## Questions for design

1. Input model as an api query from `read()` call types (one producer), consumed by stress,
   validation and shrinking.
2. Trace format: engine events -> one trace file format consumed by CLI, DAP, editors.
3. Which stress features are must-have for F-stage cutover vs later.
