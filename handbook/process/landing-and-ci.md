# Landing and CI

| | |
|---|---|
| Kind | Process |
| Owner | infra |
| Status | Active |
| Describes | `xtask/`, `.githooks/`, `.github/workflows/` |

## From an edit to main

Run `scripts/install-hooks.sh --warm` once per clone to install the hooks
and prebuild the isolated test binaries. During an edit, use
`cargo xtask tests --suggest` for focused commands and the reasons to run
them. Search by name or path with `cargo xtask tests --list completion`.
Search and edits to Rust tests may build test binaries. If compilation
fails, suggestions still include cases, suites and affected packages.
For standard library edits, suggestions include the same six or fewer
models the hook selects by module name and imports. Use
`cargo xtask tests --suggest std-models` to see all matching models.
When no case file changed, the conformance suggestion runs the focused
sample. Both use `cargo xtask cases --check` to compare against
the recorded verdicts and instance counts without rewriting them.
A missing time means there is no local JUnit or case timing for that test.

For standard library, checker or ownership edits, run
`cargo nextest run -p cpl-cases-bin --test std_clean` to check every
standard library function, including bodies the selected models never call.
This check runs on main and is optional locally.

For changes to diagnostics or the mutation sample, the optional `diag.rules`
suggestion checks each rule against a known violation and replays the
sample, habit programs and catalogue triggers. The sample uses the corpus
revision pinned in `tests/mutations.toml`. Editing a port in the working
tree leaves that sample frozen.

1. Run the focused tests. Use `cargo xtask cases --changed` for changed
   cases and add `--cxx` for emitter or runtime edits. Review any ledger diff.
2. Stage the intended change and commit. The hook checks an isolated copy
   of the index. It refreshes generated status, scans for private data,
   checks architecture and formatting, runs Clippy on touched crates and
   tests affected crates and smoke cases. For edited conformance and
   driver programs, `cargo xtask tests --check-editor` checks diagnostics,
   name resolution and session agreement on those exact cases.
   When a change only adds conformance cases and updates their ledgers,
   the hook runs those checks, the changed cases with C++, smoke cases
   and work counters. Edits to existing cases also run driver unit tests
   because some are fixtures. C++ emitter edits run the API's checked
   and judge build tests. Ownership edits check when indexed values
   keep a list borrowed, including in the segment tree model.
   Ownership and checker edits also verify that guarded borrow, escape
   and sequence errors still reject. Run `cargo xtask tests --check-rejected-ports`
   to repeat the hook's check for new error codes or higher error counts in
   rejected corpus programs. Editing a port or sketch also runs this check
   on both the port and the sketch when present, even if they previously
   passed. The check reads the recorded results without updating them.
   Declaration and trait obligation
   edits check associated types across bounds and supertrait implementations.
   Domain and formatting edits check that generic implementations have
   the bounds needed to print their fields.
   Operator conversion, fold diagnostics, algebra and segment tree edits
   check custom accumulators and distinguish a plain closure (E0706)
   from an operator missing an identity for the element type (E0606).
   Changes to law derivation, the laws library, algebra or segment trees
   replay law checks for functions, traits and structs, including the
   instance counts for broken monoid, group and action laws.
   Function declaration, lexer, parser, IDE, API and editor fixture edits run the golden cursor
   cases. Lexer edits also check which incomplete programs the formatter
   can safely format. IDE, API, LSP and transcript edits replay the native
   protocol transcripts. Standard library source edits also replay them
   because a new trait implementation can change recorded completions
   anywhere in the library. Markdown edits in the README,
   handbook, spec, docs, standard library and site content run the formatter
   check on CP code blocks. Parser, item and checker edits
   also run the diagnostic marker tests. Those edits and changes to
   ownership or diagnostics replay the examples for unimplemented forms
   and the diagnostic examples listed as debt. When a feature starts
   working, the check flags its stale example or debt entry. Checker edits run
   `cargo xtask cases --unbuilt --check` to catch unsupported programs
   turning into incorrect rejections. For standard library edits, the hook
   checks the same summaries, examples and cost labels as the site build
   using `node web/scripts/doc-layout.mjs`. The site runs the examples.
   `cargo xtask tests --check-models` runs up to six additional models
   named for an edited module or importing it. It compares results
   and counters without updating either ledger. `cargo xtask check` previews the
   fast checks on the working copy.
3. Run `cargo xtask land`. It rebases the committed tip on `origin/main`
   in the hook's isolated worktree, checks policy and pushes. It reuses successful
   tests for identical inputs. A competing push triggers a rebase and a
   fresh check. Resolve source conflicts in the editing checkout and retry.

The local target is under one minute warm. Record the slow step on a miss.
`cargo xtask land --list` shows broader suites for optional local replay.
Run `cargo xtask tests --audit` after changing selectors. It compares the
actual nextest partitions with discovery and checks the case inventories.

## After a push

Each workflow finishes its active run and takes the newest waiting tip.
Compiler builds have two slots, each with its own waiting tip.
Read the tested SHA on each result. A superseded pending run has no verdict.

| Workflow | Evidence |
|---|---|
| `ci` | Main health. Architecture, formatting, Clippy, generated files, test coverage audit, Rust tests, corpus, diagnostics, editor sessions, WASM, broad cases and representative C++. Target under four minutes. |
| `conformance` | Every case with sanitized C++ and event comparisons (20 shards of the case lists). Rerun all jobs together if a shard is missing. |
| `edge` and `publish` | Linux (static musl) and macOS for x64 and arm64, plus Windows x64. Each runner installs and smoke-tests its archive outside the checkout. Publish those bytes together as a prerelease. Target ten minutes from push to availability. |
| `site-checks` and `site` | Build once, test the artifact in browsers, smoke-test its preview, promote the worker version and check live pages. |
| `nightly` | Determinism, mutations, fuzzing, coverage, performance budgets and tooling checks. |

The [compiler](release.md) and site ship independently using the latest
complete main conformance report, even when it covers an earlier commit.
Up to 100 distinct cases worse than their recorded
baseline can ship. At 101, hold both until a newer complete result clears
the threshold. Known debt and missing expectations are reported separately.
If main advances, a result more than an hour old holds publication.
For rollback, use the previous tested compiler prerelease or worker version.

## When a job fails

Share the job link, tested SHA and failing case with the recovery owner.
Check the result artifact for a rerun command. For example, use
`cargo xtask cases --cxx std-models/matrix-xor.cp` for a C++ case.
Replay a whole shard with
`CPL_NEXT_SHARD=3/20 CPL_NEXT_CXX=1 cargo xtask tests --ci cases`.
The shard writes results under `target/cpl-driver/shard-3-of-20/`.
Only an explicit `CPL_BLESS=1` lets a shard update the tracked ledgers.
Group repeats across shards and check current main before making a repair.
The recovery owner coordinates one tested fix or targeted revert with the
author and verifies a passing run containing it. Retry infrastructure
failures separately. Investigate the first regression even when releases
can continue.

`arch-allow.toml` records existing violations. Counts may only fall.
Use `cargo xtask arch --fix` after fixing a violation.
