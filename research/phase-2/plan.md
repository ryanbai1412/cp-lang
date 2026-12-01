# After phase 1: delete the old pipeline, then hill-climb on cpl-next

Scratch draft, uncommitted. Revised after Ryan (2026-11-30): nobody uses the
old pipeline, so it is not a benchmark for anything. Delete it as soon as
possible; from then on correctness is measured by the three cpl-next engines
agreeing with each other and with reference C++, plus a comprehensive test
suite. UX polish (CLI output, error wording) stays out of scope.

**Exit:** the old compiler crates are gone, every tool goes through one API
backed by `cpl-next`, and every requirement in section 1 has a suite in CI
that reports its number against its target.

## Five priorities (Ryan asked, 2026-11-30)

1. **The old pipeline gone fast:** facade cut over and five old crates deleted in the first session after phase 1, no fallbacks.
2. **Correctness you can trust:** three engines agree on every case, every corpus port matches `orig.cpp`, cross-engine fuzzing.
3. **C++ as fast as hand-written:** runtime targets against `orig.cpp`, always within 32 KB; measured first.
4. **The contest loop end to end on cpl-next:** check, run, test, build, submit, every problem shape and judge, then the editor.
5. **Every requirement measured:** one generated table of requirement, target and number, from CI.

## How implementation decisions are made

1. **The owning stage:** each fix in the stage that owns it; a layer crossing fixes the layering.
2. **The cause, generally:** no per-case patches or new std privilege; a new exception removes one or has a decision.
3. **Delete over keep:** no fallbacks, shims or dead paths; the smaller fix wins.
4. **Nothing unmeasured:** every change with the test or suite row that proves it.
5. **Simple and fast before clever:** plain data and linear passes, small reversible commits, main green.

---

## 1. Requirements (what "working" means)

From `handbook/product/`, `handbook/design/v2/00-goals.md`, `spec/tools/`,
`plan/domains/*/metrics.toml` and decisions. Targets only; old-pipeline numbers
are dropped.

### Correctness

| Requirement | Target | Oracle |
|---|---|---|
| Conformance | every case passes, or is `gap`/pending with a decision | the case's own `// expect:` |
| Engines agree | interpreter = engine = C++: byte-equal output, same first failing check, on every case and corpus test | each other |
| Matches reference C++ | every corpus port prints what its accepted `orig.cpp` prints, on its `gen.py` tests | `corpus/problems/*/orig.cpp` (1,108 problems) |
| Deterministic C++ | same input, same bytes | a double build |
| Spec blocks and std doc examples | all pass or pending | their stated output |
| Refusals | an unsupported program is a located refusal, never a wrong answer or a crash | conformance plus corpus |

### Output guarantees

| Requirement | Target |
|---|---|
| One portable C++17 file | standard g++ compiles it with every judge profile's flags |
| Size | at most 32 KB, or a smaller `source_kb`; warning above half (decision 762) |
| Judge profiles | each port builds with its judge's flags and passes its tests |
| Problem shapes | single-test, multitest, interactive, checker, nonunique output, grader, all end to end |

### Performance

| Requirement | Target | Reference |
|---|---|---|
| Runtime | p50 < 1.1x, p95 < 1.2x, max < 1.5x idiomatic; tuned max ≤ 1.1x | the corpus's `orig.cpp` and `bench/` matched C++ |
| Memory | tuned max ≤ 1.1x | same |
| Zero-cost pairs | 7/7 within 1.05x | hand-written C++ pair |
| Std on Library Checker | within 1.2x | optimized C++ |
| Engine (local runs) | within 5x of `-O2` C++ | same programs as C++ |
| `cpl run`, 200 lines, warm | samples in < 300 ms | wall clock |
| Cold check, 200 lines with std | < 150 ms | wall clock |
| `cpl check` over corpus ports | p95 < 100 ms | wall clock |
| Editor keystroke to diagnostics | p95 < 50 ms at 500 lines; < 50 ms check at 5,000 lines | LSP harness |
| Trace overhead | ≤ +20% | untraced run |
| wasm | ≤ 1.72 MB gzipped | build |

### Diagnostics

First error on the broken line ≥ 99.5%, fix-its ≥ 95%, cascades ≤ 2%, every
emitted code registered and tested (`plan/domains/diagnostics/metrics.toml`).

### Tool functions

Every command in `spec/tools/cli.md` with `--help`, `--json` where it prints
results, and end-to-end tests. Also: LSP (diagnostics, hover, completion,
definition, type definition, implementations, references, rename, formatting);
lint (111 lints with fixes); fmt (idempotent, meaning-preserving); stress
(alternatives, generators, checkers, shrinking, `locate`); debug (trace,
replay, DAP); explain, profile, cover, bench, doc, vendor, migrate; the wasm
playground.

---

## 2. What the old pipeline is, and who holds it

| Old crate | Lines | Used by |
|---|---|---|
| `cpl-check` | 47k | `cpl-facade`, `cpl-conform`, other old crates |
| `cpl-ir` | 56k | `cpl-facade`, `cpl-conform`, other old crates |
| `cpl-interp` | 43k | `cpl-facade`, `cpl-conform`, `cpl-ir` |
| `cpl-codegen` | 55k | `cpl-facade`, `cpl-conform` |
| `cpl-prover` | 7k | `cpl-check` |
| `cpl-syntax` | 16k | the old crates, plus `cpl-cli`, `cpl-lsp`, `cpl-lint`, `cpl-fmt`, `cpl-stress`, `cpl-contest`, `cpl-doc`, `cpl-conform` |

