# Feature: run

> Status: draft for review (2026-12-03). Part of `../README.md`. Builds on contract 7
> (`cpl_ir::session`: `Backend::start`, `Session::step(n) -> Ran`, `cancel()`, `outcome()`)
> and `lsp.md` §8 (`cpl/run`).

## 1. Semantics

`Snapshot::program(root)` builds the program (link, ownership lowering, optimization, the
engine) under a lease, cancellable like any call; `ProgramApi::run(input) -> RunHandle`
only starts and steps the engine, holding no lease. This document's types are
authoritative.

```rust
impl Snapshot { pub fn program(&self, root: &FileId) -> Result<ProgramApi, Vec<Diagnostic>>; }
impl ProgramApi { pub fn run(&self, input: RunInput, cancel: &Cancel) -> RunResult; }
pub struct RunInput { pub stdin: Vec<u8>, pub limits: Limits }
pub struct Limits { pub steps: u64, pub output: usize }   // memory and stack: the judge's
pub struct Cancel(..);                                     // `cancel()` from any thread
pub enum RunEnd {
    Exit(i32),
    Trap { code: &'static str, message: String, at: Option<(FileId, Span)> },
    Limit(LimitKind),                                      // Steps, Depth
    Cancelled,
}
pub struct RunResult {
    pub stdout: Vec<u8>, pub stderr: Vec<u8>,
    pub end: RunEnd,
    pub steps: u64, pub truncated: bool,  // output beyond limits.output is cut, never unbounded
}
```

- Build errors are `program`'s `Err` and nothing runs; a front-half error never reaches the
  engine. `run` blocks its thread: it steps the engine in slices of 2^20 steps and looks at
  the cancel flag and the step limit between them (decision 792).
- The run uses the snapshot it was built from; edits after the start do not affect it.
- `stdout`/`stderr` are bytes; the LSP adapter sends them as UTF-8 with replacement and a
  `stdoutLossy: true` flag when invalid (`lsp.md` §9).
- Trap locations come from the engine's trap span mapped through link to source.

## 2. Scheduling

Native: one run worker thread per run, stepping in slices of 1 M steps and checking the
cancel flag between; cancel ends the run within one slice (`run.cancel-latency`).
Wasm: runs happen in a separate run worker (`web.md` §3), stepping in slices with no
other work to interleave; cancel terminates that worker. One run at a time per document; a new
`cpl/run` cancels the previous one.

## 3. Edge cases

Infinite loop (Limit(Steps) at the configured budget, default 10^9 steps natively, 2·10^8
in wasm); infinite output (truncated at 1 MB, run continues to its end or limit); deep
recursion (`Ran::TooDeep` as Trap stack-overflow); reading past stdin end (the language's
defined EOF behaviour); a program with no `main` (diagnostic); a check that traps (Trap with
the check's site and message, the three questions of `principles.md`).

## 4. Acceptance and budgets

`run.agree`: for every run case, `RunResult` equals the case runner's engine outcome; golden
transcripts of `cpl/run` per edge case; `run.cancel-latency`. Budgets: requirement `editor.run-build`;
the engine under wasm on `bench.engine`.
