# Design: syntax

Status: design draft, written blind (research/syntax.md read; prior designs not); section 8
compares with contract 01 and `handbook/design/next/syntax.md`.
Requirements owned: `editor.incomplete-files` (tree side), `fmt.pure` (tree side),
`diag.first-on-broken-line` (syntax errors); serves every later stage.

## 1. Responsibilities

- Lexing with layout, a lossless concrete tree (every byte, including trivia, in exactly one
  token), a typed view over it, item splitting for incrementality, syntax errors.
- The grammar's tables (operators, precedence, decorators, keywords) as the single source the
  spec, fmt, highlighting grammars and completion read (O10 sync).
- One desugaring module? No: desugaring belongs to lowering (closed table, IR design). Syntax
  only parses.
- Not: name resolution, diagnostics rendering, foreign-language habits beyond recognising a
  foreign spelling as an error node with a habit id.

## 2. Interface

```rust
pub fn lex(text: &str) -> Lexed;                    // tokens + trivia, lossless
pub fn split_items(lexed: &Lexed) -> Vec<ItemText>;  // item boundaries; incremental unit
pub fn parse_item(item: &ItemText) -> ItemTree;     // green node, item-relative spans
pub struct SyntaxFile { items: Vec<ItemTree> }       // query `syntax(file)`
pub mod ast { /* typed accessors; required children always present (Missing node) */ }
pub struct SyntaxError { at: Span, kind: SyntaxErrorKind, habit: Option<HabitId> }
```

- Errors are plain data (`SyntaxErrorKind`); the diagnostics crate turns them into
  `Diagnostic`s. Syntax depends on nothing but `base` (spans, symbols).
- `Missing` nodes: an expected but absent child is a zero-width `Missing` node, so `f(a, |)`
  has an argument node for completion to anchor on and every accessor is total.

## 3. Recovery rules

- Error at the first token that cannot continue (not the sync point).
- Recovery sets by context (item, statement, expression, argument list, block by layout);
  layout (indentation) bounds damage: a broken statement never swallows the next line at the
  same indentation.
- Every byte is in the tree even when broken; the round trip holds on every prefix (I4).

## 4. Invariants

- Lossless: `text(tree) == input` for every input, valid or not.
- Item stability: editing inside one item leaves other items' green nodes and spans equal.
- Every `Error` node has exactly one `SyntaxError`, and vice versa.
- Parsing is linear time; no input makes it panic (fuzz).

## 5. Tests

- Round trip over all `.cp` files and all prefixes (I2, I4 × O4).
- Fuzz: random bytes and token-level mutations; no panic, lossless (I5 × O3).
- Recovery cases: seeded mistakes with expected first-error position (I5 × O1), measured rate.
- Item-stability property on edit scripts (I6 × O3).
- Grammar table vs spec grammar appendix (I12 × O10).

## 6. Budgets

Parse 10 MB/s single thread (measured about 10 MB/s with 4 threads today); a 500-line file
reparse < 2 ms.

## 7. Alternatives

| Option | Verdict |
|---|---|
| `rowan` | mature, but the own green tree is 372 lines and works; no dependency needed |
| Parser generator (tree-sitter as the compiler parser) | good recovery, but two grammars in two languages or C dependency in wasm; keep tree-sitter only for editor highlighting, synced by O10 |
| Keep the old `cpl-syntax` for foreign-language parsing (`parser/foreign/{c,python}`) | `cpl migrate` needs it; decided in the CLI design (port to the new tree or drop) |

## 8. Differences from prior designs and code

Compared after drafting with contract 01, `handbook/design/next/syntax.md` and
`cpl-next-syntax` (research/syntax.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| Item boundary rule: column 0 outside brackets, except `else`/`elif` lines and the line after a decorator; no multi-line strings or block comments, so no parse needed | item splitting unspecified | adopt |
| Item id stable across lines added above, reformatting and comment edits (`TokenHash` without trivia) | item stability of spans | adopt; ids are the db's `ItemId` |
| `replaced` (statement replaced statement) against the previous snapshot | not covered | adopt: trace sites are `StmtId` lineage (tools design), so statement numbers must survive edits elsewhere in the item |
| `TypeOrExpr` node kind for ambiguous positions | not covered | adopt |
| `SyntaxError { code, at, message, fixes }`: every rejected spelling carries its fix | errors as plain data, rendered by diagnostics | combine: plain data with code and fix edits; text comes from the registry, so syntax does not depend on the old `cpl-diag` |
| Grammar is one data file; parser, editor grammars, fmt node list and spec grammar chapter generated from it or tested against it | tables synced (O10) | adopt prior's stronger form as the target; "tested against" first, generation where cheap |
| No consumer re-lexes text, matches token text for structure, or stores a text range beyond the snapshot; lexer used only here and in fmt (scan) | not stated | adopt as G-level checks; the facade's own re-parse (research defect 4) violates it |
| `Missing` nodes promised | `Missing` required | same; code never builds them today (gap) |
| No first-error-position rule, no prefix round trip, no budgets | present | keep mine |
| Desugaring in syntax? (prior: one `desugar` module) | desugaring in lowering's closed table | keep mine: syntax only parses; decls and check stop reading desugared forms |
