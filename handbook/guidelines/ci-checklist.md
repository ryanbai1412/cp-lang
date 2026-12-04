# Landing, CI and releases: checklist

| | |
|---|---|
| Kind | Checklist |
| Owner | infra |
| Applies to | `cargo xtask land`, the gate, CI workflows, releases |

Every rule for landing, CI and releases, with a stable id. The ideas behind
them are in [ci.md](ci.md). Gates and register rows cite these ids
(`handbook/guidelines/ci-checklist.md#cir3`).

## Landing

### ci/R1

Landing never waits on a person or a blocking pre-merge check.
*Why:* a lane that waits ships less. *Example:* `cargo xtask land` rebases
and pushes, with no review step. *Enforced by:* `cargo xtask land` itself; review.

### ci/R2

`cargo xtask land` takes under 30 s at p95.
*Why:* lanes land many times an hour. *Example:* `land: pushed <sha> to
origin main in 7s`. *Enforced by:* **missing**: nothing times `cargo xtask land` since `land_stats.py` was deleted.

### ci/R3

The commit tier runs only what the staged paths can affect, and every path
maps to a selection.
*Why:* an unmapped path falls back to the whole fast gate and blows the
budget. *Example:* a `handbook/` edit runs only the handbook checker.
*Enforced by:* `affected` in `xtask/src/check.rs`, which `cargo xtask check` and
`cargo xtask test` run.

### ci/R4

The local gate (`cargo xtask check`) has a 60 s budget; past it, it warns
and lets the work through.
*Why:* a slow hook costs every lane; CI runs the rest. *Example:*
`check: ... (budget 60s; over budget: a scaffold bug, say so in the commit)`.
*Enforced by:* `BUDGET_S` in `xtask/src/check.rs`.

### ci/R5

Every commit names its domain in a `Domain:` trailer and has an
`area: summary` subject.
*Why:* culprit routing and per-lane metrics read them. *Enforced by:*
`.githooks/commit-msg`.

### ci/R6

No added line carries a secret, a home path or an unlisted host.
*Why:* history is public. *Example:* a host must be in
`scripts/public-hosts.txt`. *Enforced by:* the staged scan in
`scripts/guard.py`, run by `.githooks/pre-commit`.

## CI

### ci/R7

A running main CI run is never cancelled by a newer push; the newest tip
waits and runs next.
*Why:* a run that keeps getting cancelled never answers. *Enforced by:*
`concurrency` in `.github/workflows/ci.yml`.

### ci/R8

Every long CI step has a `timeout-minutes` cap.
*Why:* a hung step holds main's only run slot. *Example:* the site `Build`
step stops after 8 minutes. *Enforced by:* review (a lint is missing).

### ci/R9

A job that blocks nothing runs outside `ci.yml`.
*Why:* it holds the run open and delays the next tip. *Example:* wall-clock
budgets run in `ci-slow.yml`. *Enforced by:* review.

### ci/R10

Each commit's `ci/covered` status says whether a finished run covered it.
*Why:* most commits never get a run of their own. *Enforced by:*
**missing**: `commit_status.py` and its workflow were deleted.

### ci/R11

A red main gets a named culprit: read the log first, bisect only when that
fails, and verify on a fresh `origin/main` build.
*Why:* wall-clock time to a fix is what matters. *Enforced by:*
`cargo xtask bisect` when the log doesn't name it; process. The
culprit workflow is **missing**.

### ci/R12

The culprit's lane fixes forward; if main is still red 20 minutes after
they hear, infra reverts.
*Why:* a red main hides the next break. *Enforced by:* process.

### ci/R13

A test is never weakened or deleted to turn main green; a slow test moves
to `--full`.
*Why:* a green badge over a hole is worse than red. *Enforced by:*
review; the count of ignored tests is **missing** since the debt ratchet
was deleted.

### ci/R14

Tests are deterministic, and their time limits hold on a loaded 4-core
runner.
*Why:* a false red costs everyone a triage. *Example:* a conformance case
that needs longer sets `// timeout: 120`. *Enforced by:* the harness
timeouts; review.

### ci/R15

Generated files never block a commit; CI's `regen` job rewrites them.
*Why:* regeneration races with other lanes. *Enforced by:* `scripts/gen.py
--check` (warns), the `regen` job.

### ci/R16

