# Debugging tools: requirements, prior art, design

Steps 2–5 of the process; evidence and bug classes (A–H, episodes E1–E21) are in
`evidence.md`. Status: proposal for Ryan's review; nothing here is built except T0.1.

## 0. Scope and method

The goal is cheap bugs, not only debugging tools (Ryan, 2026-12-01). In its broadest form:
**every signal the development loop gives (a test result, a diagnostic, a count, a log, a
review, a status report to Ryan) must be true, complete, fast and pinpointed.** A bug is
expensive exactly when some signal fails one of these:

| Property | Fails as | Examples |
|---|---|---|
| True | the signal is wrong | stale binary or generated file; flaky row; blessed baseline; fallback that hides an error; case passing for the wrong reason; a report quoting an old run |
| Complete | no signal at all | wrong accept; silent copy; a pass skipping IR variants; a rule with no case; an untested path |
| Fast | the signal comes late | 5-min focused run; arch errors only at commit; C++ only in CI |
| Pinpointed | the signal is vague | "818 rows worse"; an error not naming its checker rule; a crash without a reduced program |

The search covers every signal source: the compiler (diagnostics, IR, outputs), the case
runner and status ledger, CI, hooks and arch checks, generated docs, and Devin's own reports.
For each source and property, in order of preference:

1. **Prevent:** make the failure unrepresentable (identity on every artifact; one front door
   that builds before it runs; lowering may only copy what the program wrote; exhaustive
   matches over IR variants).
2. **Detect:** a mechanical check catches it at once (IR verifier, dynamic ownership oracle,
   copy counts in cases, rerun-alone triage, arch rules).
3. **Explain:** a tool gets from symptom to root cause in one or two commands (events and
   `--log`, diagnostic origins, facts, per-fn stage view, reducer).

The search does not end with this doc. `evidence.md` is a living log: every bug fixed adds a
row (what happened, failed property, how found, cost, what would have prevented it). A
recurring failure gets a guardrail at the highest level that applies, and the list here grows.

## 1. Requirements

Per class, the question that must be answerable, and how fast.

| Class | Question | Requirement |
|---|---|---|
| A stale artifact | "Is this result from the code I think?" | Prevent. R1: no result can come from a mismatched build, generated file, cache or config without a refusal; every reported number names its build. |
| B wrong verdict | "Which rule fired, on what state?" | Explain. R2: for one file and one stage, show the stage's decisions and the compiler source line of every diagnostic, without editing the compiler; under 5 s. |
| C wrong accept | "What unsound program does the checker accept?" | Detect. R3: an oracle independent of the checker flags accepted programs that alias or use-after-move at run time; generated programs feed it. |
| D silent wrong output | "Did the program do work it didn't write?" | Prevent + detect. R4: copies, clones, moves and drops per site are countable and asserted by cases. |
| E crash / invariant | "What is the smallest program, and where?" | Detect + explain. R5: a panic or verifier failure prints the stage, fn and IR around it; a reducer shrinks a failing case automatically. |
| F at scale | "How many causes behind these 800 rows?" | R6: any status diff groups rows by (code, emitting rule, std site) with counts and one example each. |
| G nondeterminism | "Is this regression real?" | R7: the runner reruns suspicious rows alone before reporting them. |
| all | — | R8: stage purity stays (no IO/env/global state in stages); tools cost nothing when off; every tool has a test and is reachable through `xtask` or the binary's flags. |

## 2. Prior art

- **rustc:** `tracing` with `RUSTC_LOG=rustc_borrowck=debug`, `#[instrument]` spans;
  `-Z track-diagnostics` prints the compiler line that emitted each error; `-Z dump-mir=f` per
  pass; `-Z nll-facts` dumps borrowck's input facts, which Polonius checks independently;
  `-Z treat-err-as-bug` panics at the Nth error for a backtrace. Note: under the query system a
  cached query emits no logs, so tracing a query means forcing it.
- **Go:** `GOSSAFUNC=f` writes one HTML page with f after every SSA pass, side by side.
- **GHC:** `-ddump-tc-trace`, `-ddump-simpl`, one flag per pass, to files with `-ddump-to-file`.
- **LLVM:** `-debug-only=<pass>`, `-print-after-all`, `opt-bisect-limit` to bisect passes;
  `llvm-reduce` / C-Reduce / creduce for test reduction.
- **Miri:** an interpreter that checks Rust's aliasing model (Stacked/Tree Borrows) at run
  time; it is how Rust finds unsoundness in accepted code. Our reference interpreter can play
  the same role (R3).
- **Csmith / YARPGen:** random program generators for differential testing.
- **Bazel/Nix:** content-addressed artifacts; an output is named by the hash of its inputs, so
  staleness is unrepresentable (R1).

## 3. Functionality

T0 identity (class A)
- T0.1 `target/<profile>/cpl-next` refuses when stale; `cargo xtask run ARGS`. Built (1d1ff7029).
- T0.2 Every artifact carries an identity = hash(sources it reads, config that changes it):
  binaries, generated files (`status.tsv`, `std-unchecked.tsv`, baselines), cached case
  results, frozen copies. Consumers refuse a mismatch; `xtask` regenerates.
- T0.3 Every report (runner summary, `--std-modules`, xtask output) prints its identity and
  config (`CPL_NEXT_FRONT`, flags), and `git describe --dirty`.
- T0.4 A test per artifact kind that a mismatched one is refused (`suite.declared` style check
  that every artifact kind has one).

