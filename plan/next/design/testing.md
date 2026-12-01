# Design: test suites and dev loop

Status: design, derived blind (without reading the existing tests); section 7 compares it with
the inventory afterwards. Supersedes `plan/next/testing.md`.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `lang.spec-conformance`, `engine.agree`, `std.library-checker-speed`, `eng.status-only-improves`, `eng.comprehensive-suite`, `ci.cost-visible`.

## 1. Method

A test is a pair (input, oracle) aimed at a failure a user would hit. For every capability:

1. List how it fails for a contestant (wrong answer, missing answer, slow, crash, misleading).
2. Cross each failure with every **input source** (I1–I10) and every **oracle** (O1–O8) below.
3. Each cell becomes a suite, or gets a one-line reason it is not worth it. No blank cells.
4. Assign a tier from cost and determinism (section 5).

Inputs and oracles are shared infrastructure, built once and reused by every capability, so a
new capability gets corpus-wide coverage by writing an oracle, not a harness.

### Input sources

| Id | Input | Built from |
|---|---|---|
| I1 | Hand cases: one rule or behaviour per file, expectation in the header | `tests/cases/**` |
| I2 | Accepted corpus: programs known to be correct | ports, hill-climb problems, accepting conformance cases, std modules, doc examples |
| I3 | Positions: every token, identifier and expression of I2 | syntax tree of I2 |
| I4 | Prefixes: I2 cut at every token, as while typing forward | I3 |
| I5 | Mutants: I2 with one seeded mistake (deleted token, swapped arguments, off-by-one, wrong type, missing `mut`, use after move, garbage line) | mutation operators with a known expected effect |
| I6 | Edit scripts: typing replay, random edit and undo sequences | I2 + seed |
| I7 | Generated programs: random well-typed programs over the core and std | type-directed generator |
| I8 | Scale: 5,000-line files, n = 10^6 inputs, deep nesting | generators |
| I9 | Environment matrix: OS, g++/clang versions, judge profiles, editors, wasm | CI matrix |
| I10 | Program inputs: generated from the program's input model | stress generator |
| I11 | Environment perturbations: CRLF files, no network, no C++ compiler, low memory and stack limits, slow disk, non-ASCII paths | per-test environment |
| I12 | Normative tables: every registry the spec or docs publish (commands, diagnostic codes, JSON keys, settings, syntax forms, ops) | spec/, docs |

### Oracles

| Id | Oracle | Example |
|---|---|---|
| O1 | Exact expectation written in the case | `// expect: E0602 at 5:13` |
| O2 | Differential: two implementations of one fact agree | interp = engine = C++; incremental = fresh; CLI = LSP = wasm; debug = release; g++ = clang |
| O3 | Invariant that holds on every input | no panic; every expression has a type; every span lies in the file |
| O4 | Metamorphic / round trip | fmt is idempotent and keeps meaning; rename then rename back is identity |
| O5 | Ground truth carried by the corpus | the real next token; sample outputs; the seeded mistake's line |
| O6 | Ratcheted metric (only improves) | completion recall@1; cascade rate; emitted size |
| O7 | Deterministic cost counter | queries recomputed per keystroke; engine ops; emitted bytes; allocations |
| O8 | Wall clock | p95 latency, runtime vs C++. Nightly only, never blocking |
| O9 | Claims are true: whatever a tool asserts is executed and verified | a "did you mean x" compiles with x; a lint witness input really breaks the program; explain's copies match the emitted C++ |
| O10 | Table sync: a published table equals the implementation's registry | `spec/diagnostics.md` codes = compiler codes |

## 2. Capability grid

Each row: failure → input × oracle → suite (tier). Tiers: H hook, F focused, C blocking CI,
N nightly. `—` cells give the reason no test exists.

