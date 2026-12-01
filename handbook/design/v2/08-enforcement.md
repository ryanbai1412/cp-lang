# 08. Enforcement

Every rule in this directory is enforced by a mechanical check, chosen in
this order of preference: the type system / crate graph (cannot compile), a
fast static check (`cargo xtask arch`, < 2 s, no compilation), clippy, then
tests. Review and prose are not enforcement.

## The tool: `cargo xtask`

A workspace crate `xtask/` (not under `crates/`, not a dependency of
anything) with subcommands. `just` recipes are one-line aliases to it.

```text
cargo xtask arch [--base REV] [--fix]   static checks below; --fix shrinks the allowlist when counts dropped
cargo xtask check                       the local fast gate (09)
cargo xtask test [--all] [PATH..]       nextest on crates affected by changed files (or PATH)
cargo xtask conform [--bless] [FILTER]  conformance cases; --bless rewrites status.tsv
cargo xtask land                        rebase on origin/main, xtask arch, push, retry on race
```

## The allowlist: one file, shrink-only

`arch-allow.toml` at the repo root holds every known violation, per rule,
per file, with a count:

```toml
[file-size]
"crates/cpl-next-check/src/lib.rs" = 2035
[purity]
"crates/cpl-next-decls/src/modules.rs" = 1   # std::fs
```

- `xtask arch` fails if any (rule, file) count is above its entry or a
  violation is in a file with no entry.
- With `--base REV` (CI and `xtask land` pass `origin/main`), it also fails
  if the allowlist's total for any rule grew relative to `REV`'s
  allowlist. So an agent can only grow debt by editing this file *and*
  getting past CI, which it cannot.
- When counts drop, `--fix` lowers them; the fast gate runs `--fix`
  automatically so shrinking never costs a step.
- An empty rule section is deleted; the end state is an empty file.

## Rules and their checks

| ID | Rule (where stated) | Check | Kind |
|---|---|---|---|
| `arch-deps` | only the edges in 01 | `cargo metadata` vs `arch.toml` (same edges as 01's text block; xtask also checks the block in 01 renders from `arch.toml`) | xtask |
| `tools-facade` | tools use only `cpl-facade` and `cpl-next-syntax` from the compiler | part of `arch-deps` | xtask |
| `purity` | rank 1–10 crates have no fs/env/process/net/thread/time/rand/print/global state (01 P1) | token scan for the forbidden paths and macros in those crates' `src/` (comments and strings stripped) | xtask |
| `hash-order` | no `HashMap`/`HashSet` iteration reaches an answer (01) | per-crate `clippy.toml` `disallowed-types = [HashMap, HashSet]` for rank 3–10 crates; `#[allow]` sites counted by xtask | clippy + xtask |
| `ids-by-value` | answers hold by-value handles, never interner indices (01, 02) | handles in `cpl-next-ty` are `struct X(ItemNo)`; `Interner<K>` indices are `pub(crate)` (visibility) + the `independence` test | compile + test |
| `no-name-gates` | no behaviour from module/type/fn names after parsing (03) | rank 4–10 crates may not call `Sym::as_str`/`text()` or compare string literals with `==`/`matches!`, except in the files listed in `arch.toml [names]` (decls' role table, diagnostics rendering) | xtask |
| `intr-exhaustive` | one row per intrinsic, every backend covers it (01, 04) | no `_ =>` arm in a `match` over `Intr` in rank 5–10 crates | xtask |
| `no-db-in-layers` | layers don't see the database (01) | part of `arch-deps` | xtask |
| `driver-surface` | `cpl-next/src/lib.rs` has only `pub mod api;` as public items | parse `lib.rs` with `syn`, list `pub` items | xtask |
| `one-owner` | one home per fact (README rule 1) | first by visibility: the type that carries a decided fact (`ImplRef`, `FnSet`, `Mode`) has its constructor `pub(crate)` in its owner, so no other crate can make one; regex rows in `owners.toml` only where visibility cannot express it | compile + xtask |
| `intrinsic-complete` | every `Intr` has a table row, an engine entry, a spec line (04) | unit tests in `cpl-next-ir` and `cpl-next-engine` (exhaustive `match`, no `_`) and a test reading `spec/core/12-powers.md` | test |
| `diag-registry` | every emitted code is registered and tested (07) | test in `cpl-next` scanning `Code::` constructors + registry | test |
| `file-size` | ≤ 1,200 lines per file in `cpl-next-*` (01) | line count; allowlisted sizes are held to the next multiple of 25 lines, so a reformat does not trip them | xtask |
| `fn-size` | ≤ 150 lines per fn | clippy `too_many_lines` threshold 150 in workspace `clippy.toml` | clippy |
| `frozen` | old-pipeline crates take only deletions until removed (10) | diff vs `--base`: lines added under `crates/cpl-{syntax,check,ir,interp,codegen,prover}/` | xtask |
| `shims` | temporary `pub use` re-exports during moves are counted and must reach 0 | `// shim:` markers counted | xtask |
| `ignored-tests` | `#[ignore]` carries a reason and is counted | scan `#[ignore` without `= "` | xtask |
| `verify-ir` | IR invariants after each stage (04) | `ir::verify` in debug builds after lower, link, own, canonical, optimize | runtime assert, every test |
| `no-unknown` | accepted code has no `Ty::Infer` (03) | `verify` on generic IR + `debug_assert` in `check::body` | runtime assert |
| `determinism` | equal snapshots, equal bytes (02) | suite: build each sampled case twice, forward and reversed query order, compare all outputs | test (fast tier samples 100) |
| `engine-agreement` | backends agree (06) | suite: interp vs engine (fast tier: smoke set), vs g++ C++ (full tier) on output, exit, first failing check, semantic events | test |
| `lossless` | syntax round-trips (03) | proptest over corpus mutations | test |
| `conform-status` | conformance never regresses (09) | `status.tsv` per case; a worse status fails | test |
| `soundness` | no accepted program prints a wrong answer (principles) | count of `mismatch` cases on accepted programs and of wrongly accepted cases in `status.tsv` may not grow; blocking in `ci.yml` | test |
| `wasm-size` | the browser build stays small (J1) | `full.yml` builds `cpl-wasm` and compares bytes to a budget in `arch.toml` | CI |

## How a new rule is added

1. Write the rule in the relevant page of this directory.
2. Add the check (prefer a row in `xtask arch`).
3. Run `cargo xtask arch --fix` once to seed the allowlist with today's
   violations, commit both.

A rule without a check is not added. A check that is wrong is fixed, not
allowlisted around.

## What we deliberately do not enforce mechanically

Naming taste, comment style, doc phrasing. These are left to judgment
because checks for them cost more in false positives than they return.
