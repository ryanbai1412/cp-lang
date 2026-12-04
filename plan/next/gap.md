# Gap table: today against the phase 1-2 target (process stage 7)

Lines are measured: `cargo xtask gap` holds every Lines cell to the workspace, holds that every
crate is in a row and that a row names only workspace crates (a deleted or merged one is a
`gone` row citing the commit), and p1.3's exit runs it. The facts, verdicts and work were last
refreshed by hand against main at 165e24b5b (2026-12-04), each change citing its commit or
exit check; the sections from Tests on are the step-4 plan as of 28ce92a39. Scope: components
with `phase = 1 | 2` in `design/components.toml`; phase 3-4 crates appear only where phase 2
must re-plumb them onto the api. A Lines cell is every line of a crate's `src/**.rs`, then of
its `tests/**.rs` when it has any (`src/tests`); a crate's in-file test modules count as `src`;
`cargo xtask gap --fix` refreshes them. Verdicts: keep (as is), change (edit in place),
rewrite (new code beside, then swap), delete. Every delete names the gate that must pass first.

## Facts that shape the table

- The shipped `cpl` binary (`cpl-cli`) is built on the api: it depends on `cpl-api`, `cpl-json`
  and `cpl-lsp` only (bab5d12f5 brought it back on the api after e0ff40be7 deleted the old one).
