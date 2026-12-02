# Development-loop signals: design (v2)

Status: proposal, revised after an adversarial review (section 12). Replaces the first draft
(d2e669ab8). Evidence: `evidence.md`,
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
| Fixpoint/cycle bugs, crashes | Complete | detect: IR verifier between stages, completeness checks, generated programs | 5 |
| Agents sharing a checkout or target dir replace binaries mid-run | True | prevent: per-worktree target dir, atomic frozen copies with a lock | 3.2 |
| CI config drift: a check or suite runs in no job, stale filters | Complete | prevent: CI matrix generated from `checks.toml` and `tests/suites.toml` | 8 |
| Nondeterministic counters (cycle settling order, `db.rs:352`) | True | prevent: deterministic settling order | 4.2 |
| Slow loops: 4-5 min focused runs, arch errors at commit, CI-only C++ | Fast | budgets + result cache + checks in `xtask check` | 7 |
| "818 rows worse", wrong error with no rule, unreduced crash | Pinpointed | origins, events, facts, grouping, reducer, bisect | 4, 6 |

## 3. Identity (true signals)

### 3.1 Model
An **identity** is `cpl-id/1 build=<b> inputs=<i> config=<c> tree=<t>`:
- `build`: hash of compiler + std sources (`crates/cpl-cases/src/build_id.rs`, exists), plus
  `rust-toolchain.toml`, the cargo profile and RUSTFLAGS, and the C++ compiler version.
- `inputs`: hash of the artifact's own inputs (case file, std on disk, generator inputs).
- `config`: hash of every option that changes output (stage, `--std`, `CPL_NEXT_FRONT`,
  engine/C++, flags). Options are an enum the driver hashes, so adding one can't be forgotten.
  Environment variables the tools read are an allowlist in `cpl-env`; the driver fails on a
  `CPL_*` variable outside it.
- `tree`: `git describe --always --dirty` plus the checkout root (worktree). It is printed,
  never hashed into cache keys (a key with it would miss on every commit).

### 3.2 Rules
1. **Binaries** embed `build` and their checkout root; they refuse to run when either mismatches
   (landed for `cpl-next` only: `crates/cpl-cases-bin/src/bin/cpl-next/fresh.rs`). The same
   check moves into a shared crate used by every binary: cli, LSP (which reports its identity
   in `serverInfo`), and frozen copies.
2. **One front door:** `cargo xtask run|cases|dump|reduce|bisect` builds what it uses first.
   Long runs use frozen copies under `target/frozen/<build>/` (landed for cases), written by
   atomic rename and held with a lock file while a run uses them. Each worktree gets its own
   `CARGO_TARGET_DIR` by default, so another agent's build can't replace a binary mid-run.
