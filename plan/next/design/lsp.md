# Design: language server (`cpl lsp`) and editor clients

Status: stage 3 design. Research: `../research/lsp.md`. Spec: `spec/tools/lsp.md`.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `editor.features`, `editor.clients`; serves `editor.incomplete-files`, `editor.keystroke-latency`, `editor.same-answers`.

## 1. Responsibilities

The server translates LSP to api calls and back. It owns: the transport, the open-document
store (text and version per URI), position encoding, request scheduling and cancellation,
mapping api results to protocol shapes, editor commands, and the per-editor client plugins
under `editors/`.

Not its job: any analysis. It never parses, resolves, ranks completions, computes types,
costs or layout, formats, or builds diagnostics; each comes from one api call (`api.md`).
Running tool workflows (stress, trace, submit) happens in the `cpl` binary the server spawns,
not in the server, so it depends on no other tool crate.

## 2. Interface

Protocol surface: exactly the methods below. Anything else answers `MethodNotFound`, so an
unimplemented feature is visible instead of half-answered.

| Method | api call | Notes |
|---|---|---|
| `didOpen` / `didChange` / `didClose` / `didChangeWatchedFiles` | `Workspace::apply(Change)` | incremental sync; one writer |
| `textDocument/diagnostic` (pull), `publishDiagnostics` (push fallback) | `diagnostics(Depth)` | `Depth::Syntax` first, then `Full`; same list as `cpl check --json` |
| `hover` | `hover(at)` | type, declaration, cost with certainty, layout |
| `completion`, `completionItem/resolve` | `complete(at)` | ranking and import edits come from the api |
| `signatureHelp` | `signature_at(at)` | |
| `definition`, `declaration`, `typeDefinition`, `implementation` | `declaration_at`, `type_at` | into std sources |
| `references`, `documentHighlight` | `uses(decl)` | |
| `prepareRename`, `rename` | `edit::rename` | `RenameError` becomes a message, never a partial edit |
| `codeAction` | `diagnostics().fixes`, `edit::refactor` | each fix marked safe or needs-a-choice |
| `inlayHint` | `types_in(range)`, `layout`, `costs_under` | |
| `codeLens` | `roots()`, `costs_under` | Run, Stress, Trace, peak memory vs judge |
| `semanticTokens/full`, `/range` | `highlights(range)` (new api query) | one classifier, shared with the site |
| `documentSymbol`, `workspace/symbol`, `foldingRange`, `selectionRange` | `outline()`, `syntax()` | |
| `formatting`, `rangeFormatting` | `fmt::format(tree)` via api | byte-identical to `cpl fmt` |
| `prepareCallHierarchy` and its calls | `uses(decl)` | |
| `workspace/executeCommand` `cpl.exec`, `cpl.import`, `cpl.show`, `cpl.clear`; `cpl/command`, `cpl/commands` | spawn `cpl … --json` | the editor forwards and draws |
| `$/cancelRequest` | cancels that request's snapshot work | answers `RequestCancelled` |

Dropped from today's server: `documentColor`, `colorPresentation`, `moniker`,
`linkedEditingRange`, type hierarchy, `inlineValue` (the debugger shows values),
`onTypeFormatting`, `willSaveWaitUntil`, `documentLink`, the `willCreate/Delete/RenameFiles`
hooks. None is in a requirement or the spec.

Crate shape (`cpl-lsp`): `transport` (JSON-RPC framing), `docs` (document store and the one
position converter), `schedule` (main loop, worker pool, cancellation), `features/*` (one small
module per row above, each a pure function `api result -> protocol value`), `commands`
(spawn and stream `cpl`), `settings` (read from the config schema, `distribution.md`).
Feature modules are capped at 300 lines; a longer one is doing analysis that belongs in the
api.

## 3. Data flow

```text
client --didChange--> main loop: docs.apply -> Workspace::apply -> new Snapshot
                                  cancels every in-flight read of older snapshots
client --hover-----> main loop: hand (Snapshot, request) to a worker
worker: api call on the snapshot -> Ok(result) -> protocol value -> reply
                                 -> Err(Cancelled) -> ContentModified (-32801)
diagnostics: after each apply, a worker computes Depth::Syntax (published at once) and then
             Depth::Full on the same snapshot; a newer edit cancels the second.
```

Position encoding: the server offers `utf-8` in `positionEncodings` and falls back to
`utf-16`; `docs` is the only module that converts between protocol positions and api byte
offsets. Native: a worker pool (cores - 1). wasm: the same crate with a message-passing
transport and no threads; requests run in order and cancellation is checked between queries
(`db.md` section 5).

## 4. Invariants

