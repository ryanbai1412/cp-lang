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
   syntax -> items -> check -> own -> lower -> link -> opt -> interp | engine | cpp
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
- **own**: ownership per item over callee summaries (lend, move, keep);
  the only place ownership is decided, errors cite one rule (R9).
- **lower** → generic IR; **link** → whole-program monomorphic IR;
  **opt** → canonical IR (layout, check removal, widths, inlining). One IR
  type with staged invariants checked by a verifier between stages.
- **interp** (reference: simplest meaning), **engine** (fast local runs and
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
| `base` | ids, spans, build profiles | - | - |
| `ty` | the type vocabulary | - | base |
| `ops` | the intrinsic table: every primitive's id, signature, cost, engine and C++ form [cpl-prim, cpl-rt] | - | base, ty |
| `db` | memoised queries, revisions, early cutoff, cancellation | - | base |
| `syntax` | lossless tree, trivia, error recovery, item boundaries | text -> tree | base |
| `items` | names, modules, `use`, signatures, impls, roles, library declarations [cpl-next-decls] | trees -> declarations | base, ty, ops, syntax |
| `check` | types, traits, domains, ranges, facts with provenance, the input model, one error per cause | declarations, body -> typed body | items and below |
| `own` | ownership: lend, move, keep, per item over callee summaries | typed bodies -> summaries, errors | check and below |
| `ir` | the IR and its per-stage verifier | - | base, ty, ops |
| `lower` | typed body -> generic IR; checks as nodes with a kind | typed body -> IR | own, ir |
| `link` | whole-program monomorphic IR | IR units -> program | ir |
| `opt` | layout, widths, check removal, inlining | program -> canonical IR | ir |
| `interp` | the reference meaning | IR, input -> output, trap | ir |
| `engine` | fast local runs, traces, replay, the execution-event model | IR, input -> output, events | ir |
| `cpp` | one C++17 file per judge profile | canonical IR, profile -> text | ir |
| `driver` | every query definition and snapshot input (std, libraries, config) [cpl-next] | snapshot -> answers | compiler contracts, db |
| `api` | sessions, edits, result types, JSON shapes, the edit engine [cpl-facade, cpl-contract] | requests -> answers | driver, diag, json |
| `diag` | the diagnostic code registry and rendering | - | json |
| `std` | std module texts as data | - | - |
| `config` | `cp.toml` schema and reading | - | - |
| `judge` | judge profiles | - | config |
| `json` | JSON values and deterministic writing | - | - |
| `cli` | the `cpl` binary: command line, file layout, exit codes | args -> api calls | api, tools |
| `lsp` | the language server for every editor and the browser | LSP -> api calls | api, fmt |
| `contest` | `d.cp` + `d.tests/` layout, test, watch, bench, fetch, Competitive Companion | files -> api calls | api, judge |
| `stress` | generation, comparison, shrinking, saved cases | api program, input model -> cases | api |
| `fmt` | the one style | tree -> text | syntax |
| `lint` | lint catalogue, levels, library-declared lints, records | api facts -> findings | api |
| `doc` | generated references (std, spec, errors, lints) | api -> pages | api |
| `wasm` | the browser build of api, lsp, fmt, stress | - | api, lsp, fmt, stress |
| `site` | website and playground [web/] | - | wasm |
| `cases` | the case format, runner and one status file; conformance, regression and port cases | cases -> statuses | api |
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

- *Hot loop* (seconds, every edit): `cargo xtask t <crate|case-prefix>`
  builds once, runs the touched crate's unit tests and the matching cases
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
2. **Purity**: compiler crates may not name `std::fs`, `std::env`,
   `std::process`, `std::thread`, `Instant`/`SystemTime`, or `println!`.
3. **No std names in stages**: a string literal naming a std module or item
   in a compiler crate fails the check; std needs go through `ops`.
4. **Size caps**: file ≤ 800 lines, function ≤ 80; allowlist only shrinks.
5. **Public surface**: each compiler crate exports what the driver uses and
   no more; a new `pub` item outside `api` needs the arch file to list it.
6. **Status only improves**: a `pass` → anything transition fails CI unless
   the commit says `regress: <case> <why>` in its body.
7. **Every diagnostic code has a case**, and every case header names a code
   that exists (the diag registry is the source).
8. **One architecture doc**: this file becomes `handbook/design/architecture.md`;
   `design/next/`, `design/v2/` and the step-by-step plans are archived, so
   no agent reads two competing designs.

## What this keeps, changes and deletes against today

Keeps, because the requirements force it: the cpl-next stage split, the
query database with early cutoff, queries defined in one driver crate,
std as snapshot data, the arch check, the decision log.

Changes:
- The driver (`cpl-next`, 14k lines) today also holds a CLI, trace, oracle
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

## Open questions for Ryan

None block starting. One choice worth his eye before it is irreversible:
the old pipeline goes first, before the ownership work finishes, accepting
that tools lose features until the API rebuilds them (main may be red).
