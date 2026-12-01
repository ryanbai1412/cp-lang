# v3 reference: every rule and its check

One row per rule. A lint, test or xtask rule that enforces a row cites its ID in
its message, so a failure points here. Check kinds: **graph** (crate graph vs
`arch.toml`), **vis** (visibility; cannot construct), **lint** (clippy/rustc,
configured in the crate manifest or its `clippy.toml`), **arch** (a
`cargo xtask arch` rule, static, < 2 s), **test**, **ci**.

Status: **on** (enforced today), **allow** (enforced, with rows in
`arch-allow.toml` that may only shrink), **todo** (planned in plan.md).

## Crates and graph

| ID | Rule | Check | Status |
|---|---|---|---|
| R-G1 | Each crate's normal and build deps are within its `arch.toml` `deps`; ranks only point down | graph `arch-deps` | allow |
| R-G2 | Tool crates name only `cpl-api`/`cpl-facade`, `cpl-syntax`/`cpl-next-syntax`, shared data crates and other tools | graph `tools-facade` | allow |
| R-G3 | Layer crates never depend on the Db (`cpl-next-db`) or the driver | graph `no-db-in-layers` | allow |
| R-G4 | Backends never depend on each other | graph | on |
| R-G5 | Front end (`syntax`, `decls`, `check`) never depends on `cpl-next-ir` | graph | allow |
| R-G6 | `cpl-next-testkit`/`cpl-std` appear only in binaries' deps or any crate's dev-deps | graph | todo |
| R-G7 | No compiler crate has a `build.rs` (only `cpl-std` and binaries) | arch `no-build-rs` | todo |
| R-G8 | Old-pipeline crates (`group.old`) take no new dependents and no edits but deletions | arch `frozen` | on |

## Purity (layers = every `cpl-next-*` except the driver, db and testkit)

| ID | Rule | Check | Status |
|---|---|---|---|
| R-P1 | No stdout/stderr/`dbg!`/`exit` in layers | lint `print_stdout`, `print_stderr`, `dbg_macro`, `exit` = deny in `[lints]` | todo |
| R-P2 | No file system, env, process, threads, clock in layers | lint `disallowed-methods`/`disallowed-types` in the layer's `clippy.toml` | todo |
| R-P3 | No `HashMap`/`HashSet` in layers' types (use `BTreeMap`, `IndexMap`, sorted `Vec`) | lint `disallowed-types`; arch `hash-order` as fast approximation | allow |
| R-P4 | No `static mut`, `thread_local!`, `OnceLock` caches in layers | arch `purity` | on |
| R-P5 | Layers read the world only through their `*Inputs` trait | graph R-G3 + R-P2 | allow |

## Driver

| ID | Rule | Check | Status |
|---|---|---|---|
| R-D1 | Driver fns ≤ 40 lines (switchboard, not logic) | arch `driver-thin` | todo |
| R-D2 | Driver code names no layer node-kind path (`TK::`, `EK::`, `PK::`, `Stmt::`, `Rv::`, `Op::`, `Ty::` variants) | arch `driver-thin` | todo |
| R-D3 | Driver `pub` surface is the API module only; queries `pub(crate)` | arch `driver-surface` | allow |
| R-D4 | A query's `compute` calls exactly one layer entry point | review aid; R-D1 bounds it | — |

## Identity and answers

| ID | Rule | Check | Status |
|---|---|---|---|
| R-I1 | Semantic ids are by value (no `u32` index ids crossing a crate boundary) | arch `ids-by-value` | allow |
| R-I2 | Answers are `Clone + Eq + Debug` owned values; `Ty::Error` only under a reported message | test (verifier, `no-unknown`) | on |
| R-I3 | Ordered outputs sort by stable ids, never by hash or insertion | test `determinism` (two runs, shuffled inputs, byte-equal) | on |

## Ownership of facts

| ID | Rule | Check | Status |
|---|---|---|---|
| R-O1 | A decided fact's constructor is `pub(crate)` in its owner (impl choice: decls/check; fn-value sets: link; modes/drops: own; removed checks: opt; verdicts: cli judge) | vis | todo |
| R-O2 | Where vis cannot express it, `arch.toml [owners]` names the one crate allowed to define the fn | arch `one-owner` | on |
| R-O3 | `Intr` and `Op` are matched without `_` arms in every consumer | lint `wildcard_enum_match_arm` = deny in ir consumers | todo |

## Std

| ID | Rule | Check | Status |
|---|---|---|---|
| R-S1 | Std text enters only through the `Snapshot` (from `cpl-std`) | R-G7 + R-P2 | todo |
| R-S2 | No string literal compared to a module/type/fn/decorator name after parsing, outside tests | arch `no-name-gates` | allow |
| R-S3 | Every intrinsic has a spec row and a case in each backend | arch `intrinsic-complete` | on |

## Size and shape

| ID | Rule | Check | Status |
|---|---|---|---|
| R-Z1 | Source files ≤ 1,200 lines | arch `file-size` | allow |
| R-Z2 | Fns ≤ 150 lines | lint `too_many_lines` (threshold in `clippy.toml`) + arch `fn-size` | allow |
| R-Z3 | No `#[ignore]` without a `status.tsv`/issue reference | arch `ignored-tests` | on |
| R-Z4 | No shim/compat modules (`*_compat`, `legacy`, re-export-only files) | arch `shims` | on |

## Tests

| ID | Rule | Check | Status |
|---|---|---|---|
| R-T1 | Every layer has unit tests over a hand-written `*Inputs` (no driver) | test layout | partial |
| R-T2 | Conformance status lives in one `status.tsv`: case, expected verdict per backend; CI fails on a case that gets worse | ci `conform` | todo |
| R-T3 | Snapshot tier: `tests/snap/*.cp` with blessed `.ir/.own/.diag/.cpp`; `UPDATE=1` blesses | test `cpl-next-testkit::snap` | todo |
| R-T4 | Slow tests are named `slow_*` or live in `tests/full/`; the fast tier skips them | nextest profile `fast` | on |
| R-T5 | IR verifier runs after every stage in debug and test builds | test `verify-ir` | on |

## Dev loop and CI (budgets are printed by each command)

| ID | Rule | Budget | Check |
|---|---|---|---|
| R-L1 | pre-commit: guard (public history), rustfmt on staged files, `xtask arch` | ≤ 3 s | hook prints time |
| R-L2 | No pre-push hook | — | `.githooks/` has only `pre-commit`, `commit-msg` |
| R-L3 | `cargo xtask check`: arch, fmt, clippy + tests on affected crates, conform smoke | ≤ 60 s warm | prints time |
| R-L4 | `cargo xtask land`: rebase on origin/main, `arch --base`, push | ≤ 15 s | prints time |
| R-L5 | CI blocking tier `ci.yml`: static, test (sharded), conform (sharded) | ≤ 10 min | ci summary |
| R-L6 | CI full tier `full.yml`: cpp agreement, old pipeline, editors, wasm, site, OS | ≤ 30 min, non-blocking | ci summary |
| R-L7 | `arch-allow.toml` counts may only fall; CI compares with the base | — | arch `--base` |

## Where each rule lives in code

- Graph, size, driver, names, shims, owners: `xtask/src/rules.rs`, config in `arch.toml`.
- Lints: workspace `[workspace.lints]` plus a `[lints]` table and `clippy.toml` per layer crate (`xtask arch` checks each layer has them: `layer-lints`).
- Budgets: `xtask/src/check.rs`, `.githooks/pre-commit`, `.github/workflows/ci.yml`.
