# Research: api / facade / JSON

## Owes

- `editor.same-answers` (one analysis for editor, CLI, browser), `eng.contracts-enforced` (tools
  reach the compiler only through it), `cli.json` (machine-readable output), wasm reuse.

## Today

- **Old facade** `cpl-facade` (2,757 lines, contract 09) fronts the old pipeline. Its doc says
  no tool depends on the old compiler crates, but tool crates depend on `cpl-syntax`
  directly (Cargo.toml) and use it heavily:

  | Tool | Lines | `cpl_facade::` names | `cpl_syntax::` uses | `cpl_check::` uses |
  |---|---|---|---|---|
  | cpl-cli | 44,590 | 35 | 12 | 0 |
  | cpl-lint | 23,825 | 4 | 183 | 0 |
  | cpl-stress | 18,439 | 32 | 56 | 0 |
  | cpl-lsp | 18,252 | 11 | 32 | 0 |
  | cpl-conform | 8,530 | 2 | 0 | 12 |
  | cpl-contest | 7,373 | 4 | 1 | 0 |
  | cpl-doc | 2,890 | 1 | 7 | 0 |
  | cpl-wasm | 2,659 | 24 | 0 | 0 |
  | cpl-fmt | 3,806 | 0 | 0 (new syntax only) | 0 |

- **New facade** `crates/cpl-next/src/facade.rs` (631 lines): `Snapshot` (immutable, `with_file`,
  `with_std_dir`, `with_judge`, `with_checks`, `traced`), `Session` (`program`, `ir`,
  `diagnostics(upto: Layer)`, `units`, `hover`, `type_at`, `types_in`, `complete`, `definition`,
  `std_unchecked`, `verdict`), `Program` (`run`, `run_on`, `streamed`, `cpp`, `emitted`,
  `proved`, `error_typed`). Exposes internal types (`cpl_next_ir::run::RunInput`,
  `cpl_diag::Span`, `ir::Proved`) in its signatures.
- Missing compared with what tools use: references, rename, signature help, inlay hints, code
  actions/fixes, semantic tokens, explain/cost, input model for stress, trace replay, lint facts,
  doc items. (Earlier count this session: 13 of 36 facade names tools use exist in cpl-next.)
- JSON: `cpl-json` is a zero-dependency RFC 8259 value/parser/deterministic writer; no schema
  file or schema test exists (`grep schema` finds none).

## Measured

- Coupling counts above. No API-level latency numbers for the new facade.

## Defects

1. Old facade is not the single surface: 291 direct `cpl_syntax::` uses in tools.
2. New facade leaks internal crate types; no stability boundary.
3. Large missing surface for editor/stress/lint/doc.
4. No JSON schema contract, so CLI/LSP/wasm outputs can drift.

## Decisions

- Snapshot + session, answers computed once per snapshot: holds.
- Tools never touch compiler crates: holds as a goal; needs a dependency check that bans it.

## Questions for design

1. API types: own plain data types (spans as file+offsets, types as rendered text + ids) so
   tools and wasm never see compiler crates.
2. Syntax for tools: lint and fmt need trees. Expose `cpl-next-syntax` as an allowed tool
   dependency (it is pure and stable) or wrap it.
3. One JSON schema for diagnostics, hover, run results, generated from API types and
   snapshot-tested.
