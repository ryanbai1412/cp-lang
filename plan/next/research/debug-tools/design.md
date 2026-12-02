# Development-loop signals: design (v2)

Status: proposal for review. Replaces the first draft (d2e669ab8). Evidence: `evidence.md`,
`core-fixes.tsv`, `fixes.tsv`. Prior art read from sources: `prior-art.md`.

## 1. Goal and scope

Every signal the development loop gives must be **true** (it describes the code and data we
think it does), **complete** (a failure produces a signal), **fast** (it arrives while the
change is still in our head) and **pinpointed** (it names the cause, not a symptom count).

Signals in scope: every compiler stage's output and diagnostics (syntax, decls, check, link,
own, lower, opt, cpp, interp, engine), the case runner and its ledgers, xtask and its generated
files, hooks, CI, the LSP, the debugger, stress/judge tools, and the reports agents write.
Ownership is one client of this design, not its subject.

For every failure class we take the cheapest strong remedy, in this order:
1. **Prevent** it by construction (the wrong state can't be built).
2. **Detect** it mechanically (a check fails, naming the class).
3. **Explain** it fast (one command shows why).

Non-goals: a profiler (perf stays with `--work` counters and `loopbench`), a GUI, a global
logging dispatcher, compatibility with old tools.

## 2. Failure classes and their remedies

From `evidence.md` (21 session episodes, 74 hand-read core fixes, 1269 keyword-classified):

| Class | Property | Remedy | Section |
|---|---|---|---|
| Artifact from other code/data/config (binary, std, generated file, cache, log, commit) | True | prevent: identity on every artifact, checked by every consumer | 3 |
| Hand-synced ledgers and lists drift (14 of 74 core fixes) | True, Fast | prevent: derived files are regenerated, never edited; check by regeneration | 3.3 |
| Non-idempotent generators, stale filters, duplicated lines | True | detect: generator laws tested (`--fix` twice is a no-op) | 3.3 |
| Behaviour keyed on names or debug text (5 fixes) | True | prevent: typed flags; arch rule against `format!("{:?}")` in decisions | 8 |
| Flaky rows (parallel splits, timeouts under load) | True | detect: rerun changed rows alone before reporting | 6 |
| Wrong accepts, silent copies, skipped IR variants, rules without cases | Complete | detect: oracles (differential, dynamic ownership), copy accounting, exhaustive-match lint, coverage grid | 5 |
| Fixpoint/cycle bugs, crashes | Complete | detect: IR verifier between stages, generated programs | 5 |
| Slow loops: 4-5 min focused runs, arch errors at commit, CI-only C++ | Fast | budgets + result cache + checks in `xtask check` | 7 |
| "818 rows worse", wrong error with no rule, unreduced crash | Pinpointed | origins, events, facts, grouping, reducer, bisect | 4, 6 |

## 3. Identity (true signals)

### 3.1 Model
An **identity** is `cpl-id/1 build=<b> inputs=<i> config=<c> tree=<t>`:
- `build`: hash of compiler + std sources (`cpl_cases::build_id`, exists).
- `inputs`: hash of the artifact's own inputs (case file, std on disk, generator inputs).
- `config`: hash of every option that changes output (stage, `--std`, `CPL_NEXT_FRONT`,
  engine/C++, flags). Options are an enum the driver hashes, so adding one can't be forgotten.
- `tree`: `git describe --always --dirty` plus the checkout root (worktree).

### 3.2 Rules
1. **Binaries** embed `build` and their checkout root; they refuse to run when either mismatches
   (landed: `fresh.rs`). The LSP server does the same and reports its identity in
   `serverInfo`.
2. **One front door:** `cargo xtask run|cases|dump|reduce|bisect` builds what it uses first.
   Long runs use frozen copies under `target/frozen/<build>/` (landed for cases).
3. **Every report** (case summary, `xtask` output, CI shard log, an agent's progress report)
   starts with the identity line. A number without one is not evidence.
4. **Caches** are keyed by the full identity; a lookup with any field different misses. CI runs
   1% of cached rows uncached and fails on a difference (detects cache bugs).
5. **Run outputs** go to `target/runs/<build>-<config>/`, never `/tmp`; `xtask` prints the path.

### 3.3 Derived files
Every generated file (`status.tsv`, `std-unchecked.tsv`, `surface.tsv`, `forms.toml`,
`STATUS.md`, baselines) is listed in `plan/next/derived.toml` with its generator. Rules:
- First line: `# derived by <cmd> from <inputs-hash>; do not edit`.
- `cargo xtask arch` regenerates each in memory and fails on a difference, naming the
  generator to run. Hand-edits and stale files are therefore impossible to land.
- Each generator has two law tests: running it twice changes nothing; its output is
  independent of hash order and thread count.
- Ledgers that record *judgement* (wrong-verdict lists, debt) are not derived; they are keyed
  by case id and checked for duplicates and expiry (exists: `ledger.expiry`).

## 4. Seeing decisions (pinpointed signals)

### 4.1 Diagnostic origins (landed, 2166c1eb7)
Every `Msg` records the compiler `file:line` that made it (`#[track_caller]`), shown by
`--log diag` and stored in case results. Add `--stop-at E0302[@file:line]`: the driver passes a
flag in the stage context and the stage panics at that diagnostic's creation, giving a
backtrace (rustc's `-Z treat-err-as-bug`).

### 4.2 Events
**API** (in `cpl-next-base::log`, no dependencies):
```rust
pub struct Log<'a>(Option<&'a dyn Sink>);           // None: every call is one branch
pub trait Sink: Sync { fn on(&self, t: Topic, l: Level) -> bool; fn emit(&self, e: &Event); }
pub struct Event<'a> { pub topic: Topic, pub level: Level, pub item: Option<&'a str>,
                       pub span: Option<Span>, pub what: &'static str,
                       pub fields: &'a [(&'static str, Val<'a>)], pub origin: Origin }
```
Stages take `Log` from their context and call `log.ev(topic, level, "lend born", &[...])` and
`let _g = log.enter(topic, item)` for nesting. `Topic` is a `&'static str` from a registry
(`plan/next/topics.toml`: stage, area, one-line meaning); an arch check rejects unregistered
topics. Stages never read filters, print or install anything (arch.purity, extended to ban
`eprintln!`/`dbg!` in stage crates).

**Why not `tracing` in stages:** its dispatcher is global state (forbidden in stages), its
callsite filter cache is process-wide, and memoized queries would log only on first compute.
The explicit handle is testable (a test passes a `Vec` sink and asserts on events). The driver
may forward events to `tracing` for the LSP.

**Queries and caching:** a memoized answer emits nothing. When a filter selects a query key,
the driver computes that key in a forked `Db` with memo bypass for the selected keys, so the
log is complete for what you asked about and normal runs pay nothing. Events never feed
answers (a test runs the suite with a sink that records everything and compares answers).

**Parallelism:** events are buffered per task and flushed in item order, so logs are
deterministic; `--log-threads` adds task ids.

**Filters** (rustc's lesson: by item/query, not just module):
`--log <topic>[=<level>][@<item-regex>]`, repeatable. Examples: `--log own=debug@Heap.pop`,
`--log check.unify=trace@main`, `--log link.instance@^List<`. Output: indented text, or
`--log-json` JSON lines whose first line is the identity and schema `cpl-log/1`.

### 4.3 Stage dumps
`cargo xtask dump FILE --item f [--stage S | --after-all] [--diff]` prints `f` after each
stage (Go `GOSSAFUNC`, LLVM `-print-after-all -filter-print-funcs`). `--diff` shows only what
each stage changed. The IR verifier runs between every pair of stages in debug builds and in
every `xtask` run (exists, 152149266); a failure names the stage that broke the invariant.

### 4.4 Facts
Each analysis returns its decisions as data through a separate on-demand query
(`check_facts`, `own_facts`, `link_facts`, `lower_facts`) that runs the same code with a
recording `Record` implementation; the normal path uses a no-op one, so facts can't drift
from behaviour. Schema `cpl-facts/1`, per item:
- check: type of each expression and binding, each inference step's source.
- own: each lend (born/dies, sources, kind), live set per statement, argument modes, writes and
  conflicts, moves, and the rule that decided each error.
- link: instances and why each was made; closure sets.
- lower: every copy, move and drop inserted, with its reason.
Cases may assert on facts: `//# copies: 0`, `//# facts own: xs lent 3..5`. Silent copies then
fail a case instead of passing.

## 5. Oracles (complete signals)

1. **Differential backends:** interp, engine and C++ must agree on output and traps (exists in
   the runner); disagreements are their own status.
2. **Dynamic ownership oracle** (Miri's model): the reference interpreter, in `--check-own`
   mode, tracks per-place lend and move state and traps on a write through a live read lend,
   a read after move, or a lend that outlives its source. A program the checker accepts and the
   oracle traps on is a wrong accept, found mechanically.
3. **Copy accounting:** the interpreter counts deep copies; a case's `//# copies:` must match.
4. **Generator:** `xtask gen own --rule R05.7 --n 500` builds small programs over the
   rule × value-kind × context grid and runs checker vs oracle. Background or CI only.
5. **Coverage grid:** every spec rule × kind × context cell has a case; `xtask arch` fails on
   an empty cell. Same pattern for other chapters as they are gridded.
6. **Exhaustiveness:** an arch lint rejects `_ =>` arms on IR enums in stage crates, so a new
   variant can't be skipped silently.

## 6. Triage (pinpointed reports)

- Each case result records verdict, code, origin, first std site and identity.
- `xtask cases --diff` groups changed rows by (old → new verdict, code, origin, std site),
  largest group first: "600 of 818: E0602 from own/check/keep.rs:212 at std/list.cp:308".
- Rows that changed are rerun alone, serially, before the report; rows that differ are marked
  flaky and reported separately, never mixed into regressions.
- `xtask reduce CASE --keep '<predicate>'` deletes statements/items/expressions while the
  predicate (same verdict and origin, oracle trap, backend mismatch) holds.
- `xtask bisect CASE` bisects commits on the frozen-binary cache; `--stage-limit N` stops
  lowering/opt after the N-th transform to find the one that breaks output (opt-bisect-limit).

## 7. Budgets (fast signals)

| Loop | Budget | How |
|---|---|---|
| `cpl-next FILE --check`, one small file | < 300 ms | existing work; S0 |
| Same with `--log`/`--explain` on one item | < 2 s | memo bypass only for selected keys |
| `xtask run` after a one-line stage edit | < 15 s | incremental build |
| Focused front-end run (~300 cases) | < 60 s; cached rerun < 10 s | result cache keyed by identity |
| `xtask check` incl. arch | < 60 s | arch moves into check |
| Reduce, bisect | < 5 min, background | frozen binaries |
| Generator / full suites | CI or background | never waited on |
`loopbench` records each budget; going over one is a status row like any other.

## 8. Guardrails (so the system can't decay)

Each is an arch or test check, named in `plan/next/checks.toml`:
- Stage crates: no print/env/IO/global state (extend arch.purity to print macros).
- Every topic registered; every derived file listed and regenerated by arch.
- Every generator has idempotence and order-independence tests.
- No IR `_ =>` arms in stage crates; no decisions from `{:?}` text or name prefixes.
- Every artifact writer goes through one `artifact::write` that adds the header.
- Every case-runner report and xtask summary prints the identity (test on output).
- Facts and events can't change answers (equivalence test).
- Every fixed bug adds an `evidence.md` row (class, property, how found, time, remedy level);
  a monthly review turns any class seen 3+ times into a new prevent/detect check.

## 9. Replay against history

| Episode | Before | With this design |
|---|---|---|
| Stale `target/debug/cpl-next` after `cargo build -p cpl-next` | 15 min | refused at start (landed) |
| Stale reference interpreter in runner | ~30 min | runner freezes both from one build (landed) |
| Std read index silently copying (`r.len` prints stale 2) | hours | `//# copies: 0` case fails; `own_facts` shows the copy and its reason |
| 985 false errors from coarse liveness | ~1 h of `eprintln!` | `xtask cases --diff` → one group; `--log own=debug@f` shows the lend's live range |
| "818 rows worse" | manual grouping | `--diff` groups by origin and std site |
| 24 wrong accepts invisible until old checker off | unknown | `--check-own` oracle traps on each; generator finds new ones |
| Flaky split rows reported as regressions | repeated reruns | rerun-alone marks them flaky |
| Lambda sets read from debug text (7f8ac4252) | bug in prod | arch lint rejects `{:?}`-based decisions |
| Closure-set round cap (70fd9586e) | silent truncation | verifier + generated recursive programs |
| `--fix` unstable (953fd12ab, 064f3f650) | churn commits | generator law test fails |
| Ledger hand-syncs (14 commits) | a commit per fix | derived files regenerate; judgement ledgers keyed and checked |
| Arch violations found at commit | late rework | arch runs in `xtask check` |
| Wrong E0302 from unknown rule | grep for message | `--log diag` origin (landed) |
Gaps the replay leaves: performance regressions (left to `loopbench`), and semantic
spec mistakes, which only review and cases catch.

## 10. Versioning and failure behaviour

- Schemas `cpl-id/1`, `cpl-log/1`, `cpl-facts/1`, `cpl-result/1`: fields may be added; any
  removal or meaning change bumps the major; readers reject an unknown major with a message.
- A tool that can't establish identity (no git, unknown root) says so in the identity line and
  never silently reuses caches.
- Logging and facts are compiled into release builds (off by default, one branch each), so a
  user's bug report can include `--log-json`.

## 11. Build order

Already landed: stale-binary refusal + `xtask run`, run identity, diagnostic origins.
1. Identity on derived files and caches; arch regeneration check; generator law tests (½ day).
2. `Log` API, topic registry, driver filters, memo bypass, `--stop-at` (1 day).
3. `xtask dump --after-all --diff`; IR-arm lint (½ day).
4. Triage: result rows with origin, `--diff` grouping, rerun-alone, result cache (1 day).
5. Facts queries for own and lower, `//# copies:` (1 day, with p1.7).
6. Dynamic ownership oracle, generator, coverage grid (2-3 days, p1.7 soundness).
7. Reducer and bisect (1 day).
Each lands with its tests and guardrail checks, and its replay row is verified for real.
