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
| R7 | Ownership splits in two: `lend_check(Body)` per item on generic typed bodies, before link and on the editor path (`Layer::Typed`), over callees' lend signatures (V2-A2); `owned(InstKey)` after link only decides moves, copies and drops. A call through a fn value whose set link closes is checked after link unless fn types carry their lends. Lend errors are a P0 bug class, so they show while typing. | lend errors only after link |

## Order

R1 → R2 → R3 → step 4 (checker independence) → R7 → R4 with R5 → R6 alongside;
renames last.

## Not adopted

Per-crate `clippy.toml` files and `layer-lints`, `driver-thin`, `[owners]`
rows, printed budget timings and a progress log. One owner with crate edges,
visibility and tests catches what these would; revisit if more agents land
on `main` concurrently.
