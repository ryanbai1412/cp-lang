# Research: ownership (lending, moving, keeping, summaries)

## Owes

- `own.predictable`: every ownership rule has a passing case and an error citing exactly one
  rule; no surprising program lacks a regression case.
- `lang.spec-conformance`, `diag.names-place-rule-fix` for E06xx.
- Phase-1 exit (handbook/design/v2/12-reorder.md): every one-owner rule in chapters 01–06 has a
  mechanical check or a listed gap.

## Today

- Crate `cpl-own`, 4,787 lines: `inst.rs` 1,910, `lend.rs` 805, `drops.rs` 553,
  `pointers.rs` 316, `escape.rs` 255, `generic.rs` 179 (lib.rs doc: spec ch. 5, R7, R9, R10, R12).
  Depends on `ty`, `base`, `ir` and the old `cpl-diag` (Cargo.toml).
- Two passes in two places: `lend` runs per body **before** link, driven from the driver
  (`crates/cpl-driver/src/linked.rs:443 item_lends`); `inst` runs per linked instance **after**
  link (`crates/cpl-driver/src/lib.rs:1157 inst::canonicalize(prog, &expand_calls)`). R7 (handoff
  "Phase 1" item 4) wants legality once per generic body and only copies/drops after link.
- Spec chapter 5 is 1,172 lines with 61 rule ids; the handbook chapter is 731 lines.
- **Rule coverage by cases:** 59/61 chapter-5 rule ids are cited by a `// rule:` header; missing
  `05.2.4` (decision 755, generic bodies) and `05.11.2` (decision 761, captures and top-level
  `let`). Across chapters 01–13, 4 of 621 rule ids are uncited (`05.2.4`, `05.11.2`, `07.9.13`,
  `13.2.14`). Citation is not passing: see below.
- **Case state** (`tests/status.tsv`, stale-seeded): `ownership/` + `core-05/` = 297 rows,
  240 pass, 28 wrong-reject, 29 wrong-error. 12 cases mention `gap` (757–761 work).
- Two WIP branches (`devin/own-keeps-plain`, `devin/copy-std-wip`), one commit each
  (the deleted plan/handoff.md lines 66–104, in git history).

## Measured

Classification of the 57 failing ownership rows by the stage that rejected them
(`tests/status.tsv` notes):

- **About half are checker failures, not ownership.** All 20 failing `ownership/` rows fail in
  `check` with `E0302: expected List<Int>, found Slice<List<Int>>` (a view assigned to a
  container-typed binding). `core-05` adds checker rejections for missing `Indexed`/`IndexMut`
  on user types, `Default` on `Map`/`Set`, `at` ambiguity and two `unknown type` (`Filter`,
  `Seq`).
- **Placement:** 7 `core-05` rows report the right code (E0602) one line early: the error lands
  on the loop header (`lent to each for the whole loop`) instead of the writing line.
- **Real ownership false rejections:** E0603 "returns a value that borrows" on lent params
  (3), E0602 on `let` field borrow after reassign (2), closure-arg lends (1).

Repository-wide, non-pass rows by rejecting stage: check 570 (491 wrong-reject + 79
wrong-error), own 98, link 34, syntax 17, decls 8; plus 31 wrong-output, 30 timeout, 11
wrong-trap, 19 bad-header. Of 119 parsed wrong-errors, 21 have the right code on another line.

## Defects

1. Ownership is split across before-link and after-link passes; generic bodies are judged per
   instance, so a std generic body's error surfaces at a program's call site (the main source of
   false E06xx in std-models, per handoff).
2. Error placement for loop lends points at the loop, not the conflicting write.
3. `own` depends on old `cpl-diag`.
4. `inst.rs` 1,910 lines.
5. Phase-1 list in the handoff calls this "ownership" work, but the measured failures are
   dominated by checker view typing (`Slice` vs container), which no phase-1 item names.

## Decisions

- Summaries with field paths (R05.8.1) and symbolic function-value sets: hold.
- R7 "check once per generic body": holds and is the right fix for defect 1; it requires the
  checker contract's "generic bodies checked once" to also hold for lend facts.
- Decisions 757–761 (binding kinds, `mut` lend, last-use capture moves, order-free lent storage,
  library top-level `var`): specified, unbuilt; 12 `gap` cases track them.

## Questions for design

1. Where lend legality lives: a pre-link per-body pass over the typed tree (R7) with link only
   instantiating summaries, versus the current split. R7 implies `own` reads check output, not
   IR.
2. Is view-vs-container typing (`let w: List<Int> = a[0..2]`) a checker bug or a spec question?
   The cases expect acceptance then E0603; the spec section needs reading before the design.
3. Placement rule for multi-span conflicts: primary span on the write, secondary on the lend.
4. Phase-1 exit should be "every ch. 01–06 rule passes or is a listed gap", measured from
   status rows, not "ownership items done".