### 2.1 Front end: syntax, names, types

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Parser loses or reorders text | I2,I4,I5 × O4: print(parse(s)) == s byte for byte | C (sample F) | editor.incomplete-files, fmt.pure |
| Parser panics or hangs on junk | I5 + coverage-guided fuzz × O3 (no panic, linear time) | C 10 s budget, N fuzz | editor.incomplete-files |
| Broken file loses the rest of the tree | I5 × O3: every item after the broken one still has a declaration | C | editor.incomplete-files |
| Valid program rejected | I1 accept cases × O1; I2 × O3 (zero errors) | C | lang.spec-conformance |
| Invalid program accepted | I1 reject cases × O1; I5 with "must reject" operators × O3 | C | lang.spec-conformance |
| Wrong type inferred | I1 × O1 `// type at $1: ...`; I2 × O2 (type stable under alpha-renaming locals, item reorder) | C | lang.spec-conformance |
| Std is special-cased | — tested by guardrail G3 (no std name in compiler), not by cases | | lang.std-ordinary |
| User library weaker than std | I1: every role/impl/lint/doc std declares, also declared by a test library, × O2 (same result) | C | lang.user-libraries-equal, std.user-impls-honoured |

### 2.2 Diagnostics

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Cascade of errors for one mistake | I5 × O6: errors per seeded mistake, rate of >1 ratcheted (target <= 2%) | C | diag.one-per-cause |
| First error not on the broken line | I5 × O5 (mutation knows its line) × O6 ratchet (target >= 99.5%) | C | diag.first-on-broken-line |
| Diagnostic lacks code, span, rule or fix | every diagnostic emitted anywhere in the run × O3 (code registered, span in file, rule id exists in spec, fix applies and re-checks clean) | C | diag.names-place-rule-fix |
| Message unclear | I1 × O1 exact text for each code (one case per code) | C | diag.names-place-rule-fix |
| Fix is wrong | every structured fix × O4: apply, re-check, error gone and no new error; "safe" fixes keep run output | C | fix.engine |
| Suggestion names nothing real | every "did you mean" × O9 substitute and re-check | C | diag.names-place-rule-fix |
| Error points into std or library internals | every pub std fn called with wrong argument shapes (generated) × O3 span in user file | C | diag.names-place-rule-fix, lang.std-ordinary |
| Related place not shown | I1 × O1 label on the other declaration | C | diag.names-place-rule-fix |
| Habits from C++/Python give bad errors | I5 with "foreign habit" operators (`i++`, `for (;;)`, `len(x)`, `&&`) × O1 per habit: the error names the CPL spelling | C | diag.names-place-rule-fix |
| Code table drifts from spec | I12 × O10 diagnostic codes | H | diag.names-place-rule-fix |

### 2.3 Ownership

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Rule unimplemented | I1: per spec rule one accept and one reject case × O1; coverage check: every rule id has both | C | own.predictable |
| Error cites wrong or several rules | I1 reject × O1 (exactly one rule id) | C | own.predictable |
| Surprising copy or move | I2 × O7 hidden copies counted per program, ratchet | C | own.predictable, std.views-never-copy |

### 2.4 Middle end: lower, link, optimise

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Malformed IR | every program in every run × O3 stage verifier after each pass (always on in tests) | C | engine.agree |
| Optimisation changes meaning | I2,I7 × O2 opt on vs off | C | engine.agree, cpp.speed |
| Debug and release differ | I2,I7 × O2 | N | build.debug-release-agree |
| Optimisation missed | I1 `// ir: no bounds check in loop` × O1 on IR snapshot; I2 × O7 ops ratchet | C | cpp.speed |