3. **Every report** (case summary, `xtask` output, CI shard log, an agent's progress report)
   starts with the identity line. A number without one is not evidence.
4. **Caches** are keyed by `build`+`inputs`+`config`; any difference misses. CI reruns a
   deterministic rotating slice of cached rows uncached (the whole cache weekly) and every row
   whose config is new, failing on a difference.
5. **Run outputs** go to `target/runs/<build>-<config>/`, never `/tmp`; `xtask` prints the path.

### 3.3 Derived files
`plan/next/derived.toml` lists every generated file, its generator and its kind:
- **Pure** (`forms.toml`, `surface.tsv`, `STATUS.md`, `std-unchecked.tsv` once it is computed
  by a check-only pass): `cargo xtask arch` regenerates each in memory and fails on a
  difference, naming the command to run. Generation must stay within the `xtask check` budget;
  a file that can't is measured, not pure.
- **Measured** (`status.tsv`, baselines: they need a conformance run): CI is the authority. Its
  run measures them and fails when the committed file differs; locally, the producing run's
  identity is kept in `target/derived/<file>.id`, and `xtask` warns when a committed measured
  file is older than its last local run.
- Committed files carry no hashes (they would conflict on every rebase); provenance stays in
  `target/`. Derived files get a merge driver that regenerates instead of merging text.
- Each generator has two law tests: running it twice changes nothing; output is independent of
  hash order and thread count.
- Ledgers that record *judgement* (wrong-verdict lists, debt, flake rows) are not derived; they
  are keyed by case id and checked for duplicates and expiry (exists: `ledger.expiry`).

## 4. Seeing decisions (pinpointed signals)

### 4.1 Diagnostic origins (landed, 2166c1eb7)
Every `Msg` records the compiler `file:line` that made it (`#[track_caller]`), shown by
`--log diag` and stored in case results. Add `--stop-at E0302[@file:line]`: the driver passes a
flag in the stage context and the stage panics at that diagnostic's creation, giving a
backtrace (rustc's `-Z treat-err-as-bug`). The driver allows it only for one item on one
thread, so it never kills a parallel worker or the LSP.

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
`let _g = log.enter(topic, item)` for nesting. `Topic` is an enum generated from
`plan/next/topics.toml` (stage, area, one-line meaning), so an unregistered topic doesn't
compile. Stages never read filters, print or install anything.

**Purity enforcement:** today `arch.purity` is a text count (`xtask/src/arch.rs`, `PURITY`
list, which does include print macros), not the clippy check `checks.toml` claims; it misses
`std::io::stderr()`, `use` aliases and calls through re-exports. It becomes clippy `disallowed_macros`,
`disallowed_methods` and `disallowed_types` for stage crates, required to be zero, and the
check is marked unbuilt until then. Spike result: a per-crate `clippy.toml` with
`disallowed-macros`/`disallowed-methods` catches `eprintln!` and `std::env::var` in
`cpl-next-check`; clippy on that crate takes 12 s.

**Why not `tracing` in stages:** its dispatcher is global state (forbidden in stages), its
callsite filter cache is process-wide, and memoized queries would log only on first compute.
The explicit handle is testable (a test passes a `Vec` sink and asserts on events). The driver
may forward events to `tracing` for the LSP.

**Queries and caching:** a memoized answer emits nothing. When a filter selects a query key,
the driver forks the `Db` and drops every memo of the selected stage's query types
(`Db::forget_query::<Q>()`, new). Spike result: memo dependencies are opaque closures that
record revisions, not keys, so per-key dependency closures can't be computed; dropping whole
query types is simple and sound, and a cycle's members all recompute together. Earlier stages
stay memoized and silent, which is what a stage filter asks for. One file's stage recompute
is well under the 1 s logging budget (to be measured in `loopbench`). A test checks that each recomputed answer equals the memoized
one. Events never feed answers: `Sink::on` is the only value stages read, and a test runs
cases under random filter subsets and compares answers with logging off.

**Determinism:** cycle members already settle in a stable order (`Member::order`: query name,
then stable key hash), but the number of rounds still depends on which thread enters the cycle
first (`db.rs:352`), so `computed()` varies. Budgets and counters use `keys()` and logical work
counters, which don't; logs print rounds only at `trace` level.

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

### 4.3a Query results
`cargo xtask query FILE <query>@<key-regex>` (for example `decls@List`, `own@main`) prints the
answer of any registered query and, with `--deps`, the tree of queries it read. Every query's
`Value` implements a `Show` trait (structured, versioned output, not `Debug` text), enforced by
the `Query` trait bound.

### 4.3b Logging rule
Decision points log first (unify, impl search, link instances, lend birth and death, lowering
inserts); the rest as bugs touch it. When debugging, add events, keep them, and write them for
the general decision, not the one bug. An `eprintln!` in a stage fails clippy (4.2), so the
only way to look inside a stage is a lasting event. AGENTS.md states the rule with its check.

### 4.4 Facts
Each analysis already returns some facts with its answer (`OwnResult.facts` in the ownership
design). That stays the only channel: the normal query returns one facts struct per stage, the
same data the stage decided from, so facts can't drift from behaviour. Detail that is costly to
keep (per-statement live sets, inference steps) is filled only when the driver asks for
`Detail::Full`, which is part of the query key. No second implementation, no generic
recorder doubling stage codegen. Schema `cpl-facts/1`, per item:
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
   oracle traps on is a wrong accept. Like Miri it only sees executed paths, so each soundness
   case must carry an input that reaches the violation (checked: the oracle traps on the
   case's own negative twin).
3. **Copy accounting:** the interpreter counts deep copies; a case's `//# copies:` must match.
4. **Whole-language fuzzing:** generated well-typed programs run on interpreter, engine and C++
   and must agree; mutated corpus files must never crash a stage (an internal error is a
   finding); every finding is reduced (6) and stored as a candidate case under
   `tests/fuzz/found/`. Background or nightly; seeds are recorded so a finding replays.
5. **Ownership generator:** `xtask gen own --rule R05.7 --n 500` builds small programs over the
   rule × value-kind × context grid and runs checker vs oracle. Background or CI only.
5. **Coverage grid:** every spec rule × kind × context cell has a case; `xtask arch` fails on
   an empty cell. Same pattern for other chapters as they are gridded.
6. **Exhaustiveness:** clippy `wildcard_enum_match_arm` on IR enums in stage crates, ratcheted
   to zero (the review counted 688 `_ =>` arms in compiler crates), so a new variant can't be
   skipped silently.
7. **Completeness checks for fixpoints:** each fixpoint (closure sets, instances, lends) has a
   debug-build check that one more round changes nothing; a truncated set is well-formed IR
   that the verifier alone would pass.

## 6. Triage (pinpointed reports)

- Each case result records verdict, code, origin, first std site and identity.
- `xtask cases --diff` groups changed rows by (old → new verdict, code, origin, std site),
  largest group first: "600 of 818: E0602 from own/check/keep.rs:212 at std/list.cp:308".
- Up to 50 changed rows are rerun alone before the report. A row that passes alone still counts
  as failing until a flake row with an expiry exists in the ledger, so load-only timeouts and
  stack problems can't vanish as "flaky". Every row records its time margin to the limit.
- `xtask why CASE`: one report for one case: identity, expected vs actual verdict, the
  diagnostic and its origin, a rerun alone, the reduced program, and (when the case passed at
  some earlier build in the result cache) the bisected commit.
- `xtask reduce CASE --keep '<predicate>'` deletes statements/items/expressions while the
  predicate (same verdict and origin, oracle trap, backend mismatch) holds.
- `xtask bisect CASE` bisects commits on the frozen-binary cache; `--stage-limit N` stops
  lowering/opt after the N-th transform to find the one that breaks output (opt-bisect-limit).

## 7. Budgets (fast signals)

Targets come from `plan/next/requirements.toml`; the measured baseline is where the ratchet
starts. `loopbench` gets a row per loop now, before the tools land.

| Loop | Target | Measured now |
|---|---|---|
| `cpl-next FILE --check`, `print(1)` | 150 ms (`front.check-latency`) | 0.70 s release (gap.md) |
| Same with `--log`/facts on one item | target + 1 s | - |
| Rebuild after a one-line stage edit | 10 s | 12.7-16 s dev (spikes.md S-rebuild) |
| Focused front-end run (~300 cases) | 60 s; cached rerun 10 s | 4-5 min for 748 cases |
| `xtask check` incl. arch | 60 s | arch at commit only |
| Reduce, bisect | 5 min, background | - |
| Generator, full suites | CI or background | - |

## 8. Guardrails (so the system can't decay)

Each is an arch or test check, named in `plan/next/checks.toml`:
- Stage crates: no print/env/IO/global state, by clippy disallowed lists at zero (4.2).
- Topics are a generated enum; every derived file is listed and pure ones regenerated by arch.
- The CI matrix is generated from `checks.toml` and `tests/suites.toml`; a check or suite with
  no job fails `xtask arch`.
- `std::fs::write`/`File::create` are banned in xtask and the case runner outside `artifact`.
- Every generator has idempotence and order-independence tests.
- No IR `_ =>` arms in stage crates; no decisions from text: a test-backed rule that stage
  code never calls `format!`/`to_string`/`starts_with` on names or `Debug` output to decide.
- Every artifact writer goes through one `artifact::write` that adds the header.
- Every case-runner report and xtask summary prints the identity (test on output).
- Facts and events can't change answers (equivalence test).
- Every `fix` commit carries a `Class: <class>` trailer (from the section 2 list), checked by the
  hook; `xtask evidence` tallies trailers from git, and any class seen 3+ times in a month
  without a prevent/detect check becomes a todo.
- Logging and facts are on in native builds (one branch when off) and behind a feature that is
  off for wasm, whose size budget is unmeasured.

## 9. Replay against history

Claims are what each mechanism would do; each row is verified for real when its tool lands.

| Episode | Before | With this design | Level |
|---|---|---|---|
| Stale `target/debug/cpl-next` after `cargo build -p cpl-next` | 15 min | refused at start (landed, `cpl-next` only; other binaries in 3.2) | prevent |
| Stale reference interpreter in runner | ~30 min | runner freezes both from one build (landed) | prevent |
| Std read index silently copying (`r.len` prints stale 2) | hours | `lower` facts list the copy; once a `//# copies: 0` case exists, it fails | explain, then detect |
| 985 false errors from coarse liveness | ~1 h of `eprintln!` | `--diff` groups them; `--log own=debug@f` recomputes `f` and its in-stage dependencies | pinpoint |
| "818 rows worse" | manual grouping | `--diff` groups by origin and std site | pinpoint |
| 24 wrong accepts hidden behind the old checker | unknown | the oracle traps on those whose case input reaches the violation; count to be measured | detect (partial) |
| Flaky split rows | repeated reruns | rerun-alone shows the difference; the row stays failing until a flake row exists | pinpoint |
| Lambda sets read from debug text (7f8ac4252) | bug landed | text-decision rule (8) | prevent |
| Closure-set round cap (70fd9586e) | silent truncation | fixpoint completeness check (5.7) | detect |
| `--fix` unstable (953fd12ab, 064f3f650) | churn commits | generator law test | detect |
| Ledger hand-syncs (12 of 74 core fixes mention ledgers) | a commit per fix | pure files regenerate; measured ones come from CI; judgement rows stay manual | prevent (partial) |
| Stale CI filter (fa6f4dd11) | CI-only failure | CI matrix generated from checks and suites | prevent |
| Arch violations found at commit | late rework | arch runs in `xtask check` | fast |
| Wrong E0302 from unknown rule | grep for message | `--log diag` origin (landed) | pinpoint |

Gaps: performance regressions (left to `loopbench`), spec mistakes (review and cases only),
and ownership violations on paths no case executes (the generator narrows this, never closes it).

## 10. Versioning and failure behaviour

- Schemas `cpl-id/1`, `cpl-log/1`, `cpl-facts/1`, `cpl-result/1`: fields may be added; any
  removal or meaning change bumps the major; readers reject an unknown major with a message.
- A tool that can't establish identity (no git, unknown root) says so in the identity line and
  never silently reuses caches.
- Logging and facts are compiled into release builds (off by default, one branch each), so a
  user's bug report can include `--log-json`.

## 11. Build order

Already landed: stale-binary refusal + `xtask run` (`cpl-next` only), run identity, diagnostic
origins.
1. Guardrail base (1 day): purity as clippy lists at zero; CI matrix generated from checks;
   `loopbench` baseline rows for section 7; `Class:` trailer hook.
2. Identity (1 day): shared freshness crate for every binary; toolchain/profile/C++/env in
   identity; per-worktree target and locked frozen copies; `derived.toml` with pure-file
   regeneration, measured-file provenance and generator law tests; result cache keys.
3. Events (1 day): generated `Topic` enum, `Log` API, driver filters, `Db::forget`,
   deterministic cycle settling, `--stop-at`, equivalence tests.
4. Dumps (½ day): `xtask dump --after-all --diff`; wildcard-arm lint ratchet.
5. Triage (1 day): result rows with origin and time margin, `--diff` grouping, rerun-alone,
   flake ledger, result cache with rotating audit.
6. Facts (1 day, with p1.7): `Detail` levels on own and lower facts, `//# copies:`.
7. Oracles (2-3 days, p1.7 soundness): dynamic ownership oracle, generator, coverage grid,
   fixpoint completeness checks.
8. Reducer and bisect (1 day).
Each lands with its tests and guardrail checks, and its replay row is verified for real.

## 12. Adversarial review (e9b5c28c5) and resolution

A child session reviewed v2 against the code: 2 blockers, 11 major, 6 minor. All are folded in:
cache keys without `tree` (3.2); pure vs measured derived files (3.3); no hashes in committed
files (3.3); purity as clippy lists, check marked unbuilt (4.2); `Db::forget` over in-stage
dependencies and whole cycles (4.2); facts through the normal query only (4.4); flaky rows stay
failing (6); toolchain, profile, C++ and env in identity (3.1); per-worktree targets and locked
frozen copies (3.2); CI matrix from checks (8); deterministic cycle settling (4.2); budgets from
requirements with measured baselines (7); replay claims narrowed (9); paths cited; generated
topic enum, `fs::write` ban and random-filter equivalence test (4.2, 8); rotating cache audit
(3.2); `Class:` commit trailers (8); `--stop-at` single-threaded (4.1); wasm feature (8).