- `cpl-driver` depends on no tool crate (p1.4's exit passes: `arch.contracts`).
- `cpl-wasm` depends on `cpl-lsp` only.
- The old pipeline (`cpl-syntax`, `cpl-check`, `cpl-ir`, `cpl-interp`, `cpl-codegen`,
  `cpl-prover`, with `cpl-facade`, `cpl-contract`, `cpl-prim`'s frozen copy, `cpl-rt` and the
  tools on it) was deleted in e0ff40be7 (472,257 lines with their tests and lists); 62db08504
  gave the `cpl-next-*` crates the freed contract names.
- Loop as measured 2026-11-30, before that deletion: a one-line edit to `cpl-check` rebuilt
  `cpl-dev` in 13-15 s dev, 65 s release (validation/spikes.md S-rebuild); `print(1) --check`
  0.70 s release vs 150 ms target. `bench.check-cold` (`xtask work --time`, nightly) is today's
  measure.
- Checks: 104 of the 234 in `checks.toml` are built; 85 requirements cite them (`req.linked`).

## Crates, phase 1 (spine and measuring stick)

| Today | Lines | Target | Verdict | Work | Gate before the step is done |
|---|---|---|---|---|---|
| cpl-base | 2,000/51 | base | keep | done: renamed (62db08504) | `arch.contracts` |
| cpl-syntax | 15,535/303 | syntax | keep | done: renamed (62db08504) | `arch.contracts` |
| cpl-ty | 1,804 | ty | keep | done: renamed (62db08504) | `arch.contracts` |
| cpl-ops | 928 | ops | change | done: one intrinsic table (44d7b96e6 merged prim into ops and ty) | `arch.std-names` |
| cpl-prim, cpl-rt | gone | ops | delete | done: prim merged into ops and ty (44d7b96e6); rt deleted with the old pipeline (e0ff40be7) | `arch.std-names` |
| cpl-db | 2,798 | db | change | done: content-hash early cutoff and cancellation (`db.rs`, `db/cancel.rs`); durable inputs, verified-memo preload and `Db::export` for library artifacts (7775d0519, d9f2bab1c, 7cd13940b) | `counter.edit-work` stub, db unit tests |
| cpl-build-id | 164 | build-id | keep | done: BUILD_ID, the compiler build's identity, which hosts pass the driver as data (77dcc1537) | `arch.build-inputs` |
| cpl-persist | 1,102/644 | persist | keep | done at p1.11: the library-artifact codec, `persist!` and the artifact file (8dba6fe89); it persists its own types until items I3-I6 persist real ones | `libart.codec-roundtrip`, `libart.corrupt`, `libart.fuzz` |
| cpl-items | 17,383 | items | change | done at p1.5 (exit passes): renamed, `items::Cx`, unify/solve from check; left: `result_type(scc)` | conformance verdicts unchanged |
| cpl-check | 28,778 | check | change | done at p1.5 (exit passes): `check::Cx`, unify/solve to items; left: input-model grammar; split files over cap | conformance verdicts unchanged; file caps |
| cpl-own | 6,708 | own | change | done at p1.7 (exit passes: `case.ownership-rules`): split `own::check` and `own::lower`; decisions 757-761 | `case.ownership-rules` |
| cpl-ir | 5,494 | ir | change | done at p1.6 (exit passes): stage-typed `Func<S>`, verifier per pass, `forms.toml` | verifier on every conformance case |
| cpl-lower | 2,365 | lower | keep | adapt to `Func<Generic>`; the shape is design/lower.md; left: a generic-IR verifier failure is still `Msg::internal`, not ir.md 5a's `CompilerBug` (lower.md 2) | verifier |
| cpl-link, -opt, -interp, -engine, -cpp | 4,140 + 1,403 + 1,690/329 + 5,141 + 1,779 | link, opt, interp, engine, cpp | change (inputs only) | read the stage the table says (interp reads `Owned`); deeper work is phase 3 | `case.agree` |
| cpl-driver | 15,644/101 | driver | change | done at p1.4 (exit passes): queries only, no CLI or oracle bin, no test lists, no facade.rs, no edges to tools | `arch.contracts` |
| cpl-cases, cpl-cases-bin | 7,200 + 2,785/5,901 | cases | rewrite | done at p1.2: one case format, one runner through the driver, long-format `tests/status.tsv`, per-commit ratchet, `tests/debt.toml` | `case.conformance` |
| cpl-conform | gone | cases | delete | done: replaced by cpl-cases, deleted in e0ff40be7 | `case.conformance` |
| cpl-corpus | 176 | cases | change | fold into cases | - |
| xtask | 9,889 | xtask | change | done at p1.3: `req` reads checks.toml; per-commit ratchets; `exit`; `suite.declared` | `req.linked`, `exit.steps` |
| cpl-diag, cpl-json, cpl-config, cpl-std | 5,983/296 + 1,106 + 254 + 189 | diag, json, config, std | keep | - | - |

## Crates, phase 2 (api and tool cutover)

| Today | Lines | Target | Verdict | Work | Gate before the old path is deleted |
|---|---|---|---|---|---|
| cpl-api | 4,739 | api core + api-edit, api-run, api-doc | rewrite | started on the driver; the tools call only it | `arch.tools-api-only` |
| cpl-facade, cpl-contract | gone | api | delete | done: deleted with the old pipeline (e0ff40be7) | `arch.tools-api-only` |
| cpl-cli | 1,861/444 | cli | rewrite | rebuilt on the api (bab5d12f5: check, run, fmt, lsp); the rest of the commands | `test.cli-commands`, `test.json-schema`, `case.no-cxx` |
| cpl-lsp | 3,192/105 | lsp | rewrite | rebuilt on the api (c08035aa2: protocol core, sync, diagnostics); now also completion, hover, signature help, definition, references, rename, highlights, symbols, folding, formatting and code actions | `case.cursor`, `corpus.completion-replay`, `corpus.hover-types`, `corpus.broken-files`, `counter.edit-work` |
| cpl-wait, cpl-env | 257 + 217 | contest | change | absorb into contest on the api | `test.layout`, `case.multitest-interactive` |
| cpl-contest, cpl-lint, cpl-stress, cpl-doc | gone | contest, lint, stress, doc | rewrite | deleted with the old pipeline (e0ff40be7); rebuilt on the api in phase 2 | contest, lint, stress and doc tests on the api |
| cpl-wasm | 170 | wasm | change (re-plumb only) | api only | wasm size ratchet |
| cpl-fmt | 4,155/29 | fmt | keep | already on cpl-syntax | fmt tests |
| cpl-judge | 1,381 | judge | keep | `judges.toml` is phase 4 | - |
| old pipeline: syntax, check, ir, interp, codegen, prover | gone | - | delete | done: deleted in e0ff40be7 | `case.conformance` on the new pipeline |

## Link against ir.md 5a: known drift (link.md section 2)

| Drift | Where | What closes it |
|---|---|---|
| `Growth::Dispatch` (per-declaration `LIMIT` = 400 instances) carries no call chain, unlike `Growth::Walk` | `cpl-link/src/lib.rs` (`LIMIT`) | a chain kept by `Copies` for dispatch too |
| `Unbuilt::DomainTypeArg`: a fn given its own domain as a type argument is refused, not built | `cpl-link/src/lib.rs` (domain refusal) | building domain type arguments |
| `ConstArg::At` reaching link is an internal error, not a diagnostic | `cpl-link/src/lib.rs` (`ty`) | resolving every const argument before link |
| ir.md 5a's instantiation depth > 64 and layout > 2^31 limits are not built | - | the two limits in link |


## Tests (research/test-inventory.tsv, 3,553 tests)

| Group | Disposition |
|---|---|
| Old-pipeline crate tests (cpl-check, -codegen, -interp, -ir, -prover, -syntax) | delete with their crates; behaviour they pin that conformance lacks becomes cases first (diff their programs against `case.conformance` before deletion) |
| Tool tests (cpl-cli 91 files, cpl-lsp 31, cpl-lint 18, cpl-stress 11, cpl-contest 5, cpl-fmt 4, cpl-wasm 3) | keep as the phase 2 gate; port to api; replay/hover/fuzz tests become the corpus checks |
| cpl-driver tests (25 files) and its txt/tsv lists | replace by cases + long-format status in phase 1 |
| cpl-conform tests | rewrite with cases |
| cpl-next-* unit tests | keep |

## Scripts (72 files) and workflows (13)

- Delete in p1.3: `ci_unstick.py` (referenced by nothing), and `retry.py` / `retry.sh` (no
  retries to hide flakes; drop the ci-checklist line). `guard.py` runs in `.githooks/pre-commit`
  and is replaced by the new hook, not deleted first. The others are reached through a caller
  (the deleted `ci.py` alone ran `skill-prose.py`, `review-check.py`, `grammar-fuzz.py`, ...;
  `justfile` runs `status.py`); each is decided when its caller is replaced in p1.3, and ends
  either named by `suite.declared` or deleted.
- Workflows: `ci.yml` becomes the blocking tier (< 10 min). `full.yml`, `ci-slow.yml`,
  `acceptance.yml`, `debugger-loop.yml`, `writable-from-docs.yml`, `os.yml` and the
  `jetbrains.yml` they called fold into one `nightly.yml` whose failures open debt-ledger rows.
  `dreams.yml` stays apart: it queues per push and holds edge (`release/shippable.sh`, ci/R41).
  `release.yml`, `bin.yml`, `site.yml` stay (phase 4). `verdicts.yml` is deleted with the old list
  files (its job moves into `ci.yml`'s status comparison).

## Spike: what the switch needs from cpl-driver's facade (step 4)

Of the 36 top-level `cpl_facade::` names tools use, cpl-driver's facade has 13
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