### 2.5 Backends

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Backends disagree | I1,I2,I7,I10 × O2 interp = engine = C++ (bytes and first failed check) | C: interp+engine all; C++ on smoke + changed; N: all | engine.agree |
| Trap message in machine terms | I1 trap cases × O1 (line, check, locals named) | C | engine.trap-in-source-terms |
| Needs a C++ compiler | the C tier's engine suites run in a job with no compiler on PATH | C | engine.no-cxx-needed |
| Engine too slow | perf corpus × O7 ops (C), × O8 vs -O2 C++ (N) | C/N | engine.local-speed, cli.run-latency |
| Views copy in engine | I1 view cases × O7 allocation count | C | std.views-never-copy |
| Op semantics wrong at edges | generated matrix: every scalar op × edge and random operands × every place kind (local, field, element) × O2 against an independently written model of the op | C | engine.agree |
| Resource limit ignored | I11 × judge memory and stack limits × O1 (traps R0601 / limit error naming the case, never killed by the OS) | C | engine.agree, cli.multitest-interactive |
| Nondeterministic C++ | I2 × O2 emit twice, across thread counts and platforms, byte compare | C | cpp.deterministic |
| C++ not portable / UB | I2,I7 × I9 (g++ judge versions, clang, -Wall -Werror subset, ASan/UBSan) | N (one compiler on smoke in C) | cpp.portable |
| C++ too big | I2 × O6 emitted bytes, max per program and judge limit | C | cpp.size |
| Explain lies about the C++ | I2 × O9 explain's copies, storage and checks match the emitted C++ | C | cost.visible |
| Grader-style (IOI) build broken | I1 grader problems × O1 link against grader | C | cpp.portable |
| C++ too slow | perf corpus vs matched hand-written C++ × O8; × O7 instruction count (cachegrind) | N; C counts on 20 programs | cpp.speed |

### 2.6 Std

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Std does not check | every std module × O3 zero diagnostics | C | lang.std-ordinary |
| Stated cost false | per std fn with a cost, I8 n = 10^6 × O8 within limit on each engine; × O7 op count growth fits the stated bound at 3 sizes | O7 C, O8 N | std.stated-costs |
| Two ways to do one job | — design review; partly caught by doc generation listing duplicates | | std.one-vocabulary |
| Vocabulary misses a sequence shape | generated matrix: every vocabulary fn × every sequence shape × O3 (checks) and O2 (same answer as on List) | C | std.one-vocabulary |
| Std slow vs C++ | Library Checker set × O8 | N | std.library-checker-speed |

### 2.7 Incrementality and latency

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Stale answer after edit | I6 × O2 every query result after each edit = fresh database | C sample, N all | editor.same-answers |
| Edit recomputes too much | I6 × O7 queries re-executed per keystroke, ratchet per edit kind | C | editor.keystroke-latency |
| Slow check | 200-line file, corpus × O7 query/instruction counts (C), × O8 (N) | C/N | front.check-latency, front.corpus-latency, editor.keystroke-latency |
| Cancellation ignored | I6 with concurrent edits × O3 (old request returns cancelled before the new one starts) | C | editor.keystroke-latency |

### 2.8 Editor features (every feature gets hand cases, a corpus property and a broken-file variant)

