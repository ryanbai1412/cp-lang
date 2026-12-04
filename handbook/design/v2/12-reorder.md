# 12. Reorder after the third review

The third review (2026-11-30, at `e44810d77`) kept v2's compiler design and
questioned the order and the process around it. Ryan's steer: during the
migration, prioritize doing it right and a fast dev loop; add no process a
single owner does not need. This page takes precedence over 09 and 10 where
they differ.

## What changes

| # | Change | Replaces |
|---|---|---|
| R1 | Delete the debt ratchet, `cargo xtask land`, signoffs and the CI-management workflows now. CI is a blocking `ci.yml` (≤ 10 min: arch, fmt + clippy, fast tests + cpl-driver integration binaries, conformance) and a non-blocking `full.yml`. The `fast` nextest profile excludes `package(cpl-driver)`, whose lib runs under `cargo test` with warm std. | V2-E9 (ratchet stays in CI) |
| R2 | Std as data: a `cpl-std` crate holds std's text (the only `build.rs`); the driver puts it into the `Snapshot`, and reads directories and `cp.toml` in a host module. Decls loses `build.rs`, fs and `cpl-config`. | std embedded in decls |
| R3 | One `status.tsv` replaces the conformance lists early, not at step 7. | 09's late merge |
| R4 | Switch per command as each agreement suite passes, deleting old crates as nothing routes through them. Checker independence (step 4) stays a step; structure moves the switch does not need wait. | 10's structure-first order |
| R5 | Public types move to a `cpl-api` crate during the tool ports; the driver's queries become `pub(crate)`. Driver logic (reachability, diagnostic choice, std-unchecked accounting) moves to its owners then. | V2-A15 (`pub use cpl_driver::api`) |
| R6 | A blessable snapshot tier (`.ir`/`.own`/`.cpp`/`.diag` beside each case, `UPDATE=1`) in the testkit. | — |
| R7 | Whole-program steps never reject. Correction: lend legality is not per item yet. Every `E0602`/`E0603` verdict comes from `cpl-own`, and only the as-written rules (`own::written`: `@cache`, lenders) run per body, on generic IR before link. The rest is `own::after`'s walk over link's instances, and about 94 passing cases rely on it. Plan: (1) each fn's effect summary (what it reads, writes and keeps, by parameter and global) becomes a per-body answer, like `LendSig`; a call of a trait's fn at a parameter type reads the method's declared modes. (2) The legality walk runs per generic body over those summaries and reports with the body. Whether a type parameter's argument holds storage is known only at the call (R05.5.3), so a verdict that turns on it is an instance-only fact: the body answer lists it as a condition, and the instance of the concrete call says it there, as the fields walk's errors are said (`said::at_call`). Measured 2026-11-30: all 86 lend errors the post-link walk gives in passing conformance cases are in non-generic bodies, so the first cut walks non-generic bodies per item over generic callees' summaries, a summary keeping a type-parameter argument only when the caller's concrete argument holds storage. (3) `own::after` keeps only copies and drops, and a verdict it would still reach becomes an internal error. Link's `DUPLICATE_DEFINITION` moves to decls. One exception, found by trying: growth through a trait's fn called at a parameter `Self` stays link's verdict, as Rust's recursion limit is post-monomorphization. Which impl the call reaches is an instance fact, and following every impl that could be reached rejected 14 `core-08` programs that never grow. Link reports it at the call; check owns every other growth cycle, worked out once per scope (`growing`). Then link, own and opt lose their `cpl-diag` edge in `arch.toml`, and own after link only decides moves, copies and drops.  Done (first cut): `own::item_lends` walks each non-generic body's marked IR per scope over its callees' summaries, closure escape included (`escape_item`); the program and editor paths say its errors (`ItemLends`), and `own::after` says lend verdicts only for generic instances. | Done: `own::check` runs every ownership rule once per body before link, generic bodies included, and `own::lower` after link only rewrites; `cargo xtask exit p1.7` checks it (`own.lower-only`). |

## Order

R1 → R2 → R3 → step 4 (checker independence) → R7 → R4 with R5 → R6 alongside;
renames last.

Phase 1 (every fact has one owner) ends when every ownership rule in 01–06
has a mechanical check (a crate edge in `arch.toml`, visibility, a lint or a
test such as the CLI/editor diagnostic differential), or is listed here as a
known gap. Conformance is held at parity until then, not hill-climbed; the
burn-down comes after, and these checks keep its fixes in the owning layer.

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
| D1 `ops` crate below check | Done as `cpl-base` (operators) and `cpl-ty` (intrinsics, `VarRef`, `Scalar`). |
| D2 keystroke vs idle split | Adopted in R5: `cpl-api` offers `body` (types, lends, diagnostics) and `facts(item)` (proofs, perf, provenance) as separate calls from the start. |
| D3 ownership errors | Became R7 above. |
| D4 roles by attribute | Done: std's decorators and `@intrinsic` name roles; each remaining name gate becomes a role lookup when its file is next touched. |
| D5 event sink, `input_spec` | Adopted in R4: the debugger and stress ports go through an event-sink trait and an `input_spec` query on cpl-driver, not the old interpreter. |
| D6 link/own/opt without diagnostics | R7's check. |
| D7 program fuzzer | Deferred until the tool ports. |
| D8 determinism double build | Adopted in `full.yml` once R4 starts. |
| D9 salsa switch criterion | Kept hand-written `Db`; switch only if the editor budget misses with per-item queries. |
| Driver to owners (reach to link, diagnostic policy and std-unchecked to check, roots to host) | Adopted in R5. |
| Hash order to `IndexMap`/`BTreeMap` with one workspace `clippy.toml` | Adopted after the old pipeline goes; per-crate lint files still not adopted. |