The CI caches (`target/`, C++ objects, check results) are keyed so a hit
can never hide a change.
*Why:* a stale cache makes a red look green. *Enforced by:*
for `target/`, `scripts/test_workflows.py` (ci/R32, ci/R38); the C++
object and check-result caches went with the old pipeline.

## Rollouts

### ci/R17

After any change to landing, hooks or CI, check with the lanes 5 to 15
minutes later, compare commits per 15 minutes with the hour before, and
revert if they are worse off.
*Why:* throughput comes before a green badge. *Enforced by:*
process (no measurement since `devex_stats.py` was deleted).

### ci/R18

Each lane spends under 5% of its time on landing, CI and tooling.
*Enforced by:* nothing since `devex_stats.py` was deleted (**missing**).

## Releases

### ci/R19

Edge ships at least hourly from the newest main commit whose shipping
checks pass, even when unrelated jobs are red.
*Enforced by:* **missing**: there is no release workflow until distribution is
rebuilt (`plan/next/design/distribution.md`).

### ci/R20

Stable ships only from a fully green commit, and only when Ryan decides.
*Enforced by:* the stable path of `release.yml`; process.

### ci/R21

Installers verify every download against `SHA256SUMS`, and each release is
install-smoked on Linux, macOS and Windows.
*Enforced by:* `web/public/install.{sh,ps1}`, `release.yml` `install-smoke`.

### ci/R22

The browser build matches the native compiler.
*Why:* the playground must not disagree with `cpl`. *Enforced by:*
`scripts/build-wasm.sh`, the site build job.

## Changes

- 2026-11-23: first version, from the infra charter and landing process.

### ci/R23

An open "main CI stalled" issue exists exactly while no main run has
finished in 30 min, edge is over 2 hours old, or cp-lang.org has served a
commit over 2 hours old while a newer one passed its site jobs.
*Why:* a stuck queue or a stale edge is silent otherwise, and every lane
lands blind until someone notices. *Example:* a hung job holds main's run
slot for 40 min; the issue opens at 30 and closes when the next run ends.
*Enforced by:* **missing**: the watchdog script and workflow were deleted.

### ci/R24

Each workflow and job grants only the token permissions it uses, and no
workflow runs on `pull_request_target`.
*Why:* a workflow that runs untrusted code with a write token can push to
main or publish a release. *Example:* `commit-status.yml` gets
`statuses: write` and nothing else; only the release publish job gets
`contents: write`. *Enforced by:* **missing**; review of `.github/` changes.

### ci/R25

Each thing main ships (edge, the site) goes out from the newest commit whose
own jobs passed, not only after a fully green run.
*Why:* at the landing rate most runs are superseded or red on an unrelated
job, so waiting for a full green run holds shipping for hours. *Example:* a
red interpreter test doesn't stop the site deploying from a commit whose
`site build` and `site browser tests` passed. *Enforced by:*
for the site, `scripts/site-deployable.sh` (which skips
superseded runs, so it stays inside the API rate limit; `scripts/test_workflows.py`).

### ci/R26

Edge ships from the newest main commit that passes the release build and
its archive and installer smoke tests, and whose CI shipping jobs are no
worse than at the last shipped edge.
*Why:* requiring every shipping job green held edge for 7.5 h behind reds
unrelated to what users install, while a regression against the last edge
is exactly what must not ship. *Example:* a conformance part red at edge and
still red now doesn't block; a `cli` job green at edge and red now does.
*Enforced by:* **missing**: there is no release workflow until distribution is
rebuilt (`plan/next/design/distribution.md`).

### ci/R27

`cargo xtask land` pushes only committed work: it stops on a dirty tree, and never regenerates files from uncommitted changes.
*Why:* a commit whose hook failed leaves its edits uncommitted, and
regenerating from them pushed generated files without their source, so main
went red. *Example:* the hook rejects a stdlib fix; `cargo xtask land` then
says "uncommitted changes in ...; commit or stash them, then land".
*Enforced by:* `refusal` in `xtask/src/land.rs`, tested by
`a_dirty_tree_is_named_not_called_a_conflict`. Refusing when nothing is
ahead of main is **missing**.

### ci/R28

Every GitHub Actions job sets `timeout-minutes`.
*Why:* an uncapped job runs for GitHub's 6 h default, and on main it holds
the run slot so no later commit gets a result; a hung Windows CLI job held
main for 18 min before it had a cap. *Example:* a new `lint` job without
`timeout-minutes: 10` fails `test_every_job_has_a_timeout`.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R29

