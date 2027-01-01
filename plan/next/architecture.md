# Architecture and tooling, from scratch

Draft, 2026-11-30 (Devin). Derived from [requirements.md](requirements.md)
first, then compared with the code and `handbook/design/v2/`. Where the
answer matches today's code, that is because the requirement forces it, not
because the code exists; the comparison is at the end.

## The shape in one picture

```text
           tools (thin)                     dev tooling
  cli  lsp  dap  stress  fmt  lint  doc  wasm      xtask (one binary)
    \    \    |     |     |    |    /    /
     \----------- cpl-api (one crate) ----/         the only door into
                     |                              the compiler
                  driver  (query wiring, snapshot, cancellation)
                     |
   syntax -> items -> check -> lower -> own.check -> link -> own.lower -> interp
                                                                  \-> opt -> engine | cpp
        \______ base, ty, ops (shared vocabulary), db (memo engine) ______/
                     |
             std (data: module texts)   diag (registry of codes)
```

Four kinds of crate, and an agent can tell which it is in from the path:

1. **Compiler** (`compiler/*`): pure functions. No fs, env, clock, threads,
   process or network; enforced by a purity check, so every answer is the
   same on Linux, Windows and wasm (R16, R19).
2. **Driver** (`compiler/driver`): the only place that defines queries. Each
   query is a few lines calling a pure layer function; layer crates never
   see the database. This is what makes "one owner per fact" checkable: a
   fact is owned by the one query that computes it.
3. **API** (`api`): sessions, files, edits, cancellation, run control and the
   stable result types (diagnostics with fixes, facts with provenance, the
   input model, execution events, C++ artifact). Every tool and every test
   that is not a unit test goes through it. JSON is a serialisation of these
   types, generated, never hand-built per tool.
4. **Tools** (`tools/*`): CLI, LSP, DAP, stress, fmt, lint, doc, wasm,
   judge. They depend on `api` (and fmt on `syntax`), nothing else in the
   compiler. A tool that wants a fact the API lacks adds it to the API,
   which makes the compiler compute it once for everyone.

## The compiler pipeline

Each stage has one job and one output type; later stages never re-derive an
earlier stage's facts.

- **syntax**: lossless tree with trivia and error recovery (completion and
  fmt on broken files, R10, R19). Item boundaries are found without a full
  parse, so an edit re-parses one item.
- **items**: names, modules, `use`, declarations, signatures, impls, roles
  (`@alt`, `@check`, `@interactor`, `@gen`, `@lint`). Keyed by stable item
  ids, so an edit inside a body changes no signature-level answer.
- **check**: types, traits, domains and ranges per body, against signatures
  only; error poisoning (one error per root cause); produces the typed body
  and facts (proved/estimated ranges, costs) with provenance.
- **own**: two halves in one crate. `own::check(item)` decides legality on generic IR
  against callee signatures (lend, move, keep; errors cite one rule, R9);
  `own::lower(instance)` after link makes copies, drops and pointer slots explicit and
  never rejects. The normative stage table is `design/ir.md` section 2a.
- **lower** → generic IR; **link** → whole-program monomorphic IR;
  **opt** → canonical IR (layout, check removal, widths, inlining, copy elision).
  Semantics stop at `own.lower`: `opt` may make a program faster, never change what
  compiles or prints (decision 767). One IR
  type with staged invariants checked by a verifier between stages.
- **interp** (reference: simplest meaning, runs `own.lower` output unoptimized), **engine** (fast local runs and
  traces), **cpp** (one C++17 file per judge profile). Siblings: they share
  the IR and nothing else, and agreement among them is the core test (R4).

Std is an ordinary library: module texts are a snapshot input, and anything
std needs from the compiler is an entry in the intrinsic table (`ops`), never
a name match in a stage (R1). User libraries get the same path (R22).

## Contracts

One row per contract: the facts it owns (nobody else computes them), what it
reads and returns, and what it may depend on. `cargo xtask req` checks that
every requirement's `component` names a row here. Target names; today's crate in
brackets where it differs.

