# Infra design: landing, CI, releases

| | |
|---|---|
| Kind | Design |
| Owner | infra |
| Describes | `xtask/src/{check,land}.rs`, `.githooks/`, `.github/workflows/`, `web/public/install.{sh,ps1}` |

How the machinery between a commit and a user is built: what each part
does, what it hands on, and the rules every change keeps. What infra must
be good at is its charter, `handbook/domains/infra.md`; the rules are in
`handbook/guidelines/ci-checklist.md`.

## A commit's path to a user

1. **Commit.** The `pre-commit` hook runs in seconds: the public-history
   scan (`scripts/guard.py`), rustfmt on staged Rust, the docs checks
   (`scripts/test_check_handbook.py`, `scripts/test_justfile.py`) and
   `cargo xtask arch`. Before committing, `cargo xtask check` is the local
   gate: arch, rustfmt, clippy and the tests of the crates the change
   affects (`affected` in `xtask/src/check.rs`), with a 60 s budget.
2. **Land.** `cargo xtask land` rebases onto origin/main, runs
   `cargo xtask arch --base origin/main` and pushes. It runs no test, so it
   takes seconds, and refuses a dirty tree.
3. **CI.** Each push to main runs `ci.yml` (blocking, at most 10 min: arch,
   fmt and clippy, fast tests, conformance), restoring a `target/` cache
   that `scripts/ci-mtime.sh` makes reusable by backdating unchanged files.
   `nightly.yml` runs the slow suites of `tests/suites.toml`.
4. **After CI.** Per-commit status, culprit naming and the stall alert are
   **missing**: their workflows went with the old pipeline. A red is bisected
   with `cargo xtask bisect`.
5. **Release.** **missing**: `release.yml` went with the old pipeline, so until
   distribution is rebuilt (`plan/next/design/distribution.md`) `cpl` is
   built from source with `cargo install --path crates/cpl-cli`.

# Reference

## Parts

| Part | Path | What it does |
|---|---|---|
| Gate | `cargo xtask check` (`xtask/src/check.rs`) | arch, rustfmt, clippy and the affected crates' tests, with a 60 s budget; `cargo xtask full` runs the whole front-end suite in the background. |
| Test selection | `affected` in `xtask/src/check.rs` | Changed paths to the crates they reach and their dependents. |
| Landing | `cargo xtask land` (`xtask/src/land.rs`) | Rebase on origin/main, arch against it, push; timing it is **missing**. |
| Hooks | `.githooks/{pre-commit,commit-msg}`, `scripts/install-hooks.sh` | The commit hook; the `area: summary` subject check. |
| Public-history hygiene | `scripts/public-hosts.txt`, `scripts/guard.py`, run by the commit hook | Added lines link only listed hosts; no secret patterns, home paths or local sensitive words. |
| Main CI | `.github/workflows/ci.yml` | The sharded fast gate, editors, CLI on 3 OSes, acceptance and differential checks, the corpus audit, the site build. |
| Nightly CI | `.github/workflows/nightly.yml` | The slow suites of `tests/suites.toml` (tier N), off the blocking path. |
| Dreams | **missing** | `dreams.yml` went with the old pipeline, and `scripts/corpus.py`'s dream mode calls `cpl build`, which cpl-cli no longer has. |
| After CI | **missing** | Per-commit status, culprit naming and the stall alert went with the old pipeline; `cargo xtask bisect` names a culprit by hand. |
| Release | **missing** | No release workflow until distribution is rebuilt (`plan/next/design/distribution.md`). |
| Installers | `web/public/install.sh`, `web/public/install.ps1`; tested by `crates/cpl-cli/tests/toolchain.rs` | Pick the target, read `latest.json`, verify sha256, unpack into `~/.cpl/toolchains/<id>/`, launcher at `~/.cpl/bin/cpl`. |
| Site deploy | `.github/workflows/site.yml`, `scripts/build-wasm.sh` | Builds `web/` and the playground's wasm, deploys the Worker, smoke-tests the live pages. |
| Pins | `rust-toolchain.toml`, `mise.toml`, `justfile`, `uv.lock`, `pnpm-lock.yaml` | One version per tool, one name per task. |

## Invariants

The rules each change keeps are `ci/R1` to `ci/R24` in
`handbook/guidelines/ci-checklist.md`. The structural ones:

- Landing never runs a gate; CI checks every tip that reaches the front of
  the queue (ci/R7).
- A cache hit can never hide a change (ci/R16).
- No test is weakened or removed to go green; slow tests move tiers (ci/R13).
- Workflows grant only the permissions they use and never run
  `pull_request_target` (ci/R24).
- Release archives rebuild from the commit (`SOURCE_DATE_EPOCH` is the
  commit time).
