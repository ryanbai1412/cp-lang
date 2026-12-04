# Landing and CI

> Deprecated (2026-11-30): written for many owners and lanes; one person and one agent now. Kept for reference; `plan/next/` leads.

| | |
|---|---|
| Kind | Process |
| Owner | infra |
| Status | Active |
| Describes | `xtask/`, `.githooks/`, `.github/workflows/ci.yml`, `full.yml` |

How a commit gets onto main and what checks it. The rules and budgets are
`handbook/design/v3/reference.md` R-L1…R-L7; this page is the how-to.

## The loop

```sh
cargo xtask check     # ≤ 60 s warm: arch --fix, rustfmt, clippy on touched crates,
                      # fast tests on the compiler crates the change reaches
git commit            # ≤ 3 s hook: public-history scan, rustfmt, cargo xtask arch
cargo xtask land      # rebase on origin/main, arch against it, push; retries a lost race
```

There is no pre-push hook and no PR. Main is the only branch; CI checks every
tip after it lands.

Run more only when your change needs it:

- `cargo xtask test CRATE..`: the fast nextest profile on those crates.
- `CPL_NEXT_SHARD=3/28 cargo nextest run --profile gate -p cpl-cases-bin --test programs -E 'test(=every_case_has_its_recorded_status)'`:
  one CI conformance shard; `CPL_NEXT_ONLY=<case>` for one case.
  A sharded run is the full run, so its ledger is total: a result with no row
  in `tests/status.tsv` fails on every backend, C++ included, naming
  `cargo xtask cases --cxx <id>`, the local run that records it. CI never
  writes rows back; people record them from local runs.
  With `--cxx` each case that should end with no trap also gets a `run release`
  row: its C++ built as a release build (`Checks::RELEASE`) at the judge's `-O2`
  with UBSan, which must print what the interpreter printed. It tests what a
  contestant submits, not its speed.
- A tool's integration tests (`cargo nextest run -p cpl-cli --test golden`)
  when you touch that tool.

## CI

| Workflow | Blocks? | Jobs | Budget |
|---|---|---|---|
| `ci.yml` | yes: release and site wait on it | `arch` (vs the tip before the push), `static` (fmt, clippy -D warnings), `test` (`cargo xtask test --all`), `conform` (28 shards of the case lists) | ≤ 10 min |
| `full.yml` | no | the old gate parts, tool suites (16 time shards), editors, CLI, acceptance, corpus, site build | ≤ 30 min |
| `ci-slow.yml`, `os.yml`, `acceptance.yml`, `dreams.yml`, `verdicts.yml` | no | budgets, OS matrix, scheduled suites | — |
| `release.yml`, `site.yml`, `bin.yml` | — | ship | — |

## When main is red

Whoever's commit broke `ci.yml` fixes it forward or reverts it, now. A red
`full.yml` job is a normal bug: fix it in the area it belongs to. A budget
blown (a hook, `xtask check` or a CI job over its line above) is a `ci:` bug,
not a reason to skip the check.

## Allowlist

`arch-allow.toml` holds today's known violations. Counts may only fall;
`cargo xtask arch --fix` lowers them after you fix code, CI rejects a raise.
Never add a row to land a change: fix the code or, if the rule is wrong,
change the rule and its row in the reference in the same commit.