1. Same answers: every feature equals the api answer on the same snapshot (no LSP-side
   filtering beyond protocol shape). Checked by `editor.same-answers` (arch: `cpl-lsp`
   depends on `cpl-api` and plain-data crates only) and by transcript tests.
2. A reply is for the snapshot current when the request arrived or is `ContentModified`;
   never a mix of two revisions.
3. Diagnostics published for version v are never followed by diagnostics for an older v.
4. Formatting output is byte-identical to `cpl fmt` on the same text.
5. Positions round-trip: protocol -> byte offset -> protocol is identity on every char
   boundary for both encodings (property test over the corpus with non-ASCII text).

## 5. Errors

- An api panic is caught at the api boundary (`api.md` section 7) and becomes an
  `InternalError` reply plus one `window/logMessage` with the crash bundle path; the server
  keeps serving. The fuzz suite asserts zero `InternalError` replies.
- Malformed requests: `InvalidParams` naming the field; unknown methods: `MethodNotFound`.
- Cancelled: `RequestCancelled` for `$/cancelRequest`, `ContentModified` for superseded work.
- A command whose `cpl` child fails: the reply carries `{ok: false, code, stderr}`; the
  server never retries.
- A file that does not parse still gets every feature that the api answers on `Missing`
  nodes (`editor.incomplete-files`); a feature that cannot answer returns an empty result,
  not an error.

## 6. Budgets

| What | Budget | Measured by |
|---|---|---|
| keystroke -> full diagnostics, 500-line file | p95 < 50 ms | nightly wall clock (`editor.keystroke-latency`) |
| same, deterministic | queries recomputed for a body edit = that item's chain only | blocking counter test (`db.md` section 6) |
| completion, hover, signature | p95 < 30 ms | nightly |
| semantic tokens, 5,000-line file | < 50 ms | nightly |
| server memory, std loaded plus a 5,000-line file | < 300 MB | nightly |
| `cpl-lsp` source size | < 4,000 lines (today 13.4k) | G4 size caps |

## 7. Tests

- Feature correctness is tested at the api, once (cursor cases and corpus properties in
  `testing.md` section 2: completion replay with recall and rank, hover at every token equal
  to the checker type, definition and references for every use, rename round-trip, edit replay
  equals fresh, broken-file variants). The LSP does not repeat them.
- LSP-only suites (blocking): protocol transcripts (`tests/transcripts/*.jsonl`: request,
  expected reply) for sync, both encodings, cancellation, ordering of diagnostics versions,
  `MethodNotFound`, commands; a mapping test per feature module; position round-trip
  property; fuzz on garbled documents with zero `InternalError`.
- `editors/lsp-matrix.json` stays as the one list of requests every client smoke test sends;
  clients (Neovim, Vim, VS Code, JetBrains; Emacs, Helix, Zed best effort) run it nightly.
- Settings: `editor_settings` test checks each plugin's settings against the config schema.

## 8. Alternatives

| Option | For | Against | Verdict |
|---|---|---|---|
| Server keeps its own analysis (today: `complete.rs` 1,705 lines, `syntax_hover.rs`) | fast to tweak | second implementation of facts; CLI and site disagree | rejected (`editor.same-answers`) |
| Single-threaded loop, no cancellation (today) | simple | one slow request blocks keystrokes | rejected |
| `lsp-server`/`tower-lsp` crate for transport | less code | `tower-lsp` brings async runtime; `lsp-server` is small and sync | adopt `lsp-server` if its build cost is small, else keep `transport.rs` (measure) |
| Server runs tool workflows in-process | no process spawn | `cpl-lsp` would depend on stress/trace/cli crates | rejected: spawn `cpl … --json` |
| Push-only diagnostics | every client supports it | no staged depths, no client-driven cancellation | pull preferred, push fallback |

## 9. Differences from prior designs and code

- Today `$/cancelRequest` is accepted and ignored (`server.rs` line 296); the design cancels.
- Today 57 methods are routed; the design keeps 30 and answers `MethodNotFound` for the rest.
- Completion, syntax hover, outline and explain logic in `cpl-lsp` (about 5,000 lines) move to
  the api or are deleted where the api already answers.
- Wall-clock assertions in `latency.rs` move to nightly; blocking gets the counter test.
- Corpus property tests (`completion_replay`, `hover_tokens`, `edit_replay`, `fuzz`) are
  retargeted to the api and widened from 100 hill-climb ports to the whole corpus (nightly)
  and a fixed sample (blocking).
- Kept: `cpl.exec` and `cpl/command` contract, editor settings table, `lsp-matrix.json`,
  per-editor plugins.
- Adds `highlights(range)` to the api (semantic tokens and site highlighting share it).
