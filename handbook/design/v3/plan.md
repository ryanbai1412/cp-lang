# v3 plan: from today to the end state

## End state (when this plan is done)

Measured, not described. Each line is checkable.

1. `arch-allow.toml` is empty; `cargo xtask arch` passes with no allowlist.
2. The workspace has no old-pipeline crate (`cpl-syntax`, `cpl-check`, `cpl-ir`,
   `cpl-interp`, `cpl-codegen`, `cpl-prover`, `cpl-rt`, …); `cpl-facade` is the
   API crate; the `cpl-next-` prefix is gone (rename step R).
3. Every tool depends only on the API crate, the syntax crate and data crates.
4. Every layer crate has `[lints]` denying print/exit/dbg and a `clippy.toml`
   banning fs/env/process/thread/clock/hash collections; no compiler crate has
   a `build.rs`; std comes from `cpl-std` through the `Snapshot`.
5. Driver: no fn over 40 lines, no node-kind path, `pub` items only in `api`.
6. `status.tsv` is the only conformance list; interp = engine = C++ on every
   passing case; zero `wrong` rows on the milestone corpus.
7. Budgets hold and are printed: pre-commit ≤ 3 s, `xtask check` ≤ 60 s warm,
   `ci.yml` ≤ 10 min, `full.yml` ≤ 30 min.
8. `.github/workflows/` has `ci.yml`, `full.yml`, `release.yml`, `site.yml`,
   and nothing that only exists to manage process.

## Steps

Each step lands as small commits, each green on the blocking tier. The order is
chosen so the dev loop gets fast first, then the old pipeline goes, then the
remaining structure moves.

### S1. Scaffold (this session)

- New `ci.yml` (static | test | conform) and `full.yml`; delete culprit,
  unstick, watchdog, commit-status, ci-slow, verdicts, dreams and the ratchet
  plumbing; fold `acceptance`, `os`, `jetbrains`, `debugger-loop`,
  `writable-from-docs`, `bin` into `full.yml` jobs.
- Delete `scripts/debt-ratchet.py`, `plan/signoffs*.toml`, `scripts/land.sh`
  and the scripts only they used. `justfile` recipes become thin aliases of
  `cargo xtask`.
- `xtask`: budgets printed; `check` runs clippy on affected crates; a
  deterministic conform smoke.
- Hooks: pre-commit as R-L1; no pre-push.

### S2. Real lints for purity (this session)

- Layer crates get `[lints]` and `clippy.toml` (R-P1, R-P2); fix or allowlist
  every hit (`#[expect(...)]` with a reference ID is the allowlist for lints).
- xtask `layer-lints` checks every layer has both.

### S3. `cpl-std` (this session)

- Move std embedding out of `cpl-next-decls/build.rs` into `cpl-std`; decls
  gets module text through `DeclsInputs`; the driver/testkit feed it.

### S4. Thin driver (this session, continued after)

- Split `cpl-next/src/lib.rs` into `api/`, `queries/`, `inputs/`,
  `report/` modules; move reachability to link, diagnostic choice to check,
  printing to layer `print` modules; add `driver-thin` with today's hits
  allowlisted, then shrink.

### S5. Switch per command (next sessions)

- `cpl-facade` routes `check`, `run`, `cpp`, `lsp` independently to cpl-next
  as each command's agreement suite passes; old crates frozen meanwhile;
  delete each old crate when nothing routes to it.

### S6. Status file and snapshot tier

- Merge `passing.txt`, `wrong.tsv`, `masked.txt`, `refused-unbuilt.tsv`,
  `std-unchecked.tsv` into `status.tsv`; CI's conform job compares against
  the base. Add `cpl-next-testkit::snap`.

### S7. Remaining structure

- Front end off IR (R-G5), lower off syntax, link off decls, ids by value,
  files and fns under size, `cpl-api` split, rename (R). Each removes rows
  from `arch-allow.toml`.

## Progress log

Append one line per landed step: date, step, commit, allowlist rows left.
