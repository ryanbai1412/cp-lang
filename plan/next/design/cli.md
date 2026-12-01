# Design: `cpl` command line and contest flows

Status: stage 3 design. Research: `../research/cli.md`. Spec: `spec/tools/cli.md`,
`bundle.md`, `judge-profiles.md`, `explain.md`.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `engine.no-cxx-needed`, `cli.commands`, `cli.layout`, `cli.multitest-interactive`; serves `cli.json`, `cli.run-latency`, `debug.wrong-answer-loop`, `accept.friend-run`.

## 1. Responsibilities

`cpl-cli` owns argument parsing, the command table, the problem layout (`d.cp` + `d.tests/`),
file discovery (most recently edited `.cp`), text and JSON rendering of api results, exit codes,
and process concerns (stdin/stdout, clipboard, terminal, child processes). `cpl-contest` owns
judge flows: Competitive Companion import, `fetch`, sample files, interactive peers, checkers,
`submit`. Each command is a function `(Args, &Snapshot) -> Report`, with one renderer for text
and one for JSON.

Not its job: compiling, running, formatting, linting, stressing or tracing. Commands call the
api and the tool crates' library entry points (`fmt::format`, `lint::run`, `stress::run`,
`trace::record`); the CLI is the only crate allowed to depend on several tools (it is the
binary that assembles them), and no tool depends on it.

## 2. Interface

Command table (from `cli.commands`, one module per command, each under 300 lines):
`new fetch check fix run test watch stress locate judge explain replay dap profile cover bench
fmt lint build submit judges vendor doc lsp setup report self`, plus `--help --json`.

Proposed drop (no users, no compatibility, `process.md`): `migrate` (it rewrites removed
spellings for old solutions; nothing old exists). Listed for Ryan at the design checkpoint
because it removes a promised command.

Shared types:

```rust
pub struct Args { pub cmd: Cmd, pub files: Vec<PathBuf>, pub json: bool, pub judge: Option<String>, .. }
pub enum Exit { Ok = 0, Errors = 1, Usage = 2, ProgramFailed = 3, Unbuilt = 4, HostStack = 6 }
pub trait Report: serde::Serialize { fn text(&self) -> String; fn exit(&self) -> Exit; }
pub struct Problem { pub source: PathBuf, pub tests: PathBuf, pub limits: Limits, pub judge: JudgeProfile }
```

JSON: one schema per command, versioned with the api schema (`api.md` section 6); key rules
from `spec/tools/cli.md` (units as suffixes, one meaning one key) are checked by the JSON
contract test.

## 3. Data flow

```text
argv -> Args -> Problem (layout + cp.toml via config schema) -> Workspace from disk files
     -> Snapshot -> command fn: api queries / tool entry points -> Report -> text | JSON, Exit
cpl run d:  program(root, Job::local) -> run_many(samples) on the engine -> compare / checker
cpl build:  program(root, Job::judge(profile)) -> cpp -> size check -> file | clipboard
cpl test (interactive): run_interactive(solution, interactor)
cpl watch:  one long-lived Workspace; file events -> apply -> rerun check + samples
```

`engine.no-cxx-needed`: run, test, stress, trace and watch never invoke a C++ compiler; only
`build --run`, `submit`, `profile` and `bench` do.

## 4. Invariants

1. Every command with output has `--json`, and its text output is a rendering of the same
   `Report` (no fact only in text).
2. Exit codes follow the table above for every command.
3. Same input files, seed and toolchain give the same output bytes.
4. `run`/`test` never need a C++ compiler; a test asserts it with `PATH` stripped of `g++`.
5. The CLI never parses source or builds diagnostics itself (arch: no `cpl-syntax` edge).

## 5. Errors

Usage errors: one line naming the command and option plus that command's usage (exit 2).
Program rejected: diagnostics as `cpl check` prints them (exit 1). Program failed: the trap in
source terms (exit 3). Internal compiler error: api crash isolation returns a crash bundle;
the CLI prints its path and suggests `cpl report --last` (exit 101 reserved). Missing files,
missing `d.tests/`, unreadable `cp.toml`: one diagnostic each with the path and the fix.

## 6. Budgets

| What | Budget | Measured |
|---|---|---|
| `cpl run` 200-line file on samples, warm | < 300 ms | nightly (`cli.run-latency`) |
| `cpl check` cold, `print(1)` | < 150 ms (today 0.74 s) | nightly; blocking counter: std decls loaded from the artifact, zero std parses |
| `cpl build` 200-line file | < 500 ms | nightly |
| `cpl-cli` source | < 6,000 lines (today 12.2k src, 44.6k with tests) | G4 |

## 7. Tests

- Command tests through the library (`run(args, snapshot) -> Report`), not the binary: one
  per command per documented behaviour in `spec/tools/cli.md`, plus the JSON contract test.
- A small set of process-level smoke tests (argv, exit code, stdin/stdout, clipboard stub).
- Contest: fake judge server for `fetch` and Competitive Companion; interactive peer cases.
- Acceptance: the seven-step friend run (`accept.friend-run`) scripted nightly.
- The slow CLI property tests (`front_end_fuzz`, `seeded_bugs`, `differential`, 95–128 s)
  move to the suites that own their property (syntax fuzz, backends differential) and to
  nightly.

## 8. Alternatives

| Option | Verdict |
|---|---|
| Keep CLI as a hub with tool logic inside (today) | rejected: every tool change rebuilds and retests 586 CLI tests |
| One binary per tool (`cpl-fmt`, `cpl-lint`) | rejected: `cli.commands` asks for one binary |
| `clap` for parsing | adopt if build cost is small (measure); hand parser today |
| Commands shell out to each other | rejected: library calls, one process |

## 9. Differences from prior designs and code

- Two CLIs today (`cpl`, `cpl-next`); one after the cutover, `cpl-next`'s flags become
  `cpl check/run/build` and `dump-ir` moves to an `xtask` debug command.
- `cpl-cli` depends on `cpl-syntax` (12 uses) and 35 facade names; the design depends on the
  api only, plus tool entry points.
- DAP (`dap.rs` 1,359 lines), trace and live view move to the trace crate (`trace.md`).
- `setup.rs`, `toolchain.rs`, `self` move to distribution (`distribution.md`).
- Kept: command table, layout, exit codes, JSON key rules, judge profiles as data.
