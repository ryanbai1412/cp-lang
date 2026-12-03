# Feature: run

> Status: draft for review (2026-12-03). Part of `../README.md`. Builds on contract 7
> (`cpl_ir::session`: `Backend::start`, `Session::step(n) -> Ran`, `cancel()`, `outcome()`)
> and `lsp.md` §8 (`cpl/run`).

## 1. Semantics

`ProgramApi::run(input, opts) -> RunHandle` builds the program of the snapshot's root
(link, ownership lowering, optimization at `opts.opt`, the engine) and starts a session.

```rust
pub struct RunInput { pub stdin: Vec<u8>, pub limits: Limits }   // time in steps, memory, output bytes
pub struct RunHandle { session: Box<dyn Session + Send>, .. }
impl RunHandle {
    pub fn step(&mut self, steps: u64) -> RunState;   // Ran::Paused => Running
    pub fn cancel_token(&self) -> Cancel;             // contract 7's flag, settable from any thread
    pub fn finish(self) -> RunResult;
}
pub enum RunState { Running, Done }
pub struct RunResult {
    pub diagnostics: Vec<Diagnostic>,     // build errors: no session was started
    pub stdout: Vec<u8>, pub stderr: Vec<u8>,
    pub end: RunEnd,                      // Exit(code) | Trap { kind, at: Option<(FileId, Span)>, message }
                                          // | Limit(Steps | Memory | Output) | Cancelled
    pub steps: u64, pub truncated: bool,  // output beyond limits.output is cut, never unbounded
}
```

- Build errors return `diagnostics` and `end: Exit(None)` without running; a front-half error
  never reaches the engine.
- The run uses the snapshot it was built from; edits after the start do not affect it.
- `stdout`/`stderr` are bytes; the LSP adapter sends them as UTF-8 with replacement and a
  `binary: true` flag when invalid.
- Trap locations come from the engine's trap span mapped through link to source.

## 2. Scheduling

Native: one run worker thread per run, stepping in slices of 1 M steps and checking the
cancel flag between; cancel ends the run within one slice (`run.cancel-latency`: p95 50 ms).
Wasm: the worker steps one slice per `tick()` so diagnostics and requests interleave with a
long run, and cancel takes effect at the next slice. One run at a time per document; a new
`cpl/run` cancels the previous one.

## 3. Edge cases

Infinite loop (Limit(Steps) at the configured budget, default 10^9 steps natively, 2·10^8
in wasm); infinite output (truncated at 1 MB, run continues to its end or limit); deep
recursion (`Ran::TooDeep` as Trap stack-overflow); reading past stdin end (the language's
defined EOF behaviour); a program with no `main` (diagnostic); a check that traps (Trap with
the check's site and message, the three questions of `principles.md`).

## 4. Acceptance and budgets

`run.agree`: for every run case, `RunResult` equals the case runner's engine outcome; golden
transcripts of `cpl/run` per edge case; `run.cancel-latency`. Build of a 300-line program
p95 300 ms native warm, 1 s wasm; the engine within 3× of native speed under wasm on
`bench.engine`.
