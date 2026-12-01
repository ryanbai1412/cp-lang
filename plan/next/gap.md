# Gap table: today against the phase 1-2 target (process stage 7)

Measured on main (as of 28ce92a39). Scope: components with `phase = 1 | 2` in
`design/components.toml`; phase 3-4 crates appear only where phase 2 must re-plumb them onto
the api. Lines are `cargo xtask gap`'s: every line of a crate's `src/**.rs`, then of its
`tests/**.rs` when it has any (`src/tests`); a crate's in-file test modules count as `src`; `cargo xtask gap --fix` refreshes them. Verdicts: keep (as is), change (edit in place),
rewrite (new code beside, then swap), delete. Every delete names the gate that must pass first.

## Facts that shape the table

- The shipped `cpl` binary (`cpl-cli`) depends on no `cpl-next-*` crate except the new syntax:
  every tool and all ~1,500 tool tests run on the old pipeline through `cpl-facade`.
- `cpl-next` (the new driver) depends upward on `cpl-facade`, `cpl-conform`, `cpl-judge`,
  `cpl-contract`, `cpl-env` and `cpl-wait`; p1.4 removes all six (external review 3, P8).
- `cpl-wasm` depends on `cpl-cli`, `cpl-lint`, `cpl-lsp` and `cpl-stress`, so it moves last.
- Old pipeline (`cpl-syntax`, `cpl-check`, `cpl-ir`, `cpl-interp`, `cpl-codegen`, `cpl-prover`):
  about 212-225k src lines depending on whether `#[cfg(test)]` modules count; new pipeline
  about 86k. Line counts here are hand-measured and approximate until `xtask gap` (p1.3)
  generates them with one stated method.
- Loop today: one-line edit to `cpl-next-check` rebuilds `cpl-next` in 13-15 s dev, 65 s release
  (validation/spikes.md S-rebuild); `print(1) --check` 0.70 s release vs 150 ms target.
- Requirements: 45 of 68 cite checks (`checks.toml`), all 45 phase 1-2 ones; 0 of those checks
  are built.

## Crates, phase 1 (spine and measuring stick)

| Today | Lines | Target | Verdict | Work | Gate before the step is done |
|---|---|---|---|---|---|
| cpl-next-base | 1,019 | base | keep | rename | `arch.contracts` |
| cpl-next-ty | 1,551 | ty | keep | rename | `arch.contracts` |
| cpl-next-ops, cpl-prim, cpl-rt | 615 + 231 + 431 | ops | change | merge into one intrinsic table; old pipeline keeps a frozen copy of prim/rt until it is deleted | `arch.std-names` |
| cpl-next-db | 802 | db | change | content-hash early cutoff, cancellation token, artifact keys | `counter.edit-work` stub, db unit tests |
| cpl-next-decls | 14,486 | items | change | rename; take `items::Cx`; receive unify/solve from check; `result_type(scc)` | conformance verdicts unchanged |
| cpl-next-check | 23,343 | check | change | take `check::Cx`; hand unify/solve to items; input-model grammar; split files over cap | conformance verdicts unchanged; file caps |
| cpl-next-own | 4,787 | own | change | split `own::check` (generic legality) and `own::lower` (instance); decisions 757-761; fold branches own-keeps-plain, copy-std-wip | `case.ownership-rules` |
| cpl-next-ir | 4,132 | ir | change | stage-typed `Func<S>`, verifier per pass (ir.md table), `forms.toml`, no wildcard arms | verifier on every conformance case |
| cpl-next-lower | 2,008 | lower | keep | adapt to `Func<Generic>` | verifier |
| cpl-next-link, -opt, -interp, -engine, -cpp | 3,596 + 885 + 935/329 + 4,695 + 1,589 | link, opt, interp, engine, cpp | change (inputs only) | read the stage the table says (interp reads `Owned`); deeper work is phase 3 | `case.agree` |
| cpl-next | 10,487/2,320 | driver | change | queries only: drop its CLI, oracle bin, test lists and facade.rs (to api), and the edges to cpl-facade, cpl-conform | `arch.contracts` |
| cpl-conform | 7,272/995 | cases | rewrite | one case format, one runner through the driver, long-format `tests/status.tsv`, per-commit ratchet, `tests/debt.toml` | `case.conformance` reproduces today's verdicts |
| cpl-corpus | 196 | cases | change | fold into cases | - |
| xtask | 3,798 | xtask | change | `req` reads checks.toml; per-commit ratchets; `exit`; `suite.declared` | `req.linked`, `exit.steps` |
| cpl-diag, cpl-json, cpl-config, cpl-std | 5,723/254 + 1,106 + 254 + 28 | diag, json, config, std | keep | - | - |

## Crates, phase 2 (api and tool cutover)