| Feature | Hand cases (I1 × O1) | Corpus property | Broken files (I4,I5) | Tier |
|---|---|---|---|---|
| Diagnostics | expected codes at markers | I2: none; I5: see 2.2 | I4: no error after the cursor except "incomplete" | C |
| Hover | `// at $1: hover "List<Int>"` | I3 × O2: hover type = checker type at every expression; × O3 non-empty at every identifier | I4,I5 × O3 hover non-empty for names declared before the break | C sample, N all |
| Hover cost / declaration | `hover contains "O(n log n)"` | I3 × O2 hover cost = `cpl explain` | — | C |
| Completion | `complete contains sorted`, `complete excludes private` | I4 × O5: the real next identifier is offered; recall@1, @5 per context kind ratcheted | I4 is the broken-file variant by construction | C sample, N all |
| Completion relevance | ordering cases | I4 × O6 mean rank ratchet | — | C |
| Signature help | active parameter at each comma | I3 at every argument × O2 active param = checker's argument index | I4 inside unclosed call | C |
| Definition | target span at markers | I3 × O3 every resolvable name resolves; × O2 target = checker's resolution; into std files | I5 | C |
| References | full set at markers | I2 × O4 references(definition(x)) contains x for every use | — | C |
| Rename | edits at markers | I2 × O4 rename to fresh name: re-checks clean, run output same; rename back = identity | — | C sample |
| Inlay hints | expected hints | I3 × O2 hint type = checker type | — | C |
| Quick fixes | per diagnostic code with a fix | see 2.2 fix row | — | C |
| Semantic tokens | token kinds at markers | I2 × O3 tokens cover each name once, kinds match declaration kind | I4 | C |
| Formatting | see 2.10 | | | |
| Symbols / outline | expected tree | I2 × O3 every item appears once | I5 | C |
| Protocol | transcripts: init, open/change/close, cancel, UTF-16 positions, shutdown | I6 random sessions × O3 (no crash, every request answered) | | C |
| Same answers | — | I3 sample × O2 LSP = CLI `--json` = wasm for hover, diagnostics, definition | | C |
| Clients | — | I9: start Neovim, VS Code, JetBrains headless, open a file, assert highlighting, a diagnostic, a completion, format | | N |
| Highlighting grammars | — | I2 × O2 each generated editor grammar (TextMate, Vim, Emacs, tree-sitter) classifies tokens as the lexer does | | C |
| Editor settings | — | I12 × O10 each plugin exposes exactly the settings the spec lists | | H |
| Code lenses, commands, import, organize imports, type definition, implementations | one case each × O1 | I2 × O4 organize imports keeps meaning | | C |

Reqs: editor.features, editor.incomplete-files, editor.same-answers, editor.clients, cost.visible.

### 2.9 CLI and contest

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Command missing or wrong | per command, scripted session in a temp dir × O1 on stdout, files, exit code | C | cli.commands |
| JSON drifts | every `--json` output × O3 validates against one schema; schema snapshot reviewed | C | cli.json |
| Layout differs between commands | journey script: import → run → test → stress → submit on one dir × O3 (every command reads what the previous wrote) | C | cli.layout |
| Multitest / interactive broken | I1 problems of each kind through run/test/stress/submit × O1 | C | cli.multitest-interactive |
| Submit breaks against a judge | fake judge server × O1; real judges | C fake, N real (non-blocking) | cli.commands |
| Config ignored | per `cp.toml` key one case × O1; unknown key × O1 error | C | cli.config |
| Slow run | 200-line file on samples × O7 (C), O8 (N) | C/N | cli.run-latency |
| Command fails unhelpfully | per command each failure mode (missing file, bad flag, no network) × O1 says why and what to do | C | cli.commands |
| Environment breaks a command | I11 (CRLF, offline, no compiler, non-ASCII paths) × every command × O3 | C | cli.commands, engine.no-cxx-needed |
| Command table drifts | I12 × O10 `--help` = spec command table; `--json` keys = spec | H | cli.commands, cli.json |
| Crash leaves nothing to report | injected internal error × O3 a bug bundle is written, redacted | C | cli.commands |
| Install / self-update broken | fake release on disk × O1 install, update, pin | N | release.platforms |

### 2.10 Fmt, lint, fix

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Fmt changes meaning | I2,I5 × O4: same tree modulo trivia; same diagnostics; same run output | C | fmt.pure |
| Fmt not idempotent | I2,I5 × O4 fmt(fmt(s)) = fmt(s) | C | fmt.pure |
| Fmt differs across surfaces | I2 sample × O2 CLI = LSP = wasm | C | fmt.pure |
| Edit reformats untouched lines | I6 × O3 range format changes only the edited lines | C | fmt.pure |
| Lint false positive / negative | per lint before / after / near_miss records × O1 | C | lint.records |
| Lint noisy on real code | I2 × O6 lint hits on accepted corpus ratcheted down | C | lint.records |
| Library lint weaker | a test library declares a lint with `@lint` × O2 behaves as a built-in | C | lint.library-declared |
| Fix engines diverge | fix, lint fix, rename, codemod edits × O3 pass one edit validator | C | fix.engine |
| Lint misses its bug in real code | plant each lint's bug into I2 programs × O5 the lint fires at the planted line | C | lint.records |
| Lint claim false | lint witness inputs × O9 run the program on the witness, it fails | C | lint.records |
| Lint/fmt slow the editor | I2 × O7 lint+fmt cost relative to check | C | editor.keystroke-latency |
| Docs code blocks unformatted | every doc code block × O4 fmt is identity | C | fmt.pure, docs.generated |

