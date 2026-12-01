# Phase 2: everyone on the new architecture

Scratch draft, uncommitted. Phase 2 moves every tool from the old pipeline onto
`cpl-next`, with every functional requirement met and measured. UX polish is
out of scope (Ryan, 2026-11-30): the CLI keeps its current output, not a redesign.

**Exit:** the old pipeline crates are deleted, every tool goes through one API
backed by `cpl-next`, and every requirement below is measured on `cpl-next`
by a suite that runs in CI, at its target or a logged gap.

The doc follows the five exercises, then the plan.

---

## 1. Requirements register (what "working" means)

Gathered from `handbook/product/` (journeys, milestones), `handbook/design/v2/00-goals.md`,
`spec/tools/`, and `plan/domains/*/metrics.toml`. "Today" is the **old** pipeline
unless marked *next*.

### Correctness

| Requirement | Bar | Suite | Today |
|---|---|---|---|
| Conformance | every case passes, or is a documented refusal | `cpl-conform conformance` | *next*: 4,455 of 5,068 pass; 824 wrong, 85 refused |
| Backends agree | interpreter = engine = C++, byte-equal output and same first failing check, on every corpus case | `full.yml` C++ job; `cpl-next/tests/programs.rs` (697 programs) | old: 2,624/2,657; *next*: programs suite only |
| Determinism | same input gives byte-identical C++ | determinism double build | adopted only "once R4 starts" |
| Spec blocks, std doc examples | all pass or pending | `spec-blocks`; std doc examples (2,699) | not split by pipeline |
| Std | 832/832 std cases; std interpreter = C++ 757/757 | std conformance | old |

### Output guarantees (submission)

| Requirement | Bar | Today |
|---|---|---|
| One portable C++17 file that standard g++ compiles | always | old |
| Size | 32 KB hard (decision 762), warning above 16 KB | old: 5–7 programs over 32 KB, each a build failure until shrunk |
| Judge profiles | builds with each judge's flags and passes its tests | old: 275/305 ports judge-proven |
| Problem shapes | single-test, multitest, interactive, checker, nonunique output, grader | old |
| Failure paths | an unsupported program is a located refusal, never a wrong answer or a silent accept; a crash is a compiler-bug outcome | *next* has `Unbuilt` |

### Performance: the generated program

| Requirement | Bar | Today (old) |
|---|---|---|
| Runtime against matched C++ | p50 < 1.1x, p95 < 1.2x, max < 1.5x idiomatic; tuned max ≤ 1.1x | p50 0.885, p95 1.663, max 2.587; tuned max 1.157 |
| Memory | tuned max ≤ 1.1x | not measured |
| Zero-cost pairs | 7/7 within 1.05x of hand-written C++ | 5/7 |
| Std on Library Checker | within 1.2x of optimized C++ | partial |

### Performance: the tools

| Requirement | Bar | Today (old) |
|---|---|---|
| `cpl run`, 200-line file, warm | samples in < 300 ms | not tracked as one number |
| Cold check, 200 lines with std | < 150 ms | — |
| `cpl check` over corpus ports | p95 < 100 ms | 84.5 ms |
| Editor: keystroke to diagnostics | p95 < 50 ms at 500 lines; < 50 ms check at 5,000 lines | 5 ms; 39–48 ms |
| Engine (local runs) | within 5x of `-O2` C++ | old interpreter 16–33x |
| Trace overhead | ≤ +20% | 1.04–1.15x with the default trace |
| wasm build | ≤ 1.72 MB gzipped | 1.67 MB |

### Diagnostics

First error on the broken line ≥ 99.5%, fix-its ≥ 95%, cascades ≤ 2%, every
emitted code in the registry and every registry code tested
(`plan/domains/diagnostics/metrics.toml`). All measured on old.

### Tool functions

Every one of the 26 `cpl` commands in `spec/tools/cli.md` works with `--help`,
`--json` where it prints results, and four end-to-end tests. The others:

- **LSP:** diagnostics, hover, completion, definition, type definition, implementations, references, rename, formatting, on Neovim/Vim, VS Code and JetBrains.
- **Lint:** 111 lints with autofixes. **Fmt:** idempotent and meaning-preserving.
- **Stress:** alternatives, generators from the program's reads, checkers, shrinking, `locate`.
- **Debug:** trace, replay, DAP time-travel.
- **Explain, profile, cover, bench, doc, vendor, migrate.**
- **Playground:** the browser playground (wasm).

---

## 2. What still runs on the old pipeline

**Every user-facing tool.** `cpl-facade` (2.4k lines) is the only door, and it
wraps the old pipeline: it has zero references to `cpl_next`.

| Tool crate | Lines | Needs from the compiler |
|---|---|---|
| `cpl-cli` | 12k | everything below, plus check/run/build/test/submit |
| `cpl-lsp` | 13k | diagnostics, typed units, hover, goto, references, rename, completion |
| `cpl-lint` | 23k | syntax plus typed facts |
| `cpl-stress` | 18k | entries by role, input schema, runs with limits and cancel, shrinking |
| `cpl-contest` | 7k | runs, judge profiles, problem packages |
| `cpl-doc` | 3k | the std doc model |
| `cpl-wasm` | 1k | the same, compiled to wasm32 (today through `cpl-cli`) |
| `cpl-conform` | 7k | harness; also links old crates directly |

Old pipeline to delete: `cpl-syntax` 16k, `cpl-check` 47k, `cpl-ir` 56k,
`cpl-interp` 43k, `cpl-codegen` 55k, `cpl-prover` 7k. That's **about 225k
lines**, against about 85k in `cpl-next-*`.

