# Research: check (types, traits, domains, ranges, diagnostics)

## Owes

- `lang.spec-conformance`: every spec rule has a case; every case passes or is a listed gap.
- `diag.one-per-cause` (cascades <= 2% over the corpus), `diag.first-on-broken-line` (99.5% of
  seeded mistakes), `diag.names-place-rule-fix` (registered code, span, rule, structured fix).
- `cost.visible`: explain and hover show representation, widths, loop bounds, complexity.
- `debug.input-model`: one input model from `read()` types drives validation, stress, shrinking.

## Today

- Crate `cpl-check`, 23.3k lines in 37 flat modules (`lib.rs` 2,002, `stmt.rs` 1,955,
  `expr.rs` 1,904, `unify.rs` 1,827, `call.rs` 1,730, `member.rs` 1,603, ...). Contract:
  handbook/design/next/contracts/03-typed-tree.md ("one result per unit", "total", "accepted
  means complete", "generic bodies checked once").
- **Unit tests: 2** in the whole crate (`grep -c '#\[test\]'`). Its behaviour is pinned only by
  conformance cases run through the whole pipeline.
- **Conformance today** (`tests/status.tsv`, seeded from the old lists, so as stale as they are):
  5,280 rows: 4,453 pass, 598 wrong-reject, 129 wrong-error, 31 wrong-output, 11 wrong-trap,
  3 wrong-accept, 30 timeout, 2 error-typed, 19 bad-header, 3 split. 5,069 `.cp` files under
  spec/conformance. Wrong-rejects are mostly ownership errors in std generic bodies
  (the deleted plan/handoff.md "Phase 1", in git history).
- **Unbuilt surface:** 95 `Unbuilt::` sites in compiler crates (top kinds: Expression 10,
  TableOverIndex 7, Statement 6, Decorator 5, Operator 4, BoundNotNamed 4, Intrinsic 3). Each is
  a feature the new pipeline refuses with "not built yet".
- **Diagnostics:** the old `cpl-diag` crate (group.shared in arch.toml) is a dependency of 8
  cpl-driver crates including `base` and `ty`; it holds the code registry (`registry.rs`), message
  tables (`msgs/`), habits, rendering, JSON and fixes. So the new compiler's error model is the
  old pipeline's crate.
- **Cost/explain:** `cpl explain` lives in cpl-cli over the old pipeline
  (`crates/cpl-cli/src/lib.rs:1868 explain_file_shows_view_representations_and_costs`);
  cpl-driver has no facts or cost engine (only `Fact`/`explain` words in `check/lib.rs`,
  `base/msg.rs`). The input model for stress likewise lives in the old pipeline.
- The contract's own "Open" list (lambda recheck cost, `used_later`, function-value sets,
  reflection over fields) is unresolved; round 5 moved function-value sets to link.

## Measured

- Whole-program check of `print(1)` is dominated by std declarations (items note), not by check.
- No measurement exists for cascades, first-error placement, or check time per unit.

## Defects

1. Two unit tests for 23k lines: no fast way to test the checker in isolation; every change
   pays a full-pipeline case run.
2. Flat module list with several files near the cap; no internal layering (names / types /
   bounds / domains / ranges / expressions).
3. Error model borrowed from the old `cpl-diag`, which must survive the old pipeline's deletion
   or be replaced.
4. `cost.visible` and `debug.input-model` have no new-pipeline component at all.
5. Bound solving and member lookup duplicated with decls (items note).

## Decisions

- Total checking with an error type: holds (needed by editor requirements).
- One result per unit, generic bodies checked once: holds; R7 (ownership per generic body) is
  the same idea applied to `own`.
- Function-value sets out of the type (round 5): adopted direction, partly built.

## Questions for design

1. Diagnostics: keep `cpl-diag` as the shared `diag` crate (rename, prune old-pipeline parts) or
   write a new one. The registry and messages are product content worth keeping.
2. Where facts/cost and the input model live: a `facts` component after check (hover, explain,
   lint read it), as the architecture draft's `check` row says "facts with provenance".
3. A checker-level test harness: check a snippet and assert types/diagnostics without
   lowering, so most checker cases run in milliseconds at the `check` stage.
4. Internal module layering and caps for the checker.