### 2.11 Stress, trace, debug

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Stress misses a bug | planted-bug programs (wrong vs brute) × O5 stress finds a counterexample in budget | C | debug.wrong-answer-loop |
| Shrink not minimal | planted bugs × O6 shrunk input size ratchet | C | debug.wrong-answer-loop |
| Generated input invalid | I10 × O2 the program's own reader accepts every generated input | C | debug.input-model |
| Real-number or multitest answers misjudged | I1 checker cases × O1 | C | cli.multitest-interactive |
| WA loop broken | the seven-step walkthrough as one script × O1 per step | C | debug.wrong-answer-loop |
| Trace wrong or incomplete | I1 × O1 trace snapshot; I2 × O2 replaying trace reproduces output | C | debug.trace |
| Replay too costly | perf corpus × O7 ops traced / untraced (C), O8 (N) | C/N | debug.replay-overhead |
| DAP broken | DAP transcripts × O1 | C | debug.trace |

### 2.12 Docs, wasm, site, release

| Failure | Test | Tier | Reqs |
|---|---|---|---|
| Doc example wrong | every example in handbook, spec, std docs is an I1 case | C | docs.generated |
| Docs out of date | generated docs × O2 regenerated = committed | C | docs.generated |
| Chapter missing | — review; requirements check lists the chapter files | | docs.chapters |
| Stage impure | G2 guardrail; I2 sample × O2 native = wasm answers | C | site.wasm-pure |
| Wasm too big | build × O6 gzipped size ratchet | C | site.wasm-size |
| Playground broken | headless browser script: check, run, trace, stress, C++, reload keeps work, share link | N | site.playground |
| Trace viewer broken | each demo trace page in a headless browser × O3 renders, no console error | N | debug.trace |
| Not reproducible | build twice in different dirs × O2 byte compare; old pinned solution rebuild | N | release.reproducible |
| Platform broken | I9 build and C tier on Linux/macOS/Windows | N | release.platforms |
| Friend cannot finish | agent with only website and docs runs the 7 acceptance steps | N (weekly) | accept.friend-run |

### 2.13 Engineering guardrails (all hook or C; each runs in under 2 s)

| Id | Check | Reqs |
|---|---|---|
| G1 | Crate edges equal the contracts table | eng.contracts-enforced, eng.guardrails |
| G2 | Compiler crates use no fs, env, clock, threads | site.wasm-pure |
| G3 | No std name in compiler crates | lang.std-ordinary |
| G4 | File and function size caps; public surface snapshot per crate | eng.guardrails |
| G5 | Ratchet files (status, metrics, allowlists, caps) only improve vs merge base | eng.ratchets-only-tighten, eng.status-only-improves |
| G6 | Every test, script, workflow and case is reached by a declared suite; warnings are errors | eng.no-dead-weight |
| G7 | Every requirement has a check, the check is a declared suite, the suite ran | eng.requirements-checked, eng.comprehensive-suite |
| G8 | `AGENTS.md` under 150 lines, each rule names its check | eng.rules-short |
| G9 | No second implementation: duplicate-symbol and shim patterns (e.g. two crates exporting the same fact) | eng.one-owner |
| G10 | Suite budgets: a suite over budget fails C and names its slowest tests | ci.cost-visible, ci.blocking-time |

Process requirements (`eng.single-owner-process`, `eng.plan-executable`) are checked by `xtask
req` and `xtask exit`, not by tests.