| Contract | Owns | Reads -> returns | May use |
|---|---|---|---|
| `persist` | the library-artifact codec: `Encode`/`Decode`, `persist!`, the artifact file | values <-> bytes | - |
| `base` | ids, spans, build profiles | - | diag, persist |
| `ty` | the type vocabulary | - | base, persist |
| `ops` | the intrinsic table: every primitive's id, signature, cost, engine and C++ form [cpl-rt] | - | base, ty, persist |
| `db` | memoised queries, revisions, early cutoff, cancellation | - | base |
| `syntax` | lossless tree, trivia, error recovery, item boundaries | text -> tree | base |
| `items` | names, modules, `use`, signatures, impls, roles, library declarations [cpl-items] | trees -> declarations | base, ty, ops, syntax, persist |
| `check` | types, traits, domains, ranges, facts with provenance, the input model, one error per cause | declarations, body -> typed body | items and below |
| `own` | ownership: legality per generic item, explicit copies/drops per instance | generic IR + signatures -> errors, facts; instance IR -> owned IR | items, ir |
| `ir` | the IR and its per-stage verifier | - | base, ty, ops |
| `lower` | typed body -> generic IR; checks as nodes with a kind | typed body -> IR | check, ir |
| `link` | whole-program monomorphic IR | IR units -> program | ir |
| `opt` | layout, widths, check removal, inlining, copy elision | program -> canonical IR | ir |
| `interp` | the reference meaning | owned IR, input -> output, trap | ir |
| `engine` | fast local runs, traces, replay, the execution-event model | IR, input -> output, events | ir |
| `cpp` | one C++17 file per judge profile | canonical IR, profile -> text | ir |
| `driver` | every query definition and snapshot input (std, libraries, config) [cpl-driver] | snapshot -> answers | compiler contracts, db, std, config, persist |
| `ide` | editor analysis: cursor syntax, outline, folds, completion, signature help, highlighting [cpl-ide] | trees, answers -> editor facts | driver, diag |
| `api` | sessions, edits, result types, JSON shapes, the edit engine, run-many/compare and recording (in-process, shared by CLI, LSP, wasm) [cpl-facade, cpl-contract] | requests -> answers | driver, ide, diag, json, fmt, judge, build-id |
| `diag` | the diagnostic vocabulary every stage names: codes, messages, habits, spans, fixes and the JSON record; rendering is `api`'s, doc text `ide`'s | - | json, persist |
| `std` | std module texts as data | - | - |
| `build-id` | the compiler build's identity, BUILD_ID, which hosts pass to the driver as data (design/std-artifact.md 8) [cpl-build-id] | checkout, toolchain, profile -> id | - |
| `config` | `cp.toml` schema and reading | - | - |
| `judge` | judge profiles | - | config, env |
| `json` | JSON values and deterministic writing | - | - |
| `env` | every `CPL_*` environment variable a host reads, and the home folder | - | - |
| `wait` | every blocking wait of a host: a child's exit, a file change, a rate limit | - | - |
| `cli` | the `cpl` binary: command line, file layout, exit codes | args -> api calls | api, tools, build-id |
| `lsp` | the language server for every editor and the browser | LSP -> api calls | api, json, build-id |
| `contest` | `d.cp` + `d.tests/` layout, test, watch, bench, fetch, Competitive Companion | files -> api calls | api, judge |
| `stress` | generation, comparison, shrinking, saved cases | api program, input model -> cases | api |
| `fmt` | the one style, and its `[fmt]` table | tree -> text | syntax, config |
| `lint` | lint catalogue, levels, library-declared lints, records | api facts -> findings | api |
| `doc` | generated references (std, spec, errors, lints) | api -> pages | api |
| `wasm` | the browser build of the language server | - | lsp |
| `site` | website and playground [web/] | - | wasm |
| `cases` | the case format, runner and one status file; conformance, regression and port cases [cpl-cases, cpl-cases-bin] | cases -> statuses | cli, api, build-id, judge, env, wait |
| `bench` | latency, engine speed, C++ speed, size and memory benchmarks | - | api |
| `xtask` | repository checks: arch, purity, size, std names, requirements, exits | repo -> verdict | none |
| `ci` | the blocking and nightly runs, platforms, releases | - | xtask |

## Tooling: one loop, one harness, one status file

**One case format, one runner.** A case is a `.cp` file with a header
(input, expected output or error code, flags). Spec conformance, regression
programs and corpus ports are all cases, in three directories. One runner
(`cargo xtask cases`) runs any subset through `api` and compares against the
header.

**One status file.** `tests/status.tsv` maps every case to `pass`, `wrong
<why>` or `refused <feature>`. It replaces passing/wrong/masked/smoke/
refused/error-typed/hidden lists. The runner prints only cases whose status
changed; `--bless` rewrites the file; CI fails when the file disagrees with
a run, and a review sees regressions as diff lines.

**Tiers, by cost:**

- *Hot loop* (seconds, every edit): `cargo xtask test <crate>` and
  `cargo xtask cases <case-prefix>` build once, run the touched crate's unit tests and the matching cases
  front-end only (no C++). Target: under 30 s warm.
- *Hook* (under 5 s): rustfmt on staged files and `xtask arch`.
- *CI blocking* (under 10 min wall, sharded): clippy, all unit tests, every
  case on all three engines with C++ under sanitizers, cached by content
  hash so unchanged cases skip the C++ compile.
