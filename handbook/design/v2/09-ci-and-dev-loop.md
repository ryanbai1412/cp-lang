# 09. CI and the agent dev loop

Goal: an agent spends close to no time on process. The local loop is under
a minute, hooks are seconds, landing is one command, and the checks that
catch slop are static and fast. Slow suites run in CI, sharded, and never
block a local commit.

## Budgets (hard)

| Step | Budget (warm cache) | What runs |
|---|---|---|
| `pre-commit` hook | 3 s | `rustfmt --check` on staged `.rs` files; `xtask arch --staged` (on the staged tree, so unstaged work neither fails nor passes it; no compile); public-history scan on the staged diff (AGENTS.md) |
| `commit-msg` hook | 0.1 s | subject `area: summary`, ≤ 72 chars; nothing else |
| `pre-push` hook | none | removed: CI gates main |
| `cargo xtask check` (local fast gate) | 60 s | arch `--fix` beside the rest; rustfmt and clippy on touched crates; one build of the affected crates' tests (every crate's on a root `Cargo.toml`, `Cargo.lock`, toolchain, `.cargo/` or `arch.toml` edit), then cpl-driver's unit tests (one warm std) and nextest `fast`; nightly times its worst warm case per phase (`check --wall`, check.wall) |
| `cargo xtask land` | 20 s + push | fetch, rebase, `xtask arch --base origin/main`, the suites the change reaches (every plain nextest one in one nextest run, so one scheduler packs their tests over all cores), push; on a push race, rebase and retry 3 times; a conflict only in files a pre-commit gen.toml entry writes is rewritten (`gen.py --resolve`) and the rebase goes on; on the rebased tip the pre-commit gen.toml entries rerun and what they rewrite is amended in, and the hook's checks run again, so a clone without hooks pushes nothing the hook would stop |
| CI `fast` (every push to main) | 8 min wall | below |
| CI `full` (every push to main, non-blocking, cancels superseded runs) | 25 min wall | below |

A step that blows its budget twice in a week is a bug in the scaffold:
fix it (shard, sample, cache) rather than tolerating it.

## Test layout and tiers

- **Unit tests** live next to code (`#[cfg(test)] mod tests`) and use
  `cpl-testkit` (a `Db` built from inline source) or `ir::parse` for
  backend tests. They must run in < 1 s per crate.
- **Integration suites** are files under `crates/cpl-driver/tests/`; each is
  one nextest binary. A suite that takes > 10 s marks its slow part with the
  `slow_` test-name prefix.
- **Conformance** cases stay in `spec/conformance/**.cp` with `.out`/`.err`
  expectations next to them. One `tests/status.tsv` replaces
  `passing.txt`, `wrong.tsv`, `masked.txt`, `refused-unbuilt.tsv`,
  `too-deep.txt` and friends: `case<TAB>status<TAB>note` with status one of
  `pass | wrong | refused | rejected | crash | timeout`. Ordering
  `pass > refused > rejected > wrong > crash/timeout`; a case whose status
  gets worse fails; better is accepted and written by `--bless` (which the
  fast gate runs on the cases it ran, so improvements cost nothing).

nextest profiles (`.config/nextest.toml`):

```toml
[profile.fast]
default-filter = "not test(/^slow_/) and not binary(conform_full) and not binary(cpp_agreement)"
slow-timeout = { period = "10s", terminate-after = 3 }
[profile.ci]
default-filter = "all()"
retries = 0
```

`xtask test` picks crates: the changed files' owning crates plus their
reverse dependencies within the workspace (from `cargo metadata`). Docs-only
or handbook-only changes run nothing but `arch`.

## CI workflows (the whole set)

| Workflow | Trigger | Jobs | Blocking |
|---|---|---|---|
| `ci.yml` | push to main, PR | `static` (fmt, `xtask arch --base`, clippy `-D warnings`, actionlint), `test` (nextest `ci` profile minus conformance, 2 shards), `conform` (4 shards over the conformance set on engine + interp agreement) | yes: red main is fixed first |
| `full.yml` | push to main, nightly | C++ agreement with g++ (4 shards, cxx cache), determinism full, editors (nvim, vscode), wasm build + size, site build | no, but a failure opens/updates one issue per job |
| `release.yml` | tag | binaries for linux/mac/windows | — |
| `site.yml` | push touching `web/` or `site/` | deploy | — |

Everything else in `.github/workflows/` (culprit, unstick, watchdog,
commit-status, dreams, verdicts, writable-from-docs, debugger-loop, os,
acceptance, ci-slow, bin, jetbrains) is folded into `full.yml` jobs if it
tests product behaviour, or deleted if it manages process.

Caching: `Swatinem/rust-cache` keyed on `Cargo.lock` + toolchain; the cxx
binary cache as today; no cache prune scripts.

## What gets deleted

| Thing | Replaced by |
|---|---|
| The debt ratchet (`debt-ratchet.py`, 8.6k lines, 272 counters, and its JSON baseline) | `xtask arch` rules + `arch-allow.toml`; product counters move into `status.tsv` and a `status` command (**missing**) |
| `plan/END-STATE.md` generation in hooks, `scripts/gen.py` runs on commit | a `status` command (**missing**) prints numbers on demand; 10-plan.md holds the targets |
| signoffs (`signoffs.toml`, HMAC checks), `owner_approved` | nothing: CI static checks are the gate |
| `Lane:`/`Domain:` trailers, pending-slices, lane queues | nothing |
| `land.sh` (906 lines) | `cargo xtask land` (~80 lines of Rust) |
| `check.sh` tiers (deleted) | `xtask check` (local), CI workflows (remote) |
| per-test priority overrides in nextest | sharding by binary; slow tests named `slow_` |

Deletions happen after the replacement is live and has run green on main
once (10, step 1).

## The agent's loop (what AGENTS.md will say)

```text
edit -> cargo xtask check (≤60 s) -> git commit -m "area: summary" (hook ≤3 s) -> cargo xtask land
```

If `xtask check` reports an arch violation, fix the code. If it reports a
conformance regression, fix it or revert. Do not edit `arch-allow.toml`
upward; CI rejects it.

When a test or suite is slow, `cargo xtask prof -p PKG FILTER` runs the
tests the nextest filterset picks under `perf record -g`, built in the
`profiling` profile (release speed, line tables, frame pointers), and prints
the hottest functions; `cargo xtask arch --near` lists what is within a tenth
of its size cap before a commit hits it.

Starting a workflow by hand (`gh workflow run nightly.yml --ref main`)
needs a token with `actions: write`; the default `gh` login token gets 403.