T1 seeing decisions (classes B, E)
- T1.1 Events: stages emit structured events (topic, fn, site, fields) to an explicit sink.
- T1.2 `--log TOPIC[=level],..` on `cpl-next`/`cpl-harness`, text or `--log-json`; `xtask cases
  X --log own` attaches the log to one case's report.
- T1.3 Track diagnostics: each diagnostic records the compiler file:line and rule that made it
  (`#[track_caller]` on the diagnostic constructors); shown under `--log diag`.
- T1.4 Facts: `own::check` returns per-statement facts (live lends and their sources, each
  argument's mode, moves) as data; `--dump-own` prints them; unit tests assert on them.
- T1.5 Per-fn stage view: `cpl-next FILE --fn NAME --stages html` writes one page with the fn
  after each stage (GOSSAFUNC), temporaries labelled with their origin.
- T1.6 Panics and verifier failures print stage, fn and the IR around the site.

T2 oracles (classes C, D)
- T2.1 Dynamic ownership oracle in the reference interpreter: every lend records its source
  place and liveness; a write to a lent source, a use after move, or a read of a dropped value
  traps with a distinct verdict (`oracle-alias`). A case the checker accepts that traps there
  is a wrong accept, reported by the runner.
- T2.2 Program generator for ownership: enumerates the rule × kind × context grid and random
  compositions (closures, generators, holders, loops); each program runs checker + oracle;
  disagreements are minimised (T3.1) and saved as cases.
- T2.3 Copy accounting: lowering counts copies/clones/moves/drops per site; `// copies:` in
  cases asserts them; `--log own.lower` lists them.

T3 triage (classes E, F, G)
- T3.1 `xtask reduce CASE --keep VERDICT`: delta-debugging over statements, expressions and std
  items until the verdict changes; output is a new case.
- T3.2 `xtask cases` groups worse rows by (code, emitting rule from T1.3, std site) with counts
  and one example; `--group` on any status diff.
- T3.3 The runner reruns timeouts and splits alone before reporting them (R7).
- T3.4 Focused runs under 1 min: results cached by (case hash, build identity, std hash);
  check-only cases skip execution.

## 4. Design

- **Sink, not globals.** Purity forbids a global dispatcher (`tracing`'s default). Stages take
  `&dyn Sink` (in `cpl-next-base`), with `Sink::on(topic) -> bool` checked before building an
  event, so off costs one branch. Events are plain data (`Event { topic, level, fn, site,
  fields: Vec<(&'static str, String)> }`). The driver owns the sink: it filters, formats text
  or JSON, and can adapt to `tracing` for the LSP later. Rule: stages may write to a sink,
  never read it; an arch check enforces that sink calls never feed a value back.
- **Queries and caching.** A cached answer emits nothing. `--log` marks the logged topics'
  queries as forced for that run (the driver's db already keys by input; logging runs bypass
  the cache for them). The same applies to the LSP.
- **Diagnostics carry origin.** `Msg` gets `origin: &'static Location` filled by
  `#[track_caller]` constructors; printing it is driver policy. Cheap, always on.
- **Facts are outputs.** `own::check` returns `(errors, facts)` where facts are built only
  when asked (a flag in the query key), so default runs pay nothing.
- **Identity everywhere.** `cpl_cases::build_id` becomes the one identity function; generated
  files get a header line `# built-from: <id> config: <..>`; `xtask` checks headers.
- **Oracle stays independent.** The dynamic oracle lives in `cpl-next-interp` and reads only
  IR semantics (places, lends, moves as lowered), never `own::check`'s facts, so it can catch
  the checker.

## 5. Validation: replaying past episodes

| Episode | Before | With the tools |
|---|---|---|
| E1 stale binary | ~10 probes, 15 min | refusal on first run (T0.1) |
| E2 stale oracle | 1.5 h, wrong reports | refusal (built) + identity in every report (T0.3) |
| E4/E5 other-worktree binary | `strings`, CI | refusal: identity names checkout (T0.2) |
| E7 view arg skipped | dump-ir, read code, 20 min | `--log own.args` shows `view s` taken as read for an owning param; or T2.1 traps on it |
| E8 generator target | IR by hand, 30 min | `--dump-own` facts show `xs` not lent at the push |
| E9 closure holes | adversarial thought, hours | T2.2 generates the callback-pushes-while-iterating shape; T2.1 traps |
| E10 985 rejects | 2 h triage | T3.2: a handful of groups with an example each |
| E13/E14 wrong E0608 | IR dump, 15–30 min | T1.3 names the rule line; T1.5 shows the temp's origin |
| E16 silent copy | latent for weeks | T2.3 counts the copy; T2.1 sees stale read is not aliasing, but the copy count fails the case |
| E17 crashes | open | T1.6 context + T3.1 reduced case |
| E20 splits | 1 h | T3.3 |
| E21 std at scale | days | T3.2 groups + T1.3 |

Every episode drops to one or two commands except E16, which needs copy assertions written in
cases; that is a coverage job, recorded in p1.7's grid.

## 6. Order

1. T0.2–T0.4 identity everywhere (half a day).
2. T1.1–T1.3 sink, `--log`, track diagnostics; T1.4 own facts (a day).
3. T3.2–T3.3 grouping and rerun-alone (half a day).
4. T2.1 dynamic oracle, then T2.2 generator, inside p1.7's soundness step (2–3 days).
5. T3.1 reducer, T1.5 stage HTML, T1.6, T3.4 (later, by measured need).
