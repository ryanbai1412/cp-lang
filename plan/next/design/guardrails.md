# Design: guardrails and the dev loop

Status: design draft, written blind; section 7 compares with `arch.toml`, `xtask` and the hooks.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `site.wasm-pure`, `release.platforms`, `accept.friend-run`, `eng.one-owner`, `eng.guardrails`, `eng.loop-budget`, `loop.hook`, `loop.focused`, `loop.rebuild`, `ci.blocking-time`, `eng.contracts-enforced`, `eng.ratchets-only-tighten`, `eng.no-dead-weight`, `eng.requirements-checked`, `eng.plan-executable`, `eng.rules-short`, `eng.single-owner-process`

## 1. Threat model: how many agents degrade a codebase

| Degradation | Example | Guard |
|---|---|---|
| Wrong dependency | a tool imports a compiler crate; check imports lowering | G1 crate edges as data; G1b module edges inside large crates |
| Impurity | a query reads env, clock, fs, `HashMap` order | G2 banned APIs in compiler crates (clippy `disallowed_*`), determinism test |
| Duplication | a second member search, type printer, case runner | G3 named single-implementation scans ("only `traits` calls `solve`") + one-owner table |
| Growth | 2,000-line files, 300-line fns | G4 size caps per file and fn |
| Surface creep | new `pub` items leaking internals | G4 public-surface snapshot per crate, reviewed diff |
| Silent regression | a case goes from pass to fail unnoticed | G5 status ratchet: worse fails unless the same commit edits the row |
| Loosened gate | raising an allowlist count, adding `#[ignore]`, `--skip` | G6 ratchets only tighten (CI compares against the base commit) |
| Dead weight | unrun scripts, tests no suite declares, warnings | G7 everything run by something; warnings are errors |
| Untested requirement | a promise with no check | G8 `xtask req`: every requirement has a passing check |
| Vacuous test | a test that cannot fail | G9 mutation sampling nightly; empty-case detection |
| Flaky or slow test | retries, 100 s tests in the fast tier | G10 no retries; per-test budgets; slowest list printed |
| Rule sprawl | AGENTS.md grows into a manual | G11 `AGENTS.md` <= 150 lines, each rule names its check |
| Stale docs | design docs say one thing, code another | G12 docs generated from data where possible; design docs carry `Checked by` lines that name checks |

## 2. Where each guard runs

| Tier | Budget | Guards |
|---|---|---|
| commit hook | < 10 s | secrets/public-history scan, rustfmt on staged files, G1, G4 sizes, G6, status file format |
| `cargo xtask check` | < 60 s | tests of changed crates and dependents, affected cases, G3 scans, G8 for touched requirements |
| blocking CI | < 10 min | everything above on the whole tree, clippy (G2), G5, G7, G8 all, G11 |
| nightly | never blocks | G9 mutation, determinism double build, full corpora, wall-clock benches |

No pre-push hook. Hook cost is measured and printed; over budget is itself a failure.

## 3. Data, not prose

- `arch.toml`: crate ranks and allowed edges; module edges for crates over 5k lines.
- `arch-allow.toml`: counted exceptions, each with a reason; counts may only fall.
- `requirements.toml`: requirement -> check.
- `tests/suites.toml`: suite -> tier, budget, command, requirements.
- `tests/status.tsv`: case -> verdicts.
Each file has one reader in `xtask`; prose docs link to them instead of restating.

## 4. The one-owner table

Each fact (type printer, member lookup, impl solving, layout, diagnostics text, value printer,
case runner, JSON schema, trace format, grammar tables) has one owning module, listed with a
scan that detects a second implementation (named fn defined elsewhere, or a pattern such as
formatting `Type` outside the printer). This is phase 1's exit audit made permanent.

## 5. Loop measurements

`xtask` records hook, check and CI durations to a local file and prints the hour's total; the
weekly nightly reports CI minutes per suite (`ci.cost-visible`).

## 6. Alternatives

| Option | Verdict |
|---|---|
| Review-based guards (signoffs, lanes) | one owner; mechanical checks scale to many agents, reviews do not; rejected (`eng.single-owner-process`) |
| Per-crate clippy configs and layer lints | prior review rejected as redundant with edges + visibility; revisit only if G1–G3 miss something |
| Snapshot-everything tests as guards | ratify bugs; rejected (testing design) |

## 7. Differences from prior designs and code

Compared after drafting with `arch.toml`, `arch-allow.toml`, `xtask/src/arch.rs`, the commit
hook and `v2/08-enforcement.md`'s allowlist rules.

| Prior (built) | This draft before comparison | Decision |
|---|---|---|
| Rules `arch-deps`, `purity` (per-crate exempt patterns; db holds the only Mutex), `hash-order`, `file-size` (1,200 lines in cpl-next crates), allowlist counts only fall, `--base` comparison | G1, G2, G4, G6 | same; keep the implementation, extend it |
| `ids-by-value`: semantic ids are by-value keys deriving `Ord` | not covered | adopt (determinism) |
| `no-name-gates`: no behaviour from names after parsing; use a declared role | in check/std designs only | adopt as a guardrail row; 9 known sites |
| `driver-surface`: driver exposes only `pub mod api` | public-surface snapshot | keep both: driver rule now, per-crate surface snapshots later (std has one: `std-api.snapshot`) |
| `frozen`: old pipeline takes deletions only | not covered | keep until the old pipeline is deleted |
| `ignored-tests`: `#[ignore]` needs a reason | G6 forbids new ignores | adopt prior (a reason is enough; the count is ratcheted) |
| `shims`: `// shim:` re-exports are temporary, counted | not covered | adopt |
| `unclassified`: every crate is in `arch.toml` | implicit | adopt |
| Hook: guard scan, rustfmt on staged, `xtask arch` | same set | same; add status-file format and hook timing |
| Missing: fn size cap, module edges inside large crates, single-implementation scans (G3), dead-weight (G7), vacuous tests (G9), test budgets (G10), `AGENTS.md` cap (G11), doc `Checked by` lines (G12) | present | keep mine; these are the guardrail gap list |