The blocking `vscode` and `neovim` jobs run on Linux, macOS and Windows,
and `cli` on macOS and Windows next to the Linux gate. No ci.yml job is
marked `continue-on-error`: an outage check (edge installable) reports from
the watchdog instead.
*Why:* contestants install on all three, and a path, CRLF or clipboard bug
on one OS ships silently when only Linux blocks. *Example:* dropping
`windows-latest` from `cli`, or making it informational, fails
`test_blocking_jobs_cover_every_os`.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R30

A shrink-only list never fails main because an entry got fixed: the check
drops the entry itself and says to commit the shorter list.
*Why:* a fix in std made a listed doc example run, `gen-ref` failed the site
build on it, and cp-lang.org went 4 h without a deploy; failing on a
regression is the list's job, failing on an improvement only stalls
shipping. *Example:* a conformance case listed as failing starts passing;
the run passes, prints the case it dropped, and the next commit there
carries the shorter list.
*Enforced by:* `crates/cpl-conform` (newly passing cases print, never fail).

### ci/R31

Every failure `cargo xtask check` and the commit hook report says what to do next: the command to
rerun, the fix, or where the finding above names it.
*Why:* a lane that sees only "tests failed" spends minutes finding which
check failed and how to reproduce it, and that time counts against the 5%
devex budget. *Example:* `fail "tests failed"` fails
`test_every_gate_failure_says_how_to_fix_it`; `fail "tests failed; rerun:
cargo nextest run -p cpl-check"` passes.
*Enforced by:* **missing**: its test went with `check.sh`; review.

### ci/R32

A cached `target/` records the commit it was built at (`target/.ci-sha`) only
when the job that built it passed; a red job saves it with the base it
restored.
*Why:* `scripts/ci-mtime.sh` back-dates every file unchanged since that
commit, so cargo trusts the artifacts. A job that failed before compiling a
changed crate, saved as built at HEAD, made every later run reuse a stale
`cpl-lint` build script and fail on a `lint.toml` key main already accepted.
*Example:* the clippy gate fails at check; its cache is saved with the old
`.ci-sha`, and the next run rebuilds what changed since then.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R33

Every archive a release publishes carries a Sigstore build-provenance
attestation from the `sign` job in `.github/workflows/release.yml`.
*Why:* `SHA256SUMS` proves a download matches the release, not that the
release came from this repository's workflow; an attestation ties each
archive to the commit and workflow that built it, with no key to leak.
*Example:* `gh attestation verify cpl-aarch64-apple-darwin.tar.gz -R
ryanbai1412/cp-lang` passes for an edge archive; a rebuilt or swapped one
fails.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R34

A test that asserts a wall-clock bound under 5 s is listed in
`WALL_CLOCK_TESTS` in `ci.py`, so it runs only in the
non-blocking timing job and `--full` (decision 225).
*Why:* a busy hosted runner can be several times slower than a laptop, so a
50 ms budget in a blocking tier fails main with no code change and the red
does not reproduce locally. Bounds of 5 s or more guard against hangs, and
those may block.
*Example:* a new `assert!(t.elapsed() < Duration::from_millis(50))` in
`crates/cpl-lsp/tests/` fails
`test_every_short_timing_budget_is_kept_out_of_the_blocking_tiers` until its
test is listed.
*Enforced by:* **missing**: `ci.py`, its list and their test were deleted with
the old pipeline.

### ci/R35

**Tests run once: no retries.** A test partition runs nextest without
`--retries`, so a flaky test fails the run on its first failure.
*Why:* a retry that passes hid each flake while main stayed green, and even
`--flaky-result fail` spends a second run on it; the audit's target for test
retries and flaky tests is 0. Failing on the flake makes its owner fix it.
*Example:* a test that races a temp file fails its partition; its owner
reruns it with `cargo nextest run -E 'test(<name>)'` and fixes the race.
*Enforced by:* **missing** since the debt ratchet's `ci_retries` (hard zero) was
deleted; it
counts any `--retries` outside `scripts/retry.sh` and `scripts/retry.py`.

### ci/R36

