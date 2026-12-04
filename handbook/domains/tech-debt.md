# Tech-debt

| | |
|---|---|
| Kind | Domain charter |
| Owner | tech-debt |
| Status | Active |
| Describes | `scripts/check-handbook.py`, `plan/domains/tech-debt/` |

The tech-debt domain keeps the codebase simple enough that an everyday
change touches one obvious place. It measures the shape of the code, makes
every measure of debt shrink-only, reviews what other domains land, and
builds the checks that hold every domain to its own quality promises. If
you have added a std method or a lint and found exactly one place to put
it, that was this domain's work.

## What good looks like

A contributor adds a std function. They write it in `std/`, with doc
examples, and nothing else: the checker, the interpreter, the C++ back end
and the editor all pick it up, because none of them knows std functions by
name. Their commit runs one gate. If it copies a function body that exists
elsewhere, or adds a crate dependency the architecture doesn't allow, the
gate says so with the exact file and line. If the commit also changes saved
expected output, the hourly review reads why.

A week later the codebase is a little smaller than it was: one interpreter
engine instead of two, one output comparison instead of three, and the
counts that measure each of these can't rise again.

## How it fits together

- **The debt ratchet** (**missing**: the debt ratchet that counted it was deleted) measures structural
  debt from the tree: tree-walker fallbacks, std names matched in the
  compiler, duplicated function bodies, files over the size cap, crate
  edges, skip lists. Each count is compared with a baseline that may only
  go down. It runs inside the normal gate, so there is no separate step.
- **Accountability checks** grade the other domains' quality registers:
  every row must name a real check, rules cite their guideline, escaped
  bugs are traced to the row that should have caught them, and mutation
  testing shows whether a suite catches the bugs it claims to.
- **Reviews** read what landed: hourly for duplicated mechanisms and
  privilege by name, and a cold read of each domain's design every few
  hours. Findings go to the owning domain, which fixes the cause.
- **Cross-domain moves** that no single owner can make, such as deleting a
  duplicate mechanism used by four crates, land here as one change.

## How we know it is good

The counts in `arch-allow.toml` (`cargo xtask arch`) go down over time
and never up, and the near-duplicate and re-derivation detectors find
little that is new. The weakest areas today are the second interpreter
engine, which still runs part of every traced program; std functions the
IR lowers by name; and the register rows across all domains that name no
check yet.

## Where to start

- **A ratchet failed on your commit:** run the command it prints
  (`--list <name>`) to see each entry; fix the cause, or lower the
  baseline if you removed debt.
- **Adding a new kind of check:** read `handbook/process/quality.md`, then
  add a counter to **missing** (the deleted debt ratchet) with a test in
  the deleted debt ratchet's tests (**missing**).
- **Finding where a fact or job lives:** `handbook/design/sources-of-truth.md`.

# Reference

## Scope

Owns:

- **missing** (the deleted debt ratchet) and its baselines: every shrink-only count of
  structural debt, and the detectors that run inside it.
- the deleted debt ratchet's tests (**missing**): the ratchet's own tests.
- `scripts/check-handbook.py`: the outsider-writing check for the handbook.
- `handbook/process/quality.md`, `handbook/design/overview.md`,
  `handbook/design/sources-of-truth.md`.
- The accountability checks: register rows name real checks, skip and
  allowlist sizes only shrink, commits that change expected output together
  with code are flagged, mutation scores, and the escape log.
- Cross-domain moves that no single owner can make, such as splitting a
  file over the size cap or deleting a duplicate mechanism, landed as one
  announced commit.

Does not own:

- Any crate's behavior. A structural fix inside a crate is agreed with that
  crate's owner, who keeps it.
- Language semantics (`spec/`), the stdlib's API, or performance budgets.
- The gate's tiers and time budgets (infra). This domain adds no new gate:
  every detector runs inside the existing ratchet.

## Interfaces

Provides:

- `cargo xtask arch`: fails when any count in `arch-allow.toml` rises above
  its baseline, commit by commit; `--fix` lowers a count that fell. It runs
  in the commit hook. The debt ratchet's other counts are **missing**.
- A burn-down of every count, published to `plan/domains/tech-debt/`.
- A cold review of landed diffs: duplicated mechanisms, one-off special
  cases, single-use helpers and layering breaks, each fixed or sent to its
  owner.

Needs:

- Each domain: a quality register in its charter whose rows name real
  checks, and a fix to its suite, not only to the bug, when a bug escapes.
- Compiler: the shared check session, the intrinsics table and the VM work
  that the ratchets measure progress against.
- Infra: the ratchet stays in the fast gate.

## Quality register

Each row is one attribute this domain must be high on, the metric, the
strongest mechanism that enforces it, and the check that runs it. `missing`
means no real check exists yet. Targets and current numbers are in
`plan/domains/tech-debt/metrics.toml`.

