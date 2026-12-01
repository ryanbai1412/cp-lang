# 09. CI and the agent dev loop

Goal: an agent spends close to no time on process. The local loop is under
a minute, hooks are seconds, landing is one command, and the checks that
catch slop are static and fast. Slow suites run in CI, sharded, and never
block a local commit.

## Budgets (hard)

| Step | Budget (warm cache) | What runs |
|---|---|---|
| `pre-commit` hook | 3 s | `rustfmt --check` on staged `.rs` files; `xtask arch` (no compile); public-history scan on the staged diff (AGENTS.md) |
| `commit-msg` hook | 0.1 s | subject `area: summary`, ≤ 72 chars; nothing else |
| `pre-push` hook | none | removed: CI gates main |
| `cargo xtask check` (local fast gate) | 60 s | arch `--fix`; `cargo check` + nextest `fast` profile on affected crates; conformance smoke (deterministic 200-case sample) on the engine |
| `cargo xtask land` | 20 s + push | fetch, rebase, `xtask arch --base origin/main`, push; on a push race, rebase and retry 3 times |
| CI `fast` (every push to main) | 8 min wall | below |
| CI `full` (every push to main, non-blocking, cancels superseded runs) | 25 min wall | below |

A step that blows its budget twice in a week is a bug in the scaffold:
fix it (shard, sample, cache) rather than tolerating it.

## Test layout and tiers

- **Unit tests** live next to code (`#[cfg(test)] mod tests`) and use
  `cpl-next-testkit` (a `Db` built from inline source) or `ir::parse` for
  backend tests. They must run in < 1 s per crate.
- **Warm std is the precondition for a fast gate.** Today the `fast`
  profile skips `cpl-next`'s own tests because each re-checks std from
  scratch (10–30 s). The test kit checks std once per test process
  (`testkit::warm()` returns a fork of a shared session) so those tests
  join the fast profile. A test that checks std itself is a bug.
- **Integration suites** are files under `crates/cpl-next/tests/`; each is
  one nextest binary. A suite that takes > 10 s marks its slow part with the
  `slow_` test-name prefix.
- **Conformance** cases stay in `spec/conformance/**.cp` with `.out`/`.err`
  expectations next to them. One `crates/cpl-next/tests/status.tsv` replaces
  `passing.txt`, `wrong.tsv`, `masked.txt`, `refused-unbuilt.tsv`,
  `too-deep.txt` and friends: `case<TAB>status<TAB>note` with status
  relative to the case's own expectation: `ok | refused | mismatch |
  crash | timeout` (`refused` = declined with a "not built yet"
  diagnostic; `mismatch` = output or diagnostics differ from the
  expectation, including accepting a case that should be rejected).
  Ordering `ok > refused > mismatch > crash/timeout`; a case whose status
  gets worse fails, and a new `mismatch` on an accepted program is a
  soundness regression that blocks CI; better is accepted and written by `--bless` (which the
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
| `scripts/debt-ratchet.py` (8.6k lines, 272 counters) and `scripts/debt-ratchet.json` | `xtask arch` rules + `arch-allow.toml`; product counters move into `status.tsv` and `xtask status` |
| `plan/END-STATE.md` generation in hooks, `scripts/gen.py` runs on commit | `xtask status` prints numbers on demand; 10-plan.md holds the targets |
| signoffs (`signoffs.toml`, HMAC checks), `owner_approved` | nothing: CI static checks are the gate |
| `Lane:`/`Domain:` trailers, pending-slices, lane queues | nothing |
| `scripts/land.sh` (906 lines) | `cargo xtask land` (~80 lines of Rust) |
| `scripts/check.sh` tiers | `xtask check` (local), CI workflows (remote) |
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