Every contributor task has one command: each `cargo xtask` command in
infra's "Suites and tools" table is one `cargo xtask` lists, each script there
runs from a `just` recipe, every recipe has a comment that `just --list`
shows, and every `just <name>` a live doc names exists. So does every
`scripts/...` path, `xtask <command>` and `cpl <command>` a live doc names: a
file, a command `cargo xtask` lists, or a `cpl` command cpl-cli builds
(`help.rs`) or the CLI spec's command table designs (`spec/tools/cli.md`).
Where nothing replaces a dead one, the doc says **missing**. Worklogs,
`decisions.md`, `CHANGELOG.md` and notes folded into the handbook are
history, not live docs. `arch-allow.toml`'s `doc-commands` counts hold the
dead names not yet fixed, per doc, and only go down.
*Why:* a contributor who has to find a script's path and its interpreter
(`python3`, `uv run`, a shell script) loses minutes per task, and a doc that
names a recipe nobody defined sends them nowhere.
*Example:* adding a `foo_stats.py` script to the table without a `foo-stats`
recipe fails the commit hook with `handbook/domains/infra.md: give each
script a justfile recipe`; a page naming the deleted
`check.sh` by its path fails `cargo xtask arch` with `[doc-commands]`.
*Enforced by:* `cargo xtask arch` (`doc-commands`, check doc.commands) for
the names docs use; `scripts/test_justfile.py` for the recipes and the table's
scripts. Both run in `.githooks/pre-commit`.

### ci/R37

CI compiles the workspace test binaries once per run: `tests (build)` packs
them with `cargo nextest archive`, and every `tests (hash:N/M)` shard runs
that archive (`CPL_NEXTEST_ARCHIVE`) without restoring a target/ or
invoking the compiler.
*Why:* six shards that each compiled the same binaries spent about 2.5 min
apiece before their first test, which kept main CI far from its 3-minute
target and cost one runner-hour every few runs.
*Example:* adding a `Restore target/` step or a `cargo build` to the `tests`
job fails `test_the_workspace_tests_compile_once`.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R38

Every workflow sets Rust up through `.github/actions/setup-rust`: the pinned
toolchain, the cargo caches and, with `target:`, the target/ that ci.yml
saves under `TARGET_KEY: target-ci-v2`, re-stamped by `scripts/ci-mtime.sh`.
*Why:* 20 hand-copied setups had drifted: ci-slow and culprit still
restored `target-ci-v1`, which nothing has saved since the key moved to v2,
so both rebuilt the workspace from scratch.
*Example:* a job that runs `rustup toolchain install` itself, or a
`TARGET_KEY: target-ci-v1`, fails
`test_every_workflow_sets_rust_up_through_one_action`.
*Enforced by:* `scripts/test_workflows.py` (suite `workflows`, nightly).

### ci/R39

A touched path runs its owners' slice first: `SLICES` in
`affected.py` named the tests (e.g. `std/` runs cpl-lint's
`corpus_warnings_only_go_down` and the trace goldens), and a slice whose
slowest test takes over 20 s fails the commit.
*Why:* the commit tier is cut at 25 s, so a `std/` commit spent it on clippy
and never reached the lint test it can break; main went red on it twice in
30 minutes. *Example:* a std edit that raises L0550 fails
`touched-path slices: vm-trace corpus-warnings`.
*Enforced by:* **missing**: `affected` in `xtask/src/check.rs` picks crates, not
slices.

### ci/R40

The commit tier refuses only the reds a change brings: when its nextest
fails, `scripts/new_reds.py` reruns each failing test at the base (cached
per base tree) and refuses only a test that passes there. A test red at the
base too prints `pre-existing red, owner <lane>` and goes to main's culprit
job.
*Why:* Perf C's fix for 12 of 16 differential shards, and the compiler and
wasm lanes' cuts, were refused for 4 tests already red on clean main; a red
main then blocked the very fixes that would turn it green. Nothing is
skipped: every test still runs, and a new red still refuses.
*Example:* with `cpl-codegen tests::only_the_runtime_a_program_uses_is_written`
red on main, an interp-only cut lands and names it as pre-existing.
*Enforced by:* `scripts/new_reds.py`, which `cargo xtask cases` and
`scripts/corpus.py` run; its test is **missing**.

### ci/R41

A check too slow for `ci.yml` that must still hold main runs in a workflow
of its own, queued one run at a time and never behind an hour-long job, and
the release gate holds edge on its red (**missing** until distribution is rebuilt).
*Why:* the dreams job shared `ci-slow.yml` with 90-240 min suites, so one
run took an hour and all 30 runs in between were cancelled; three dream
reds reached main unseen. *Example:* `dreams.yml`.
*Enforced by:* `scripts/test_workflows.py`; the release half is **missing**.