| Attribute | Metric | Mechanism | Check |
|---|---|---|---|
| One engine runs programs | Statements the tree-walker runs, kinds of VM fallback | Re-architecture: delete the tree-walker; meanwhile a shrink-only fallback list | `crates/cpl-cli/tests/trace_goldens.rs` `tree_walker_fallbacks_only_shrink`, **missing** (the deleted debt ratchet's `vm_fallbacks`, `tree_walker`) |
| No stdlib privilege by name | Std names matched in the checker, IR, lints and backend | Re-architecture: an intrinsics table; meanwhile ratchets | `cargo xtask arch` (`std-names` in `arch-allow.toml`) |
| One home per mechanism | Near-duplicate and duplicate fn bodies across crates | Ratchet with a detector | **missing** (the deleted debt ratchet's `near_dup_fns`, `dup_fn_bodies`, `lint_dup_helpers`) |
| Consumers use checker facts, not their own | Re-derivations of types or facts outside the checker | Ratchet with a detector | **missing** (the deleted debt ratchet's `consumer_rederived`) |
| One analysis per process | Query databases built outside the shared session | Re-architecture: one check session; meanwhile a ratchet | **missing** (the deleted debt ratchet's `own_databases`) |
| Layering holds | Crate edges not in the allowed list, layer violations | Gate on new edges | `cargo xtask arch` (`arch-deps` in `arch-allow.toml`) |
| Files stay readable | Rust files over the size cap or within 5% of it | Ratchet | `cargo xtask arch` (`file-lines` in `arch-allow.toml`) |
| One entry point per job, same result everywhere | CLI, editor and playground disagreeing on check, fix, run or trace | Differential tests | `crates/cpl-wasm/tests/parity.rs`, `crates/cpl-cli/tests/lsp_parity.rs` |
| Generated C++ copies only when a reason requires it | Deep copies and `std::function` in emitted C++ | Ratchet | **missing** (the deleted debt ratchet's `cpp_deep_copies`, `spec_required_copies`, `cpp_std_functions`), `crates/cpl-cli/tests/read_only_copies.rs` |
| Side effects behave the same in both engines | Corpus variants whose interpreter and C++ output differ | Generated differential variants | **missing** (the deleted debt ratchet's `diff variant/*` run) |
| The ratchet measures what it claims | Ratchet unit tests | Hand-written suite | the deleted debt ratchet's tests (**missing**) |
| Script tests run somewhere | Python test files no gate runs | Ratchet | `cargo xtask arch` (arch.no-dead) and suite.declared |
| Docs point at code that exists | Paths named in architecture docs that are gone | Ratchet | `cargo xtask arch` (`doc-dead-scripts`) and `scripts/test_justfile.py` |
| Handbook reads for an outsider | Shared-history phrases, commit hashes | Lint | `scripts/check-handbook.py` |
| Skipped tests don't grow | Ignored Rust tests, pending tests | Ratchet | **missing** (the deleted debt ratchet's `rust_ignore`, `pending_tests`) |
| Corpus tests are generated, not committed | Files committed under `corpus/problems/*/tests/` | Ratchet, and the commit tier refuses a new one (problem-packages/R9) | **missing** (the deleted debt ratchet's `corpus_test_files`), the deleted `check.sh` (**missing**) |
| Allowlists, skip markers and lists of known differences don't grow | Entries across every such list | Ratchet | **missing** (the deleted debt ratchet's `skip_lists`) |
| Every register row names a real check | Rows naming no existing test, command or job, per domain (shown in `plan/STATUS.md`) | Ratchet per domain | **missing** (the deleted debt ratchet's `register_rows_by_domain`) |
| Every rule has one home | Lints and gates citing no handbook rule | Ratchet at 0 ([quality.md](../process/quality.md#rules-live-in-guidelines)) | **missing** (the deleted debt ratchet's `uncited_rules`) |
| Expected output changes for a reason | Commits that edit expectations and code together | Post-land detector, read in the hourly review | **missing** (`expectation-edits.py` was deleted) |
| Suites catch the bugs they claim to | Mutation score of `cpl-check` and `cpl-lint` suites | Mutation testing on the code each change touched | `scripts/mutation-score.py` |
| Escaped bugs fix the suite | Escapes whose suite isn't fixed, or that name no register row | Escape log, checked by a count | `plan/escapes.toml`, **missing** (the deleted debt ratchet's `escapes_open`) |
| Every feature works in every tool | Syntax forms that some tool's suite never runs | Generated form-by-tool matrix (compiler-changes/R12); std items not yet in it | `crates/cpl-cli/tests/tool_matrix.rs` |
| Every builtin with two engine paths agrees at its edges | Built-in members that disagree between the interpreter and sanitized C++ on empty, extreme or repeated values | Generated differential cases from the member catalog; known bugs in `KNOWN_EDGE_DIFFERS` | `crates/cpl-cli/tests/differential.rs` (`builtin_members_agree_between_interp_and_sanitized_cpp_at_the_edges`) |
| Stdlib privilege gone, not hidden | Std names the compiler, backend or lints match by string | Shrink-only ratchets now (compiler-changes/R1); re-architecture target: std builds as a user library | `ir_builtin_names`, `prelude_privilege`, `backend_std_names`, `lint_std_names` |
| Facts are generated, not written twice | Hand-kept files listing most of the lints, crates or std modules | Ratchet ([sources-of-truth.md](../design/sources-of-truth.md#never-written-twice)); metrics and std items are not yet counted | **missing** (the deleted debt ratchet's `written_twice`) |
| Generated files are fresh | Committed generated files that differ from regenerating them | Regenerate and diff in the gate | `just gen` (`scripts/gen.py`) |
| Decisions stay findable | Decision numbers used twice | Ratchet | **missing** (the deleted debt ratchet's `decision_dup_numbers`) |
| No dead language era | References to the removed 0.2 edition | Ratchet | **missing** (the deleted debt ratchet's `edition_refs`) |
| No unfinished std | Std functions whose body is a stub | Ratchet | **missing** (the deleted debt ratchet's `stdlib_todo`) |
| Dead code is deleted | `allow(dead_code)` attributes; items no caller reaches are not yet counted | Ratchet | **missing** (the deleted debt ratchet's `dead_code_allows`) |
| Suites cover the code they own | Line, region and function coverage of each crate, by its own tests and by all | Case reach per crate reported nightly, not ratcheted; own-test coverage not reported | `cargo xtask coverage`, `.github/workflows/nightly.yml` (`coverage`) |
| Tests are deterministic | Tests that pass and fail on the same tree | Rerun-on-fail detector: every red main test is rerun at the failing commit and reported flaky if it passes; reported, not yet counted | `cargo xtask health` for cases; for tests **missing** (`culprit.py` was deleted), `.github/workflows/culprit.yml` |
| Few, vetted third-party crates | Third-party packages in `Cargo.lock` | Ratchet: a new one fails the gate until `--update` and a `decisions.md` line | **missing** (the deleted debt ratchet's `external_crates`) |
| An everyday change touches one obvious place | Files, crates and minutes for a cold agent on a fixed change | Process: cold change-cost probes | process |
| Landed diffs add no new debt | Duplicates, special cases, single-use helpers per review | Process: hourly review of landed diffs | process |

## Suites and tools

| Tool | Catches | Run |
|---|---|---|
| Debt ratchet | Any structural count rising above its baseline | `cargo xtask arch`; the counts it doesn't hold are **missing** |
| Ratchet tests | A detector miscounting | **missing** (the debt ratchet's tests were deleted with it) |
| VM fallback list | A program part newly running on the tree-walker | `cargo nextest run -p cpl-cli --test trace_goldens` |
| Walked-statement counts | Tree-walker statements, including inside fallbacks | `CPL_VM_STATS=1 cpl run ...` |
| Entry-point parity | CLI and playground disagreeing | `cargo nextest run -p cpl-wasm --test parity` |
| Handbook check | Text only its writer can follow | `python3 scripts/check-handbook.py` |
| Mutation score | Code changes no test notices | `python3 scripts/mutation-score.py -p cpl-lint --since <rev>` |
| Expectation edits | Commits that change saved output beside the code that makes it | **missing** (`expectation-edits.py` was deleted) |

A count goes down by fixing the cause and re-recording the baseline in the
same commit. A count never goes up: a change that needs more first removes
the same amount elsewhere, or records why in `decisions.md`.

## Invariants

- Back ends read the IR, never the checker or the syntax tree.
- No Rust file grows past 2,000 lines unless the ratchet's allowlist names it,
  and the allowlist only shrinks.
- A migration deletes what it replaces; a bridge left behind is listed as debt.
- Raising a ratchet's baseline needs a `decisions.md` entry saying why.

## Cold reviews and probes

A reader who hasn't seen the work scores each lane's recent commits
(`git log --grep 'Domain: <lane>'`) from 1 to 5 on five questions:

1. **Right home.** Each change lives in the crate that owns the concept, with
   no special case for a std name.
2. **One way.** It reuses the existing mechanism instead of adding a second
   walker, analysis, catalog or copy.
3. **Local next change.** The next everyday change here takes one place.
4. **Legible cold.** A newcomer explains the module in five minutes from its
   names, the design docs and its doc comments.
5. **Finished migration.** It deletes what it replaces.

Change-cost probes give the same questions a number. A cold agent makes a
fixed change and we record the files, crates and minutes it took and where it
got stuck. Findings go to the owning lane.

| Probe | Questions | Fixes go to |
|---|---|---|
| P1 Add a std method with a doc example | 1, 3 | stdlib, compiler |
| P2 Add a diagnostic code with a fix-it | 2, 3 | diagnostics |
| P3 Add a lint with its test | 2, 3, 4 | lint-fmt |
| P4 Add an LSP hover field | 2, 3 | tools |
| P5 Explain a random module from the design docs alone | 4 | owning lane |

## Changes

- 2026-11-23: first draft, folding in the stable parts of
  `plan/domains/tech-debt/README.md` and `ARCHITECTURE.md`.
- 2026-11-23: prose overview first; scope, interfaces and register under Reference.
- 2026-11-23: invariants, the review rubric and the probes moved here from the plan folder.