### 2.14 Testing the tests

| Failure | Test | Tier |
|---|---|---|
| A suite passes while the compiler is broken | mutation testing of compiler crates (cargo-mutants on changed functions), surviving-mutant count ratcheted | N |
| A case expectation is vacuous | each I1 case header must constrain something (accept cases assert output or type; reject cases assert code and line) | C (lint on case headers) |
| A requirement's check does not test it | — review at design time; G7 only proves existence | |
| A syntax form never reaches a tool | I12 every syntax form × every tool suite × O3 the form occurs in at least one case of each tool | C |
| The runner itself misreports | runner self-tests: a hanging case times out, an OOM case is named, a stale status row fails, a mid-run rebuild cannot change verdicts | C |

## 3. Shared infrastructure

- **`corpus`** (one crate, test-only): loads I2 with provenance; yields I3 positions, I4
  prefixes, I5 mutants (each with its expected effect), I6 edit scripts; deterministic
  sampling by hash of (path, seed) so C runs a fixed slice and N runs everything.
- **`cases` runner**: one runner for I1 across every kind (conformance, diagnostics, editor
  cursor cases, lint records, fmt, doc examples, trace, CLI scripts). Header directives are one
  grammar; each directive is an oracle registered by the component that owns it. Runs through
  `api` only, one long-lived process, parallel, stage-limited (a check-only case never builds
  C++).
- **Oracle library**: O2 differential helpers (interp/engine/C++, incremental/fresh,
  native/wasm, CLI/LSP); O3 invariant checkers (span validity, type completeness, diagnostic
  shape); O7 counters exposed by `api` behind a test feature.
- **Status and metrics files**: `tests/status.tsv` (one row per case: verdict per stage) and
  `tests/metrics.toml` (O6 numbers with direction). Both generated, sorted, ratcheted by G5.
- **`tests/suites.toml`**: id, component, tier, budget, requirement ids, command. CI, `xtask
  check` and G6/G7/G10 all read it.

## 4. Where tests live

- Unit tests next to code, for pure functions with small inputs; each compiler crate has its
  own (the checker cannot rely on end-to-end cases only).
- Property suites (I2–I8) in separate test targets per component, never in the unit target, so
  `cargo test -p X --lib` stays fast.
- Cases as data under `tests/cases/<kind>/`.

## 5. Tiers and budgets

| Tier | Trigger | Budget | Content |
|---|---|---|---|
| H | commit | < 10 s | rustfmt on staged, secret scan, G1–G6, G8 |
| F | `xtask check` | < 60 s | changed crates' unit tests, affected cases (by component), 1% corpus sample of changed component's properties |
| C | every push, blocks | < 10 min on 4 shards | all unit tests, all cases (C++ only on smoke + changed), 10% corpus sample of every property, O7 counters, G1–G10 |
| N | nightly, never blocks | < 2 h | full corpus properties, full C++ with g++/clang/ASan/UBSan, fuzzers, mutation testing, O8 benchmarks, platforms, editor clients, playground, real judges |

Rules: no retries; no wall clock in H/F/C; a test above its tier budget fails and is moved or
made cheaper; N failures open a todo entry, they do not block.

## 6. Alternatives rejected

- **Broad snapshot tests of diagnostics or IR**: they ratify whatever the code does today.
  Exact expectations are written per case instead; IR snapshots only where a case asserts an
  optimisation.
- **Separate harness per tool**: the reason today's suites differ in format and cost. One runner
  plus registered oracles.
- **Running C++ on every case in CI**: the dominant cost (28.5 s for one large ASan build). O2
  between interpreter and engine catches most semantic bugs; C++ runs on a smoke set and
  changed cases in C, all in N.
- **Wall-clock budgets in blocking tests**: flaky by construction; replaced by O7 counters.
- **Retrying flaky tests**: hides real nondeterminism, which is itself a bug for
  `cpp.deterministic` and incrementality.