- *Nightly*: perf against `orig.cpp`, corpus at full size, wasm size, LSP
  latency, site.

Everything else (lane queues, signoffs, debt ratchets, end-state scripts,
the 13 workflows) goes, unless it enforces one of the requirements; what
survives is an `xtask` subcommand, so there is one place to look.

## Guardrails an agent cannot get around

Mechanical, each under a second, run in the hook and CI:

1. **Dependency edges** (`arch.toml`): each crate lists what it may use;
   tools may use only `api`.
2. **Purity by construction**: clippy `disallowed_types`/`disallowed_methods` in every
   compiler crate (fs, env, process, thread, clocks, `HashMap` with `RandomState`,
   `thread_local!`, mutable statics, print macros) plus a dependency allowlist; every query
   runs twice with different hasher seeds and on wasm32 and must agree.
3. **No std names in stages**, tested by behaviour: a mechanical rename of every std module
   and item leaves conformance results identical; std needs go through `ops`.
4. **Size caps**: file ≤ 800 lines, function ≤ 80, blocking; crate line budgets are
   nightly signals paired with requirement coverage (G8), so features cannot vanish to meet them.
5. **Public surface**: a per-crate public-surface snapshot; a diff needs a `log.md` decision id.
6. **Status only improves**: a worse row fails CI unless it has an entry in the one debt
   ledger `tests/debt.toml` (case, reason, expiry); the ledger's length is itself a ratchet.
   For a row that passed before, `Unbuilt` is worse than any wrong answer.
6a. **One home for numbers**: only `requirements.toml` states a target; design docs cite the
   requirement id (checked by `tools/design_grid.py`).
7. **Every diagnostic code has a case**, and every case header names a code
   that exists (the diag registry is the source).
8. **One architecture doc**: this file becomes `handbook/design/architecture.md`;
   `design/next/`, `design/v2/` and the step-by-step plans are archived, so
   no agent reads two competing designs.

## The year architecture (2026-12-28)

The shape above stands; no rewrite. What the migration still owes, in order, and what the
tooling built on it needs (Ryan, 2026-12-28):

1. **Checker error type and solver** (K3-K5, `design/check.md`): every `Ty::Error` carries
   its `Cause`; one `Solver` with an undo log, transactions and interned types; no cells in
   `cpl-check`; files under the size caps.
2. **Driver is query wiring only.** Editor analysis (cursor, names, completion, hover,
   signatures, rename, outline, docs, highlight) moves out of the driver and `cpl-api` into
   one `ide` crate between them; tools still see only `cpl-api`.
3. **`cpl-diag` is vocabulary**: codes and message data every stage may name; rendering lives
   in `cpl-api`.
4. **Executors have fixed roles.** `interp` is the reference: the oracle the other two are
   compared against, and the tracer and debugger; users never get it from `cpl run`.
   `engine` runs `cpl run`, test, stress and the playground and covers the whole language: a
   form it cannot run is a failure the suite reports, never a silent fall back to `interp`.
   `cpp` is the submission.
5. **Foundation the tools need**, each owned by one layer:
   - incrementality per function body, so an edit re-checks what it touched (K6-K8);
   - a contest model in `cpl-api` as data (problem, samples, multitest, interactive,
     checker, limits, verdicts), so cli, test, stress, judge and lsp share it;
   - source maps from generated C++ and runtime errors back to `.cp` spans;
   - std built once into a shipped artifact, not re-checked per run (p1.11/12);
   - release builds and C++ output compiled by GCC, Clang and MSVC on Linux, macOS and
     Windows in CI.
6. **One design home**: `plan/next/` and `handbook/design/architecture.md` agree; the other
   architecture descriptions go.

7. **Test and tooling trust** (Ryan, 2026-12-29), before the rest of K7, in this order:
   1. `land` runs every suite the change reaches, from crate dependencies plus file globs
      (`spec/`, `std/`, `web/` docs, `tests/debt.toml`, status rows): a green local run means
      green CI. It rebases, tests and pushes the committed tip in its own worktree
      (`target/land`, its own incremental `target/`), then moves the checkout onto the pushed
      commit with edits kept, so editing goes on while it runs.
   2. A case's expected result lives in the case file (already so: `// expect:`, `// has:`
      pins wording). Measured over the last 150 `status.tsv` commits: 7,030 new rows, ~110
      verdict changes, 81 pass-row note edits, so its churn is real records, not rewrites. The
      gap was new cases' C++ rows, which a front-end run never writes and CI's total run
      requires: `--changed` now builds C++ when a changed case has none, and land refuses
      rows its suites recorded but the commits lack. `instances.tsv` churn is still open.
   3. Properties over every case, not examples only: each read scope decides names its
      binder in the editor (`diag_spans.rs`, ratcheted to 0); formatting twice changes
      nothing and keeps meaning; lowering and optimizing keep the interpreter's output; every
      fix-it compiles.
   4. Continuous interpreter / engine / C++ differential fuzzing on generated programs, and
      sanitized C++ over the whole suite.
   5. No stale result: every check names the build it ran and refuses an older one.
   6. Compile time and memory per stage ratcheted on a fixed program set.
   7. A failing run, crash or editor session becomes a minimal case in one command.
