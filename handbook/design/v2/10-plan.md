# 10. Migration plan and end state

Ordered so that the enforcement lands first (so every later step is held
by it), then structure (crates and traits), then semantics (checker,
driver), then the switch. Each step is a series of small commits, each
green on its own; each step's exit is a number a command prints.

## Step 0: adopt this design

- Land `handbook/design/v2/`. Mark `handbook/design/next/` and the cpl-next
  parts of `architecture.md` superseded (banner at top + link here); move
  `next/structure.md`'s still-useful history to `research/design-history/`.
- Point `AGENTS.md` and `handbook/README.md` at v2 and at the new loop (09).
- **Exit:** `grep -r "design/next" AGENTS.md handbook/README.md` finds only
  the superseded banner.

## Step 1: scaffold and CI (09)

1. Add `xtask/` with `arch` (rules from 08 that need no new crates:
   `arch-deps` against today's graph seeded as allowlist, `purity`,
   `no-name-gates`, `file-size`, `frozen`, `ignored-tests`, `driver-surface`),
   `check`, `test`, `land`. Seed `arch-allow.toml` with `--fix`.
2. Replace hooks: pre-commit (fmt staged + arch + history scan), commit-msg
   (subject only), delete pre-push and post-commit work.
3. `.config/nextest.toml` `fast`/`ci` profiles; rename slow tests `slow_*`.
4. Consolidate conformance lists into `status.tsv` with the regression
   rule; `xtask conform --bless`.
5. New `ci.yml` (static/test/conform) and `full.yml`; delete process
   workflows; delete `debt-ratchet.py`, signoffs, `land.sh`, `check.sh`
   once the new gate has been green on main once.
- **Exit:** `time cargo xtask check` < 60 s warm on an unchanged tree;
  pre-commit < 3 s; `ls scripts/debt-ratchet.py scripts/land.sh` fails;
  CI `fast` < 8 min.

## Step 2: crate skeleton (01)

1. Create `cpl-next-base`: move `ids.rs`, `msg.rs`, `build.rs` (and `Unbuilt`)
   out of `cpl-next-ir`. Temporary `pub use` shims marked `// shim:`.
2. Create `cpl-next-ty`: move `ty.rs` (`Ty`, `CTy`, handles), `Intr` and its
   signature, `CheckKind`, `Role`. Remove `Ord` from handles; fix sorts to
   use `ItemId`.
3. Create `cpl-next-opt`: move `facts.rs`, `link::canon`, `link::events`,
   `ir::order`/optimization passes into it; define `PASSES`.
4. Create `cpl-next-testkit`.
5. Make `cpl-next-db` generic (move its compiler-specific inputs to the
   driver); remove its deps.
- **Exit:** `arch-allow.toml [shims]` empty; `cargo tree -p cpl-next-db`
  shows no workspace deps; front-end crates no longer depend on
  `cpl-next-ir` except via allowlisted edges listed for step 4.

## Step 3: layers over input traits (02)

1. `decls`: move `queries.rs` into the driver; define `DeclInputs`; drop
   the `cpl-next-db` and `cpl-config` deps.
2. `check`: `BodyInputs` as in 02; `body`/`instance` pure fns; `Cx` built
   per call and dropped.
3. `lower`: `LowerInputs`; drop the `cpl-next-syntax` dep.
4. `link`: `LinkInputs`; drop the `cpl-next-decls` dep.
5. `own`: `OwnInputs`; drop the `cpl-next-decls` dep.
- **Exit:** `[arch-deps]` section of `arch-allow.toml` empty for every
  rank 1–10 crate.

## Step 4: checker independence (03)

Fixes W1, W2, W5, W6, W10–W13 of the old Phase-1 list.

1. Remove whole-program walks from the checker: instance discovery moves
   to link (`per_instance` items' `instance` answers requested by link).
2. Remove ownership/copy decisions from the checker (user-written modes
   only).
3. Remove fn-value set settlement from the checker (`Ty::FnVal`, link
   closes sets).
4. Range `for` loops become ordinary iteration over the range type's
   `Iter` role; delete the checker special case.
5. Operators through the trait role only; delete the second channel.
6. `return_type` query with bottom `Never`; delete ad-hoc retries.
- **Exit:** the `independence` test (answer each body alone in a fresh db
  and inside a full build, compare) passes on all conformance cases; the
  `one-owner` rules for impl choice and set closure have no allowlist.

## Step 5: one driver (05)

1. Replace `front()`/`back()` with the query chain `linked -> owned ->
   canonical -> optimized`, each a query on `BuildKey`.
2. Constants through `const_value` (pipeline + interp); delete `consts.rs`
   special driver.
3. Delete every program-vs-library branch (`of_program`, `MarkSearches`
   gates).
4. Link growth detection replaces the instance cap.
5. Own runs once (delete own-before sites).
- **Exit:** `rg "of_program|iteration cap|MAX_INST" crates/cpl-next*` empty;
  `[no-name-gates]` empty; determinism suite passes.

## Step 6: correctness backlog

Drive conformance `status.tsv` toward all `pass`, guided by the milestone
acceptance scenario. This is product work under the architecture, not
architecture work; it continues in parallel with steps 7–9.
- **Exit (for the switch):** every case the old pipeline passes is `pass`
  or a documented spec change.

## Step 7: the switch (07)

Re-point `cpl-facade` at `cpl_next::api`, query by query: diagnostics,
units/hover/complete, program/run, cpp, explain. Then `cpl-wasm` stops
depending on `cpl-cli`.
- **Exit:** `cargo tree -p cpl-facade` contains no old-pipeline crate.

## Step 8: delete the old pipeline

Delete `cpl-syntax`, `cpl-check`, `cpl-ir`, `cpl-interp`, `cpl-codegen`,
`cpl-prover` and every test that only exercised them.
- **Exit:** those directories don't exist; `[frozen]` rule removed.

## Step 9: rename

`cpl-next-X` → `cpl-X` in one mechanical commit (Cargo names, paths, `use`
lines, docs).

## End state

| Measure | Command | Target |
|---|---|---|
| Arch allowlist | `cargo xtask arch` | `arch-allow.toml` empty |
| Crate graph | `cargo xtask arch` (`arch-deps`) | exactly 01's edges |
| Old pipeline | `ls crates/` | no old-pipeline crates |
| Tools on one API | `arch-deps` | every tool depends only on `cpl-facade` + `cpl-syntax` from the compiler |
| Conformance | `xtask conform` | every case `pass` (or a spec-documented refusal) |
| Agreement | `full.yml` C++ job | interp = engine = C++ on every corpus case |
| Determinism | determinism suite | all cases byte-identical |
| Local fast gate | `time cargo xtask check` | < 60 s warm |
| Hooks | `time git commit` | < 3 s |
| CI fast tier | workflow duration | < 8 min |
| Edit latency | `lsp-latency` bench | p95 < 50 ms on a 500-line file |
| Process scripts | `wc -l scripts/*.py` | < 3k lines (corpus/site tooling only) |

## Order of work in this session

Steps 0 and 1 first (they make every later commit cheaper and guarded),
then steps 2–3 (structure), then 4–5 as far as time allows. Steps 6–9 are
the following weeks' work and are unblocked by 0–5.