The facade's surface, which the new API must answer, is grouped as:
- **Session:** diagnostics.
- **Editor:** hover, definition(s), type definition, implementations.
- **Library model:** std text, outlines, names, methods.
- **Run:** limits, stop/cancel, fixed and live input, traps with case numbers.
- **Trace:** recording, replay, call-at-step.
- **C++:** profiles, size bars, grader header, explain choices.

`cpl_next::api` (07) already has the program path and diagnostics. Which editor,
trace and explain queries exist end to end is still to be verified per query.

---

## 3. Requirement → suite map: the gaps

1. **No performance number is measured on `cpl-next`.** Every runtime, size and
   latency figure above is the old pipeline's: `bench/` has no reference to
   `cpl-next`. This is the largest unknown in phase 2. `cpl-next-opt` is 0.9k
   lines against the old codegen's 55k, so emitted-C++ speed may well regress.
2. **Agreement on the corpus** (interpreter = engine = C++ over 1,108 problems) runs
   on old. *next* has only its 697-program suite.
3. **Facade parity covers only diagnostics.** `facade_agreement.rs` compares
   the two facades' diagnostics on every conformance case. Run, C++, editor,
   trace and explain queries have no parity check.
4. **Editor latency, cold check and `cpl run` warm** have no *next* benchmark.
5. **Judge acceptance** (ports building with each judge's flags and passing)
   runs on old.
6. **The end-state table was deleted** with `plan/END-STATE.md` (48c9b2bcb). Its
   numbers now live only in `10-plan.md` prose, with nothing generating them.

**The fix is to point the harnesses at `cpl-next`:** `bench/`, corpus,
judge, LSP latency and the diagnostics scoreboards measure the new pipeline
against the targets directly, and one generated table shows each number
against its target. The old pipeline is not a bar (Ryan, 2026-11-30): it is
wrong in places, and matching it would mean chasing its bugs.

---

## 4. Old behavior nothing tests

- **Diagnostics:** 2,085 disagreement rows over 1,197 conformance cases, almost all
  "next wrong", mostly check's lane. This is the known list.
- **Run/C++/editor answers:** never compared, so unknown. A differential run over the
  corpus and conformance through both facades, per query, will produce the list.
  Each difference is triaged as a next bug, an old bug, or a spec change (a decision).
- **Behavior with no test anywhere:**
  - the trace event format, DAP and replay;
  - `explain` output;
  - `profile`/`cover`;
  - Competitive Companion import and `fetch`;
  - `report`, `self`, `watch`.

  For each, write the spec'd behavior as an end-to-end test against the old
  pipeline **before** switching, so the port has a target.

---

## 5. Pre-mortem

**"We switched and contests broke":**
- **Emitted C++ slower or larger:** the new opt is thin. This would cause TLEs and builds over the 32 KB limit.
- **Programs the old pipeline built that *next* refuses:** 85 refused today, and the corpus is unmeasured.
- **Editor on broken code:** hover/completion mid-edit, error recovery, a first error that moved.
- **Stress/locate:** shrinking and generators rely on old interpreter events and input inference.
- **Platforms:** Windows latency (already over budget on old) and the wasm size budget with the new crates.
- **Process paths:** multitest, interactive and graders end to end through the CLI, not just in conformance.

**"Six months later the old pipeline is back":** the switch was partial, a
fallback flag stayed, and a tool kept a private path to an old crate. **Answer:**
switch per query, delete each old path in the commit that switches it, and keep
the arch rule that tools reach the compiler only through the facade.

---

## 6. The plan

| Stage | Work | Exit |
|---|---|---|
| **P2.0 Measure** | point every harness at `cpl-next`; generated next/target table back in `plan/`; one discovery diff of old vs new over the corpus, each difference turned into a test or a deliberate drop | every row of section 1 has a next number and a target |
| **P2.1 Correctness** | conformance toward 100%; the discovery diff's tests green; corpus agreement interpreter = engine = C++ on next | the correctness rows at target |
| **P2.2 Performance** | emitted-C++ runtime and size on the perf set and corpus; compile and edit latency; engine speed | each performance row at target, or a logged gap |
| **P2.3 Switch the facade** | query by query, each when its suites are green against the targets: diagnostics → editor → run/test → C++/build/submit → stress/trace/replay (event sink, `input_schema`) → explain → lint's typed facts; wasm off `cpl-cli` | `cargo tree -p cpl-facade` has no old crate |
| **P2.4 Tool suites on next** | the 26 commands' end-to-end tests; LSP feature and latency suite on three editors; stress seeded-bug suite; trace overhead | all green on next only |
| **P2.5 Delete and rename** | delete the six old crates and their tests; `cpl-next-X` → `cpl-X` | the end-state table in `10-plan.md` met |

P2.1 and P2.2 run in parallel. P2.3 switches a query as soon as its suites
are green, so tools move gradually, not in one big bang.

### What you'll see at the end of phase 2

- One compiler: about 225k lines deleted; every tool, the playground and the editors run `cpl-next`.
- A generated table with every functional requirement, its target and its number, from suites in CI.
- Every row at its target, or a logged gap with an owner.
- Interpreter = engine = C++ on the whole corpus, deterministic C++.
- Conformance as close to 100% as the decided spec allows.

### Size

The biggest unknown is P2.2: how far the new C++ lags, if at all. P2.0 answers
it in about a day. My rough guess is several sessions in total: P2.0–P2.1 one or two,
P2.2 anywhere from one to three, depending on the measured gap, and P2.3–P2.5 about two.

### Decisions for Ryan

1. **Settled:** the switch bar is the targets, not the old pipeline (Ryan, 2026-11-30).
2. **No runtime fallback to old** once a query switches (my pick). That keeps the deletion honest.
3. **UX out of scope:** confirmed by you. Error-message and CLI polish come after phase 2.
