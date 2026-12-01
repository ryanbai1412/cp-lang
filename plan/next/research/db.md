# Research: db, driver, incrementality

## Owes

- `front.check-latency` (2-line check < 150 ms), `editor.keystroke-latency` (p95 < 50 ms on 500
  lines), `editor.same-answers`, `front.corpus-latency` (if present: incremental
  answers equal a fresh build), `eng.guardrails` (pure stages).

## Today

- `cpl-next-db` 785 lines, 7 tests: revisions, absent inputs, rerun only on changed reads,
  fixpoint cycles settle order-independently, cycle errors, cross-thread queries
  (`#[test]` names in `crates/cpl-next-db/src`). No cancellation (`grep cancel` empty).
- 53 queries (`impl Query for` across crates/cpl-next*): item queries in db (`Parse`,
  `ItemNodes`, `Items`, `ItemOf`, `ItemAt`, `ModuleFile`), std queries (9, std note), and
  link/lower/own/const queries keyed per item or instance (`Lowered`, `LoweredInstance`,
  `Instance`, `ItemLends`, `Lends`, `CopyBody`, `ConstValue`, `RunTop`, ...).
- Design: handbook/design/next/incremental.md (433 lines). Already specifies: durable std
  queries; per-module interface store keyed by `(ModId, content hash)`; **std answers on disk**
  (`Persist` queries, `<cache>/cpl/std-<build>-<stdhash>.bin`, postcard, never errors);
  diagnostics returned with answers; whole-program steps never reject; per-instance caching
  after link; cancellation at query boundaries; bodies hold no positions. Order-of-work steps
  1–6; the store is step 3 of "Std's answers on disk", conditional on a measurement.
- Driver: `cpl-next` crate, 14k lines with tests; `front()` (`lib.rs:816`) builds the whole
  front end per root, with `back()`, `canonical()`, `compile()`; plus tool-facing analyses
  (`items`, `types`, `units`, `std_unchecked*`).

## Measured

- `print(1) --check`: 0.79–1.00 s, 234–240 MB (release, this session).
- 1,008-line file (`core-13/build-over-32kb-fails-on-every-judge.cp`) `--check`: 5.3–5.5 s,
  505–520 MB. Check time grows about 4.5 s per 1,000 lines on top of std: far from 50 ms per
  keystroke, even ignoring incrementality.
- Edit-then-recheck latency through a long-lived `Session`: not measured.

## Defects

1. Std answers are recomputed per process; the designed disk store is unbuilt.
2. Per-line check cost is high (above); cause unprofiled.
3. Facade parses outside the db (`facade.rs:609`, syntax note).
4. No cancellation; the LSP cannot drop stale work.
5. Driver mixes wiring with analysis; grouped std queries remain as dead code.
6. No incremental-equals-fresh test over the case corpus.

## Decisions

- Hand-written memo db rather than salsa: holds while it stays under ~1k lines and tested; the
  missing pieces (persist, cancel) are small additions.
- Std persisted on disk keyed by build and std hash: holds and is the main lever for
  `front.check-latency`.
- Whole-program steps never reject: holds; it is what lets check be the keystroke path.

## Questions for design

1. Embedded std artefact (built by `build.rs`, no cache dir, no stale-file logic) versus the
   designed on-disk cache. Embedded is simpler and works in wasm; costs binary size and build
   time.
2. Profile the 1,000-line check before choosing between per-body parallelism and fixing an
   algorithmic hotspot.
3. Where incremental-equals-fresh is tested: replay every case's edits (random item deletions)
   in a nightly property suite.
