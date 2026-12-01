# Research: fmt, lint, fix

## Owes

- `fmt.pure` (format any text, broken files too; edits reformat only touched lines),
  `lint.library-declared` (libraries declare lints with `@lint`), `lint.records`,
  `fix.engine` (each fix marked safe or needs-a-choice).

## Today

- `cpl-fmt` 3,806 lines (`layout.rs` 923, `spacing.rs` 429, tests 1,216), 86 tests; depends only
  on `cpl-config`, `cpl-diag`, `cpl-next-syntax` (Cargo.toml). Already on the new syntax tree
  (ported this session, commit history).
- `cpl-lint` 23,825 lines, 263 tests, 39 rule files under `src/rules/`; `library.rs` 1,392
  (`@lint` from libraries), `fix.rs` 281, `facts.rs` 47, `recheck.rs` 133. Uses
  `cpl_syntax::` 183 times and `cpl_facade::` 4 names (api note): it is mostly an old-AST tool.
- Cases: `spec/conformance/lints` and `tools-fmt-lint` (77 `.cp` files with `lint` in the path);
  351 more lint `.cp` files live under the crate (syntax note round-trip inventory).
- Spec: spec/tools/fmt-lint.md (two sections, `cpl fmt`, `cpl lint`).

## Measured

- Slowest lint tests in the recorded CI times (research/perf/ci-test-times.json):
  `corpus_tests::one_item_proves_what_the_whole_file_proves_there` 97.9 s,
  `corpus_tests::fixes_never_add_checker_errors` 96.6 s,
  `plant_tests::a_record_fires_the_same_renamed_and_planted_in_a_clean_program` 95.8 s.
  These are corpus-wide property tests that belong in nightly.
- fmt focused suite: 86 tests pass (this session).

## Defects

1. Lint is the largest old-AST port (183 uses); its rules read old checker facts through the
   old facade.
2. Lint cases split between `spec/conformance` and the crate's own directory, run by different
   runners.
3. Three ~100 s property tests run in the same tier as unit tests.

## Decisions

- Libraries declare lints (`@lint`): holds (J10, `lint.library-declared`).
- fmt on the lossless tree: holds; done.

## Questions for design

1. What a lint reads: syntax tree + api facts (types, roles, costs) only, so rules never see
   compiler crates. Needs a facts surface in the api.
2. Lint case format: `.cp` with `// lint: fires <id> at line` / `// lint: quiet`, run by the
   case runner; fixes checked by applying them and re-checking.
3. Whether the 39 rules port or are rewritten as declarative `@lint` in std where possible.
