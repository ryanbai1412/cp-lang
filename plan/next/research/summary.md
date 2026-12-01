# Research summary (2026-12-01)

Sixteen area notes in this directory; every requirement id in `plan/next/requirements.toml` is
cited by at least one. Findings that change the plan, each with its note:

1. **The largest correctness gap is the checker, not ownership.** Of the non-pass rows in
   `tests/status.tsv`, 570 are rejected in `check`, 98 in `own`, 34 in `link`. Half of the 57
   failing ownership cases fail in `check` (`Slice<List<Int>>` vs `List<Int>`). The checker has
   2 unit tests for 23k lines. (check, ownership)
2. **The new pipeline has no performance evidence and is over budget where measured.** Emitted
   C++: median 53 KB, p90 90 KB, max 218 KB against a 64 KB limit (old pipeline max 33.6 KB).
   `--check`: 0.8 s for `print(1)`, 5.3 s for a 1,008-line file. Checking std: 9.4 s, 981 MB.
   The only C++ speed number is the old pipeline's p95 2.61x, which already misses 1.1x.
   (backends, db, std)
3. **Std is not clean under the new pipeline:** 190 diagnostics in 15 of 62 modules, and 754
   failing doc examples. (std, site)
4. **The tools' gate already exists, on the old pipeline.** 1,471 tool tests, including corpus
   property tests for completion recall, hover on every token, edit replay and fuzzing. They
   couple to the old AST 291 times. Deleting the old pipeline before they are retargeted loses
   the gate and the only perf harness. (api, lsp, tests-ci)
5. **Test cost sits in a few places:** the ASan/UBSan C++ build (28.5 s for one large case),
   six ~100 s property tests in ordinary test targets, and compiler crates with almost no unit
   tests, so every change pays full-pipeline case runs. (tests-ci, backends)
6. **Several prior designs are good and unbuilt:** std answers persisted on disk, cancellation,
   per-module interfaces (incremental.md); executable IR stage verifiers are built and used.
   (db, ir)
7. **Spec coverage by case headers is near complete** (617 of 621 rule ids cited), so the gap
   is cases passing, not cases existing. (ownership)

Design questions are listed at the end of each note; the design phase answers them.
