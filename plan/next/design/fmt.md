# Design: formatter (`cpl fmt`)

Status: stage 3 design. Research: `../research/fmt-lint.md`. Spec: `spec/tools/fmt-lint.md`.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `fmt.pure`.

## 1. Responsibilities

One canonical layout as a pure function of the lossless syntax tree: `format(&Tree, &FmtConfig)
-> String`, and `format_range` for editors. Owns layout rules (4-space indent, 100 columns,
`with` lines first, sorted `use`, one blank line between items, trailing commas in multi-line
brackets, stamp on line 1), comment placement, and the two knobs (`indent_width`,
`line_width`). Not its job: parsing (syntax crate), file IO (CLI), semantics.

## 2. Interface

```rust
pub fn format(tree: &cpl_syntax::Tree, cfg: &FmtConfig) -> Formatted;
pub fn format_range(tree: &cpl_syntax::Tree, range: Span, cfg: &FmtConfig) -> Vec<TextEdit>;
pub struct Formatted { pub text: String, pub skipped: Vec<Span> }  // items left verbatim
pub struct FmtConfig { pub indent_width: u8, pub line_width: u8 }   // from the config schema
```

## 3. Data flow

`Snapshot.syntax(file)` -> per item: if the item has syntax errors, copy its text verbatim
(record in `skipped`); else build a document (Wadler-style groups: text, line, indent, group)
-> print to width. Items are independent, so `format_range` formats only items touching the
range, which is what makes "edits reformat only touched lines" true.

## 4. Invariants

1. Idempotent: `format(format(x)) == format(x)` for every corpus and conformance file.
2. Meaning-preserving: the token stream minus whitespace and comments is unchanged; comments
   are all kept, in order.
3. Total: never fails; broken items are copied verbatim.
4. Local: formatting item A never changes item B's bytes.
5. Same output in CLI, LSP, playground and docs (all call this fn).

## 5. Errors

None surfaced as failures: a lexer-level error leaves the item verbatim and is reported as a
diagnostic by `cpl fmt --json` (`diagnostics`), exit 1 under `--check` only if it changed or
could not format.

- `--check` exits 1 when a file would change; `--json` lists `changed`, `ok`, `diagnostics`,
  `error` per file (spec/tools/cli.md).
- A broken item is never "fixed" by guessing: it is left byte for byte, so formatting a file
  mid-edit never moves the user's cursor text.
- Lines longer than `line_width` that cannot break (a long string) are left long; not an error.

## 6. Budgets

5,000-line file < 20 ms; formatting on save adds no perceptible delay; crate < 3,000 lines
(today 3.8k with tests).

| What | Budget | Measured |
|---|---|---|
| 5,000-line file | < 20 ms | nightly wall clock; blocking: allocation count per KB |
| format-on-save round trip in the LSP | < 30 ms | nightly |
| crate size | < 3,000 lines (today 3.8k with tests) | G4 |

## 7. Tests

Golden cases (`tests/fmt/*.cp` input and expected), idempotence and token-preservation
properties over the corpus (nightly full, blocking sample), locality property (format one item
of a file, compare others), broken-file cases, CLI/LSP parity is structural (one fn).

- Blocking: golden cases; idempotence, token preservation and locality on a fixed corpus
  sample; broken-file cases (truncated, unbalanced brackets, CRLF, tabs, non-ASCII).
- Nightly: the same properties on every corpus, conformance and std file.
- Docs: every handbook and spec code block is already formatted (`fmt --check` on extracted
  blocks), so the docs teach the canonical layout.

## 8. Alternatives

| Option | Verdict |
|---|---|
| Hand-written line rules (today `layout.rs`, `spacing.rs`) | replace by a document printer only if a case cannot be expressed; measure today's code against the invariants first (it already runs on the new tree) |
| Options beyond two knobs | rejected (spec: one canonical layout) |
| Format from the AST, dropping trivia | rejected: loses comments |

## 9. Differences from prior designs and code

Already ported to `cpl-next-syntax` this session (86 tests pass). Missing today: locality and
token-preservation properties over the whole corpus; range formatting by item.

- Kept: the layout rules and both knobs; depends only on syntax and config (already true).
- Changed: `cpl-diag` dependency removed (fmt reports through `Formatted.skipped`; the CLI
  renders); range formatting by item instead of by line.
- Added: corpus-wide properties; the docs-blocks check.