| Today | Lines | Target | Verdict | Work | Gate before the old path is deleted |
|---|---|---|---|---|---|
| cpl-facade, cpl-contract | 2,446/311 + 125 | api core + api-edit, api-run, api-doc | rewrite | new crates on the driver, seeded from cpl-next/facade.rs (13 of the 36 names tools use exist) | `arch.tools-api-only` |
| cpl-cli | 12,187/32,373 | cli | change | call api only; drop `migrate` | `test.cli-commands`, `test.json-schema`, `case.no-cxx` |
| cpl-lsp | 13,418/4,810 | lsp | change | call api only | `case.cursor`, `corpus.completion-replay`, `corpus.hover-types`, `corpus.broken-files`, `counter.edit-work` |
| cpl-contest, cpl-wait, cpl-env | 7,373 + 257 + 205 | contest | change | call api; absorb wait and env | `test.layout`, `case.multitest-interactive` |
| cpl-lint | 23,467 | lint | change (re-plumb only) | 183 old-AST and 30 old-checker uses move to api facts; rule format redesign is phase 4 | lint cases and records unchanged |
| cpl-stress | 17,940/499 | stress | change (re-plumb only) | api `run_many`, input model | stress tests unchanged |
| cpl-doc, cpl-wasm | 2,890 + 1,195/1,453 | doc, wasm | change (re-plumb only) | api only | doc tests; wasm size ratchet |
| cpl-fmt | 3,806 | fmt | keep | already on cpl-next-syntax | fmt tests |
| cpl-judge | 1,381 | judge | keep | `judges.toml` is phase 4 | - |
| cpl-syntax, cpl-check, cpl-ir, cpl-interp, cpl-codegen, cpl-prover | 16,448 + 46,934/232 + 55,731/178 + 43,107/2,850 + 55,208 + 7,432/2,218 | - | delete | last consumer gone | every gate above passes on the new pipeline, and `case.conformance` is no worse than the old pipeline's verdicts |

## Tests (research/test-inventory.tsv, 3,553 tests)

| Group | Disposition |
|---|---|
| Old-pipeline crate tests (cpl-check, -codegen, -interp, -ir, -prover, -syntax) | delete with their crates; behaviour they pin that conformance lacks becomes cases first (diff their programs against `case.conformance` before deletion) |
| Tool tests (cpl-cli 91 files, cpl-lsp 31, cpl-lint 18, cpl-stress 11, cpl-contest 5, cpl-fmt 4, cpl-wasm 3) | keep as the phase 2 gate; port to api; replay/hover/fuzz tests become the corpus checks |
| cpl-next tests (25 files) and its txt/tsv lists | replace by cases + long-format status in phase 1 |
| cpl-conform tests | rewrite with cases |
| cpl-next-* unit tests | keep |

## Scripts (72 files) and workflows (13)

- Delete in p1.3: `ci_unstick.py` (referenced by nothing), and `retry.py` / `retry.sh` (no
  retries to hide flakes; drop the ci-checklist line). `guard.py` runs in `.githooks/pre-commit`
  and is replaced by the new hook, not deleted first. The others are reached through a caller
  (`scripts/ci.py` alone runs `skill-prose.py`, `review-check.py`, `grammar-fuzz.py`, ...;
  `justfile` runs `status.py`); each is decided when its caller is replaced in p1.3, and ends
  either named by `suite.declared` or deleted.
- Workflows: `ci.yml` becomes the blocking tier (< 10 min). `full.yml`, `ci-slow.yml`,
  `acceptance.yml`, `debugger-loop.yml`, `writable-from-docs.yml`, `os.yml` and the
  `jetbrains.yml` they called fold into one `nightly.yml` whose failures open debt-ledger rows.
  `dreams.yml` stays apart: it queues per push and holds edge (`release/shippable.sh`, ci/R41).
  `release.yml`, `bin.yml`, `site.yml` stay (phase 4). `verdicts.yml` is deleted with the old list
  files (its job moves into `ci.yml`'s status comparison).

## Spike: what the switch needs from cpl-next's facade (step 4)

Of the 36 top-level `cpl_facade::` names tools use, cpl-next's facade has 13
(Checks, Definition, Hover, Layer, Outcome, Program, Root, RunInput, Session,
Snapshot, Trap, World, Typed via cpl-contract). Missing 23: run control
(Job, Limits, Stop, CANCELLED, OUT_OF_TIME, Request), trace and replay
(TraceConfig, Recording, Call, Change, Live, Step, Divergence, Checkpoint(s)),
C++ profiles and size (Profile, Part, Size, SizeBar, Choices,
JUDGE_DECORATORS), std listing (Std, COMPONENTS). Name match only; signatures
not yet compared. On top: 103 `today::` uses and 321 `cpl_syntax::` uses in
tools (table above).

Process: one person (Ryan) and one agent (me). `handbook/process/` stays,
marked deprecated (Ryan, 2026-11-30); lanes, lane queues and signoff scripts
and workflows go. Kept: one decision log (`plan/next/log.md`, later `decisions.md`)
and the mechanical checks.

## Spike: phase-1 WIP branches (step 4)

| Branch | Ahead / behind main | Size | Verdict |
|---|---|---|---|
| own-keeps-plain | 1 / 7 | 8 files, +103 -13 | fold in: three ownership fixes; its keep half is superseded by the per-type-parameter keep fix (handoff) |
| copy-std-wip | 1 / 7 | 26 files, +233 -86 | fold in after keeps: the `T: Copy` std rewrite, moved about 58 cases |
| views-wip | 8 / 5,440 | 21 files | delete: a week stale, superseded |
| slice-stage-a-wip | 1 / 3,011 | 23 files | delete: stale; reread for the idea only |
| poly-rec-e0319-wip | 1 / 7,518 | 3 files | delete: 13 lines, redo if E0319 is wanted |

Phase 1 is therefore small in code and gated on evidence: both live branches
are one commit each, and the open cause (keeps through `T`) has a written fix.