8. **What the plan above does not yet cover** (2026-12-29, for Ryan to schedule):
   - a language version per file and a `cpl fix` rewrite per breaking change, tested on the
     corpus;
   - one general model before more special cases: variadic generics with trait bounds
     (`fields(T)` is one case), one model for values that index or borrow (domains, lends);
   - an IR verifier between lower, own, link and opt on every case;
   - a time budget per suite and CI shards that rebalance themselves.
   - the editor index as per-item queries in the `ide` crate (item 2), not one index rebuilt
     from every body of the file on each edit: a 5,000-line check is 39-48 ms against a 50 ms
     budget (2026-12-29);
   - the 269 `arch-allow.toml` exceptions burned to 0 (108 wildcard arms, 78 fn-lines,
     37 hash-order, 27 file-lines, 11 cells, 8 others), wildcard arms first: a `_ =>` on a
     compiler enum hides the case a new variant needs (2026-12-29).
     How (2026-12-30): a tree (`Ty`, `TK`, `TStmt`) is walked through its one exhaustive
     walker (`Ty::each_part`/`map_parts` in `cpl_ty::walk`, `TExpr::each`, `TStmt::each`); a
     fold names the variants it treats specially and hands the rest to the walker, so a new
     variant is walked everywhere once the walker matches it. A catch-all stays only as a
     one-shape test ("is this a `Struct` of role R"), written `let .. else` or `if let`. The
     first walks moved had skipped parts: an E0805 leak inside a `fields(x)` walk was
     accepted (now a case), `free_vars` skipped an `Ordinal`'s operand, and `params_in`,
     `map_slots` and `consts_in` each skipped some of `Walked`, `Lent` and `Clo`.
     Later moves found the same: `ground` called `Mut(var)` and `Lends(var)` ground,
     `unify_now` compared `Lent`, `Ref`, `Walked`, `RangeEnds` and `Clo` with `==` (now one
     structural arm), and `occurs`, `mentions`, `set_params` and `sets_in` missed some
     parts. Two stops are deliberate and named in code: `unknown` does not look inside a
     `Clo` (its type arguments never pick an impl; looking broke 8 fold cases), and the
     E0319 growth walk keeps `Walked` opaque (link refuses a walk's growth, R08.2.13).
9. **Goals each workstream is measured by** (2026-12-29): correct (0 wrong accepts or
   rejects), one semantics (backends never quietly differ), diagnostics (one root error, at
   the right node, with its reason and a fix that compiles), editor truth (every name
   resolves; one fact per token), fast to answer (per-stage budgets, an edit rechecks what it
   touched), fast output (C++ bench ratchets), robust (no crash or hang on any text),
   deterministic (same input, same output), maintainable (one owner per fact, caps hold),
   trustworthy tooling (item 7), evolvable language (item 8).

## What this keeps, changes and deletes against today

Keeps, because the requirements force it: the cpl-driver stage split, the
query database with early cutoff, queries defined in one driver crate,
std as snapshot data, the arch check, the decision log.

Changes:
- The driver (`cpl-dev`, 14k lines) today also holds a CLI, trace, oracle
  binary and test lists, and depends *up* on `cpl-facade`, `cpl-judge` and
  `cpl-conform`. It becomes only query wiring; the rest moves to `api`,
  tools or `xtask`.
- `cpl-facade` is replaced by `api` built on the driver; tools stop
  depending on `cpl-syntax`, `cpl-check` and friends directly.
- Crate names lose `next` as soon as the old crates are gone, not at the end:
  two crates called `check` is a standing trap for agents.
- Eleven status lists become one file; the runner prints changes only.

Deletes: the old pipeline (`cpl-syntax`, `cpl-check`, `cpl-ir`,
`cpl-interp`, `cpl-codegen`, `cpl-prover`, ~230k lines), unreferenced
scripts (about 60 of 138 are referenced by nothing), workflows that gate
nothing the requirements need, competing design docs.

## Deleting the old pipeline

Tool by tool, not first: a tool's old path is deleted only when its gate (corpus completion
recall, hover everywhere, edit replay, fuzz, CLI and contest transcripts) passes through
`cpl-api` on the new pipeline and `xtask exit <phase>` passes. Case status may be red during
the migration (Ryan accepts a red main), but tool gates and ratchets never are (external
review 1, C3).