**So 208k of the 225k lines are reachable only through `cpl-facade` and
`cpl-conform`.** Switch those two and five crates can be deleted the same day.
`cpl-syntax` goes once fmt, lint and the tools read `cpl-next-syntax`.

---

## 3. The approach: cut over, then fill in

No parity phase and no per-query migration with a fallback. Instead:

1. **Cut over the facade in one change.** Every facade query calls `cpl_next::api`.
   A query cpl-next can't answer yet returns a located "not built yet" error
   naming its row in the fill-in table, never a silent old answer.
2. **Retarget `cpl-conform` at cpl-next** and delete what only compared old with
   new: `facade_agreement.rs`, `facade-disagreements.tsv`, the old scoreboards.
3. **Delete `cpl-check`, `cpl-ir`, `cpl-interp`, `cpl-codegen` and `cpl-prover`** in
   the next commit. Their history stays in git. An optional one-time sweep
   before deleting lists what the old tools did that no test pins down. Each
   finding becomes a test or a deliberate drop.
4. **Fill in the missing queries,** ordered by the contest loop, each landing with
   its suite (section 4).
5. **Move fmt, lint and the tools to `cpl-next-syntax`,** delete `cpl-syntax`, and
   rename `cpl-next-X` to `cpl-X`.

Tools lose features briefly between steps 1 and 4. That's acceptable because
nobody depends on them today, and it's what makes the deletion immediate rather
than the last step.

### Fill-in order

| # | Query group | Unblocks | Suite it lands with |
|---|---|---|---|
| F1 | check, run, test, build, submit (judge profiles, size limit, problem shapes) | the contest loop, corpus and every benchmark | conformance; corpus vs `orig.cpp`; judge suite; size gate |
| F2 | editor: diagnostics, hover, completion (dot completion on cpl-next is missing), definition, references, rename | the LSP | LSP feature suite, keystroke latency, and a "cursed edits" suite: random `.`, token deletions and split lines in corpus ports, hover and completion still right within 50 ms |
| F3 | stress: entries by role, input schema, limits and cancel, shrinking, `locate` | finding wrong answers | seeded-bug suite |
| F4 | trace, replay, DAP | debugging | trace format and overhead; DAP script tests |
| F5 | explain, profile, cover, lint's typed facts, doc | the rest of the CLI | per-command end-to-end tests |
| F6 | wasm playground off `cpl-cli` | the site | wasm size and smoke |

---

## 4. The measurement suite (no old pipeline anywhere)

One harness, `cargo xtask measure`, writes one generated table to `plan/`: each
requirement, its target and today's number. CI runs it at the right cadence.

- **Correctness**
  - Conformance, three ways: interpreter, engine and C++ each against `// expect:`, and against each other.
  - The corpus: each `port.cp` runs on its `gen.py` tests and is compared byte for byte with `orig.cpp` (or with its checker for nonunique output). It runs in all three engines.
  - Spec blocks and std doc examples.
  - Program fuzzing: generated well-typed programs run in all three engines. This finds disagreements nobody wrote a case for.
- **Output:** the size gate over every corpus and bench program at 32 KB; g++ with each judge profile's flags; the determinism double build.
- **Performance:** runtime and memory of emitted C++ against `orig.cpp` and the `bench/` pairs, with p50, p95 and max; zero-cost pairs; Library Checker std; engine against `-O2`; check, run and editor latency; trace overhead; wasm size.
- **Diagnostics:** the existing scoreboards (first error, fix-its, cascades, registry), pointed at cpl-next.
- **Tools:** each command's end-to-end tests; the LSP feature suite; stress seeded bugs; DAP scripts.

---

## 5. Pre-mortem

- **Emitted C++ slower or bigger than the targets.** `cpl-next-opt` is 0.9k
  lines. This shows up on the first corpus run against `orig.cpp` and is the
  largest unknown. The answer is optimizer work, not keeping the old codegen.
- **A missing query stays missing.** The "not built yet" errors are counted in the
  generated table, and F1–F6 are the plan's own exit.
- **An engine is wrong, but in agreement with another.** Each engine is still
  checked against `orig.cpp` and `// expect:`.
- **The old pipeline comes back as a fallback.** It can't: its crates are deleted
  in step 3, and the arch rules forbid tools reaching a compiler crate except
  through the facade.
- **Editor on broken code, Windows latency, wasm size:** each has its own row and suite.

---

## 6. Stages and exits

| Stage | Work | Exit |
|---|---|---|
| **P2.0 Cut over** | facade and `cpl-conform` on cpl-next; parity tests deleted; optional sweep | `cargo tree -p cpl-facade` has no old crate |
| **P2.1 Delete** | remove the five old compiler crates | about 208k lines gone, CI green |
| **P2.2 Measure** | `cargo xtask measure` and the generated table | every section 1 row has a number |
| **P2.3 Fill in** | F1–F6, each with its suite | no "not built yet" errors left |
| **P2.4 Hill-climb** | correctness and performance toward target, by the table | every row at target, or a logged gap with an owner |
| **P2.5 Finish** | tools on `cpl-next-syntax`, delete `cpl-syntax`, rename crates | one compiler, final crate names |

P2.0 and P2.1 take about a session once phase 1 is done. P2.3 and P2.4 overlap
and are most of the work: the corpus run in P2.2 decides how much optimizer
work P2.4 needs.

### What you'll see at the end

- One compiler, about 225k old lines gone, every tool and the playground on cpl-next.
- One generated table: every requirement, its target, its number, from CI.
- The three engines agreeing on every case and corpus test, and matching `orig.cpp`.
- Every C++ file within 32 KB, deterministic, building on every judge profile.
