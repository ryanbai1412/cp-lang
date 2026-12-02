# Research: LSP and editors

## Owes

- `editor.features` (hover with type/declaration/cost, signature help, definition and
  references into std, rename, inlay hints, quick fixes), `editor.incomplete-files`,
  `editor.keystroke-latency` (p95 < 50 ms, 500 lines), `editor.same-answers`, `editor.clients`.

## Today

- `cpl-lsp` 13.4k lines of source (`server.rs` 1,726, `complete.rs` 1,705, `rename.rs` 527,
  `server/exec.rs` 692) plus tests; 187 tests. Uses 11 `cpl_facade::` names and 32
  `cpl_syntax::` uses (api note): old pipeline.
- `editors/`: VS Code, Neovim/Vim, Emacs, JetBrains, Helix, Zed, tree-sitter grammar,
  `lsp-matrix.json` (about/files/requests), `lsp-smoke.py`, `smoke.sh` (editors/README.md).
- **Corpus-wide property tests already exist** (crates/cpl-lsp/tests, over the 100 hill-climb
  problems in `corpus/hillclimb.json`):
  - `completion_replay.rs`: retype each port one identifier at a time; completion must offer
    the identifier (after `.`, after `).`/`].`, names used earlier); per-kind recall.
  - `hover_tokens.rs`: hover at every identifier and type-syntax token; per-kind non-empty
    count is a ratchet; misses printed as backlog.
  - `edit_replay.rs`: typed in line by line, cut and restored; diagnostics equal a fresh open.
  - `fuzz.rs`: every request on cut/spliced/garbled ports, no internal error.
  - `explain_hover.rs`: hover states the bytes `cpl explain` lists (20 ports).
  - `semantic_tokens_agree.rs`: every semantic token covers exactly one lexer name.
  - `definitions.rs` + `definition-floors.json`, `completion_contexts.rs` +
    `completion-contexts.json`, `std_items.rs`, `format_parity.rs`, `latency.rs`.
- `latency.rs` asserts wall-clock budgets inside tests (`front_end_check_is_under_50_ms`,
  `lsp_keystrokes_in_5000_lines_are_under_100_ms`, p95 on largest ports): timing in a
  blocking test is flaky by construction.
- New facade offers `hover`, `type_at`, `complete`, `definition`, `diagnostics` only (api note).

## Measured

- New-pipeline check of a 1,008-line file: 5.3 s (db note), so `editor.keystroke-latency` is
  unmet by two orders of magnitude on the new pipeline, before incrementality.

## Defects

1. Every editor test runs on the old pipeline; none exercises cpl-driver.
2. Property tests use only the 100 hill-climb ports, not the 1,570-file corpus or conformance.
3. Wall-clock assertions in tests.
4. Missing api surface for references, rename, signature help, inlay hints, quick fixes,
   semantic tokens.

## Decisions

- One server for every editor: holds.
- Ratcheted recall/coverage counts instead of pass/fail: holds; good pattern to generalise.

## Questions for design

1. Keep these property tests as-is and retarget them through the api (they are the editor
   gate for old-pipeline deletion), or re-express as api-level suites independent of LSP.
2. Hand-written cursor cases (`// at $1: hover ...`) for exact answers, beside the corpus
   ratchets.
3. Latency: deterministic counters (queries recomputed per keystroke) blocking; wall clock
   nightly.
