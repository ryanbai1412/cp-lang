# 12. Reorder after the third review

The third review (2026-11-30, at `e44810d77`) kept v2's compiler design and
questioned the order and the process around it. Ryan's steer: during the
migration, prioritize doing it right and a fast dev loop; add no process a
single owner does not need. This page takes precedence over 09 and 10 where
they differ.

## What changes

| # | Change | Replaces |
|---|---|---|
| R1 | Delete the debt ratchet, `scripts/land.sh`, signoffs and the CI-management workflows now. CI is a blocking `ci.yml` (≤ 10 min: arch, fmt + clippy, fast tests + cpl-next integration binaries, conformance) and a non-blocking `full.yml`. The `fast` nextest profile excludes `package(cpl-next)`, whose lib runs under `cargo test` with warm std. | V2-E9 (ratchet stays in CI) |
| R2 | Std as data: a `cpl-std` crate holds std's text (the only `build.rs`); the driver puts it into the `Snapshot`, and reads directories and `cp.toml` in a host module. Decls loses `build.rs`, fs and `cpl-config`. | std embedded in decls |
| R3 | One `status.tsv` replaces the conformance lists early, not at step 7. | 09's late merge |
| R4 | Switch per command as each agreement suite passes, deleting old crates as nothing routes through them. Checker independence (step 4) stays a step; structure moves the switch does not need wait. | 10's structure-first order |
| R5 | Public types move to a `cpl-api` crate during the tool ports; the driver's queries become `pub(crate)`. Driver logic (reachability, diagnostic choice, std-unchecked accounting) moves to its owners then. | V2-A15 (`pub use cpl_next::api`) |
| R6 | A blessable snapshot tier (`.ir`/`.own`/`.cpp`/`.diag` beside each case, `UPDATE=1`) in the testkit. | — |
| R7 | Whole-program steps never reject. Lend legality (R2–R10) is already per item in check (`assign`, `place`, `call`, `loops`); the verdicts still made after link (own's `LENT_ESCAPES` and `USED_WHILE_LENT`, link's growth limit and `DUPLICATE_DEFINITION`) move into check's per-item rules or become internal errors. One exception, found by trying: growth through a trait's fn called at a parameter `Self` stays link's verdict, as Rust's recursion limit is post-monomorphization. Which impl the call reaches is an instance fact, and following every impl that could be reached rejected 14 `core-08` programs that never grow. Link reports it at the call; check owns every other growth cycle, worked out once per scope (`growing`). Then link, own and opt lose their `cpl-diag` edge in `arch.toml`, and own after link only decides moves, copies and drops. | lend errors partly after link; no mechanical form |

## Order

R1 → R2 → R3 → step 4 (checker independence) → R7 → R4 with R5 → R6 alongside;
renames last.

## Not adopted

Per-crate `clippy.toml` files and `layer-lints`, `driver-thin`, `[owners]`
rows, printed budget timings and a progress log. One owner with crate edges,
visibility and tests catches what these would; revisit if more agents land
on `main` concurrently.

## Fourth review (2026-11-30)

The fourth review re-derived the design from scratch and reproduced it. Its
new items and their outcome:

| Item | Outcome |
|---|---|
| D1 `ops` crate below check | Done as `cpl-next-base` (operators) and `cpl-next-ty` (intrinsics, `VarRef`, `Scalar`). |
| D2 keystroke vs idle split | Adopted in R5: `cpl-api` offers `body` (types, lends, diagnostics) and `facts(item)` (proofs, perf, provenance) as separate calls from the start. |
| D3 ownership errors | Became R7 above. |
| D4 roles by attribute | Done: std's decorators and `@intrinsic` name roles; each remaining name gate becomes a role lookup when its file is next touched. |
| D5 event sink, `input_spec` | Adopted in R4: the debugger and stress ports go through an event-sink trait and an `input_spec` query on cpl-next, not the old interpreter. |
| D6 link/own/opt without diagnostics | R7's check. |
| D7 program fuzzer | Deferred until the tool ports. |
| D8 determinism double build | Adopted in `full.yml` once R4 starts. |
| D9 salsa switch criterion | Kept hand-written `Db`; switch only if the editor budget misses with per-item queries. |
| Driver to owners (reach to link, diagnostic policy and std-unchecked to check, roots to host) | Adopted in R5. |
| Hash order to `IndexMap`/`BTreeMap` with one workspace `clippy.toml` | Adopted after the old pipeline goes; per-crate lint files still not adopted. |