## 7. Comparison with the existing tests

Done after sections 1–6 were written, against `plan/next/research/test-inventory.tsv` (3,553
tests in 388 files).

### 7.1 The blind grid missed these (now added above)

| Missed | Existing test that had it | Why the method missed it | Method fix |
|---|---|---|---|
| Tool claims verified by running them | `suggestions.rs`, `lint_witnesses.rs`, `explain_accuracy.rs` | no oracle for "a tool's statement is true" | oracle O9 |
| Spec tables equal implementation registries | `catalogue.rs`, `spec_sync.rs`, `json_contract.rs`, `editor_settings.rs` | published tables were not an input | input I12, oracle O10 |
| Environment perturbations | `crlf.rs`, `offline.rs`, `interp_memory.rs`, `run_stack.rs`, `memory_limit.rs` | environment only as a platform matrix | input I11 |
| Every syntax form reaches every tool | `tool_matrix.rs` | no meta-coverage row | 2.14 row |
| Errors never point into std | `std_spans.rs` | failure list for diagnostics was user-file only | 2.2 row |
| Foreign-language habits | `newcomer.rs` | mutation operators were generic | habit operators in I5 |
| Op × place matrix against an independent model | `overflow_matrix.rs`, `cpl-next-interp/tests/model.rs` | backends treated as whole programs only | 2.5 row |
| Lint planted into real code, lint speed | `plant_tests.rs`, `speed_tests.rs` | lint failures listed per record only | 2.10 rows |
| Editor grammars, lenses, import, organize imports | `highlight_agrees.rs`, lsp `lenses`, `import.rs`, `imports.rs` | feature list taken from `editor.features` only, not the spec | features enumerated from `spec/tools/lsp.md` in the LSP design |
| CLI failure UX, crash bundles, install/update | `failures.rs`, `report.rs`, `toolchain.rs` | commands' failure paths not enumerated | 2.9 rows |
| Runner robustness | conform `timeout.rs`, `pinned_run.rs`, `stale_record.rs` | the harness was not treated as a component | 2.14 row |

### 7.2 The grid has, the existing tests lack

- Hover type equals the checker's type (existing: hover non-empty only).
- Completion rank ratchet, signature help and inlay hints over the corpus.
- Deterministic cost counters instead of wall-clock asserts; cancellation; recomputation per edit.
- Opt on/off and debug/release differentials over the corpus (existing: `effect_fuzz` on generated programs only).
- Std vocabulary × sequence shape matrix; stated costs checked at three sizes; view allocation counts.
- A job with no C++ compiler; emitted-size ratchet against the judge limit.
- Mutation testing of the compiler; vacuous case headers rejected.
- Every suite declared with a budget; requirement → suite → ran (G7, G10).
- Playground and friend-run acceptance as scripted runs.

### 7.3 Disposition of existing tests

Decided per file in `gap.md` (stage 5): a test is kept and retargeted through `api` when its
oracle appears in section 2; dropped when it tests old-pipeline internals (`vm_fallbacks`,
`facade_agreement`, `v02_snapshot_coverage`, `silent_unknowns`, the old crates' unit tests).

Later comparison with `v2/12-reorder.md` R6 (a blessable snapshot tier: `.ir`/`.own`/`.cpp`/
`.diag` beside each case, `UPDATE=1`): kept rejected as a broad tier, because blessing ratifies
whatever the code does. Adopted narrowly: pass-local IR cases (IR design section 6) whose
expected text is written by hand for the rule under test, and C++ byte-size ratchets.

Journey finding F10.1: a nightly suite builds the corpus pinned at each release tag with the
new compiler and runs it (I2 × O5), so an upgrade that breaks an old solution is caught.

Objection finding (validation/objections.md, diagnostics 1): a seeded two-mistake suite: two
independent mistakes in one file must give exactly two errors (I5 × O1), so cause keys never
hide a real error.
