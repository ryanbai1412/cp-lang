# Sources of truth

| | |
|---|---|
| Kind | Design |
| Owner | tech-debt |
| Status | Active |
| Describes | `crates/cpl-wasm/tests/parity.rs`, `crates/cpl-cli/tests/lsp_parity.rs` |

Every fact in the code has one owner, and every job has one entry point.
Anything else is generated from the owner or calls the entry point. This
doc lists them and the detector that keeps each one single.

For example, the list of lints exists once, in the lint registry. The
editor's code actions, `cpl lint --list` and the docs page all read the
registry. A second hand-written list would drift, so none is allowed.

## How it fits together

There are three kinds of single source, each with its own check.

- **One entry point per job.** Checking, linting, fixing, running and
  tracing a program each have one function. The CLI, the language server
  and the playground call it and add only presentation. Parity tests run
  each job through every client and compare the results:
  `crates/cpl-wasm/tests/parity.rs` for the playground and
  `crates/cpl-cli/tests/lsp_parity.rs` for the editor. A job with a second
  entry point is a bug in whichever one is newer.
- **Generated, never written.** Where a fact must appear in more than one
  file, such as coverage reports, skill pages or editor keyword lists, one
  file owns it and the rest are generated. `just gen` (`scripts/gen.py`) regenerates
  them all and prints what changed; a committed file that differs from a
  fresh regeneration is stale and fails the gate.
- **Never written twice.** A mechanism, such as comparing output tokens
  or running a statement, lives in one crate, and clients read the
  checker's facts instead of re-deriving them. **missing** (the deleted debt ratchet)
  counts each kind of duplicate, and the counts only go down.

## Replacing a mechanism

1. The new code lands in its target crate, in its target shape.
2. A replacement deletes what it replaces in the same step, once the new
   one passes the old one's tests.
3. A bridge between old and new code is named, with the step that removes
   it.
4. Reuse existing code only when it already has the target shape.
5. No step leaves a ratchet higher.

# Reference

## One entry point per job

Each job, its one entry point, and the domain that owns it.

| Job | Entry point | Owner |
|---|---|---|
| check | `cpl_check::Session`, being built. Until it lands, each client builds its own database, counted by `own_databases` | compiler |
| lint | `cpl_lint::lint_analysis` on the shared analysis | lint-fmt |
| fix | `cpl_ir::fix`, over `cpl_diag::apply_fixes` for the text edits | diagnostics |
| run | `cpl_interp::run_with` | compiler |
| trace | `cpl_interp::observe_on_this_thread`, with `checkpoint::observe_on_this_thread` for runs that take or resume checkpoints | debugger |
| compare output | `cpl_stress::judge::first_difference` | tools |

## Generated, never written

Each generated fact, the file that owns it, and the script that generates it.

| Fact | Owner | Generated into | By |
|---|---|---|---|
| Conformance coverage and rule gaps | the cases in `spec/conformance/` | `spec/conformance/` reports | `scripts/spec-gate.py coverage` |
| Agent skill pages | the spec and the std sources | `skills/` | `scripts/skill-gen.py` |
| Editor language data | the operator table and keyword lists | `editors/vscode/` | `editors/vscode/scripts/language-data.js` |
| Current numbers for each domain | the measuring commands | `plan/domains/<domain>/metrics.toml` | each metric's `command` |

## Never written twice

Each kind of duplicate and the counter that detects it.

| Rule | Example of a break | Detector |
|---|---|---|
| A mechanism lives in one crate | Two crates each compare real-number output tokens with their own tolerance | **missing** (the deleted debt ratchet's `near_dup_fns`, `dup_fn_bodies`, `lint_dup_helpers`) |
| Clients read checker facts, never re-derive them | A lint re-computes a type the checker already knows | **missing** (the deleted debt ratchet's `consumer_rederived`) |
| One analysis per process | A tool builds its own query database | **missing** (the deleted debt ratchet's `own_databases`) |
| One engine runs programs | A statement runs on the tree-walker instead of the VM | **missing** (the deleted debt ratchet's `vm_fallbacks`, `tree_walker`), `crates/cpl-cli/tests/trace_goldens.rs` `tree_walker_fallbacks_only_shrink` |
| The stdlib's behavior lives in the stdlib | The IR lowers a std method by its name | `cargo xtask arch` (`std-names` in `arch-allow.toml`) |
| Docs cite code that exists | An architecture doc names a deleted file | `cargo xtask arch` (`doc-dead-scripts`) and `scripts/test_justfile.py` |
| The why is written once: `handbook/language/` explains, `decisions.md` records the call and its reversal, `spec/` states the rule | A sentence of reasoning copied from the handbook into a spec chapter, or a `spec/RATIONALE.md` | **missing** (the deleted debt ratchet's `why_written_twice`) |
| Authority is one sentence: handbook leads design; spec/ is its downstream exhaustive form | A doc ranking `spec/` above the handbook, or a home of the sentence dropping it | **missing** (the deleted debt ratchet's `authority_drift`) |
| A list of lints, crates or std modules is generated or points at its source | A guide lists 36 std modules and misses the six added after it | **missing** (the deleted debt ratchet's `written_twice`) |

## Changes

- 2026-11-23: first draft, from `plan/rearchitecture.md`.
- 2026-11-23: overview first, tables under Reference.
