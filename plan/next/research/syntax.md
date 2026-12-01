# Research: syntax

## Owes

- `editor.incomplete-files`: completion, hover and diagnostics on a file that doesn't parse.
- `editor.keystroke-latency`: keystroke to diagnostics p95 < 50 ms on 500 lines; parsing is part of it.
- `diag.first-on-broken-line`: first error on the broken line in >= 99.5% of seeded mistakes.
- `fmt.*` (broken files format, range formatting) and `lint.library-declared` (`@lint` parsed from user code).
- Product: handbook/product/editor (incomplete files), cli/fix-fmt-lint (format broken files).

## Today

- **Two full parsers exist.** `crates/cpl-next-syntax` (13.1k lines, 1.4k of them tests) and the old
  `crates/cpl-syntax` (16.7k lines, with its own lexer, parser, AST and foreign-language parsers
  `parser/foreign/{c,python}.rs`). The design (`handbook/design/next/syntax.md`, "Migration order"
  step 2) said the old parser would become a lowering of the new tree; that never happened.
  cpl-syntax only borrows tables from the new crate (`grammar::Decorator`, `LintArg`, `StressKind`:
  `crates/cpl-syntax/src/{decorators,library_lint,stress}.rs`).
- **Old-parser users:** cpl-check, cpl-ir, cpl-cli, cpl-conform, cpl-contest, cpl-doc, cpl-lint,
  cpl-lsp, cpl-stress (Cargo.toml). All die or port with the old pipeline (m6/m7).
- **New-parser users:** cpl-next-decls (106 refs, 66 through `ast`), cpl-next-check (47), cpl-next (15),
  cpl-fmt (18, ported this session), cpl-lsp (8), cpl-conform (2), cpl-doc (1), cpl-lint (1).
- **Shape** (crates/cpl-next-syntax/src/lib.rs): `lex` (layout lexer, trivia via `Lexed::lossless`),
  `split_items` (items are the incremental unit), `parse` -> `SyntaxFile` (green/red tree in
  `tree.rs`, 372 lines, no `rowan`), typed view `ast.rs` (2.3k lines), tables `grammar.rs`, `ops.rs`,
  readers `doc.rs` (the one `///` reader), `fall_through.rs` (E0409), `literal.rs`, `visit.rs`.
- **Error recovery:** `Error` nodes with a recovery set (`parser.rs:274 recover`); a `Missing`
  node kind exists (`file.rs:22`) but the parser modules never build one (`grep -c Missing
  parser/*.rs` = 0 outside tests). So "required children are always present" is not true yet.
- **Diagnostics:** the parser builds `cpl_diag` diagnostics directly (`parser/expr.rs:219`,
  `stmt.rs:80`), so syntax depends on the old `cpl-diag` crate (Cargo.toml) and on its message
  tables, including the "habits" (foreign-language hints).
- **Desugaring:** the design wants one `desugar` module; instead desugaring is in decls
  (`crates/cpl-next-decls/src/{synth,decls}.rs` name it) and check reads raw `ast` nodes.
- **Incremental:** the driver parses the program per item; an item's green node and its
  item-relative spans are unchanged by an edit above it (test
  `crates/cpl-next/src/front.rs` `an_item_above_leaves_the_path_and_spans_of_those_below`).
- **Facade** re-parses text itself (`crates/cpl-next/src/facade.rs:609`), outside the db.

## Measured

- Round trip over every `.cp` in the repo (conformance 5,069 files / 2.0 MB, std 63 / 2.5 MB,
  cpl-next tests 702 / 0.3 MB, corpus 1,570 / 2.5 MB, lint specs 351): all byte-exact;
  `cargo test --release -p cpl-next-syntax --test round_trip`: 4 tests, 0.69 s (about 10 MB/s,
  4 threads). Parse time is not a bottleneck for the 150 ms / 50 ms targets.
- Tests: 50 parser tests, 29 crate tests, 4 round-trip tests. No fuzzing, no mutation round trip,
  no seeded-mistake corpus for `diag.first-on-broken-line`.

## Defects

1. `Missing` is never produced; accessors returning `Option` hide it but completion has no node
   to anchor on in `f(a, |)`-style holes. Needs a check against editor requirements.
2. Diagnostics are built in syntax with the old crate's types; the target `syntax` contract says
   it depends on `base` only.
3. Desugaring is spread over decls and check rather than one place.
4. The facade parses outside the db, so two parses of the same text can exist per request.
5. No measurement of `diag.first-on-broken-line` exists.

## Decisions

- Green/red tree, no `rowan` (syntax.md "Calls"): still holds; 372 lines, no maintenance burden seen.
- Items as the incremental unit, cached by token hash: holds, and is tested.
- Old parser as a lowering of the new tree: superseded. With the old pipeline deleted at m7 the
  lowering is pointless; the old parser goes with it.
- Foreign-language parsing (C/Python habits) exists only in the old parser; the new one has
  `lexer/foreign.rs` (167 lines). Whether "habits" diagnostics survive is a product question
  (diagnostics docs) for the check/diag note.

## Questions for design

1. Where syntax errors live: syntax returns plain error records (code, span, args) and `diag`
   renders them, or syntax keeps building diagnostics. Former matches the `base`-only contract.
2. Who desugars: one `desugar` module in syntax over typed nodes, or a lowering from tree to a
   desugared body AST owned by check. Options differ in whether hover sees the written form.
3. `Missing` nodes: build them (design) or keep `Option` accessors only.
4. Seeded-mistake corpus for `diag.first-on-broken-line`: generated from conformance files by
   deleting/duplicating tokens, scored in the case runner.
