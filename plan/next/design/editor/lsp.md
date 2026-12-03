# Language server adapter (`cpl-lsp`)

> Status: draft for review (2026-12-03). Part of `README.md`; folds in review 2 (LSP client on
> paper, gaps B1–B15). Replaces `plan/next/design/lsp.md` for the first release.

## 1. Shape

`cpl-lsp` is a protocol core plus two transports. The core is a state machine with no IO:

```rust
pub struct Server { ws: Workspace, docs: BTreeMap<Uri, Doc>, queue: VecDeque<Job>, enc: Encoding, .. }
impl Server {
    pub fn handle(&mut self, msg: &Value) -> Vec<Value>; // store update, apply, cheap replies
    pub fn tick(&mut self) -> Vec<Value>;                 // one unit of deferred work
    pub fn idle(&self) -> bool;
}
struct Doc { file: FileId, version: i32, text: Arc<str>, index: LineIndex }
```

- `stdio` (native): reads framed messages on one thread, calls `handle`, and runs `tick` on a
  worker pool while the queue is non-empty; the only IO is here (files, `cp.toml`, watched
  files).
- `messages` (wasm): `cpl-wasm` calls `handle` per message and `tick` from the worker's event
  loop until `idle` (`web.md`).
- Feature modules map one api answer to one protocol value each, at most 300 lines; none
  computes a compiler fact (`lsp.no-analysis`: `cpl-lsp` names no compiler crate).

## 2. Lifecycle and capabilities

`initialize` returns exactly (pinned byte for byte by transcript `lsp.t-initialize`):

- `positionEncoding`: `utf-8` if offered, else `utf-16`;
- `textDocumentSync: { openClose: true, change: 2 }`;
- `hoverProvider`, `definitionProvider`, `referencesProvider`, `documentHighlightProvider`,
  `documentFormattingProvider`, `documentSymbolProvider`, `foldingRangeProvider`: `true`;
- `completionProvider: { triggerCharacters: [".", "(", ",", "{"], resolveProvider: false }`;
- `signatureHelpProvider: { triggerCharacters: ["(", ","], retriggerCharacters: [","] }`;
- `renameProvider: { prepareProvider: true }`;
- `codeActionProvider: { codeActionKinds: ["quickfix"] }`;
- `semanticTokensProvider: { legend: §8, full: true, range: false }`;
- `serverInfo: { name: "cpl", version }`.

Before `initialize`: `ServerNotInitialized` (-32002). After `shutdown`: `InvalidRequest`.
`exit` exits 0 after `shutdown`, else 1. An unknown request: `MethodNotFound`; an unknown
notification is ignored (`workspace/didChangeConfiguration` included).

## 3. Documents, URIs, files

- A document under a workspace folder: `FileId::Workspace(folder-relative path)`. Any other
  document (`untitled:`, outside every folder, the site's editors): `FileId::Untitled(n)`, its
  own program root, seeing no other open document.
- Std: `FileId::Std(module)`, URI `file:///std/<module>.cp` in wasm and
  `file://<std dir>/<module>.cp` natively; read-only (edits to it are refused).
- Natively the stdio transport loads `cp.toml` and the workspace's `.cp` files at
  `initialize` and on `workspace/didChangeWatchedFiles`, and answers `Snapshot::missing`;
  an open document's text wins over the disk copy.
- `didChange` content changes apply in order, each to the text the previous produced, in the
  negotiated encoding; a change without a range replaces the text. An invalid range drops the
  document and logs one error; the next full-text change or `didOpen` restores it. A
  non-increasing version is applied and logged.

## 4. Positions

A position maps to a byte offset by the document's `LineIndex` (`core.md` §7; line breaks
`\n`, `\r\n`, `\r`). It resolves to the token whose `[start, end)` contains it, else the
identifier ending exactly at it (`far|` hovers `far`). Spans in other files are converted with
that file's index (`FileApi::text`, `FileApi::line_index`).

## 5. Scheduling, versions, cancellation

- `handle` does only: the document store, `Workspace::apply`, the syntax-diagnostics publish
  and replies that need no checked body (formatting, outline, folding). Everything else is a
  `Job { id, method, revision }` run by `tick`.
- A newer `apply` cancels running and queued diagnostics and semantic-token jobs of older
  revisions (those requests reply `ContentModified`, -32801). Completion, signature help and
  hover finish on the revision of their request (the writer waits for them; their budgets
  bound the wait), unless the client sends `$/cancelRequest`, which replies
  `RequestCancelled` (-32800).
- Stale means a reply or `publishDiagnostics` whose version is below the client's version
  when it is sent; the server never sends one.

## 6. Diagnostics

- Push (`publishDiagnostics`), per open document, carrying that document's version at the
  revision; the server never publishes a lower version than one it has published for a URI.
- No flicker: after `apply` at revision r, each open document whose list changes gets r's
  syntax diagnostics plus the previous full list's deeper diagnostics of items whose text
  did not change (positions mapped through the edits); those inside edited items are
  dropped. Then r's full list replaces it when `tick` finishes it (a newer `apply` cancels
  that). Transcript tests: a type error in item A stays published while item B is edited;
  a completion followed within 1 ms by a `didChange` still gets its list.
- Full is defined in `features/diagnostics.md` (syntax, items, check, ownership, lints at their
  `cp.toml` levels; never link or later stages).
- Std and unopened files are never published.
- Mapping: severity error 1, warning 2, note 3; `code`; `codeDescription.href` from
  `cpl_api::code_page(code)`; `source: "cpl"`; `message` from `Diagnostic::lsp_message()`
  (message, notes, help, as `cpl check` prints them); each label a `relatedInformation`
  with its own file's URI; `tags: [Unnecessary]` for codes the registry marks unused; `data`
  the diagnostic's index for code actions.

## 7. Feature mappings

| Method | Api | Mapping rules |
|---|---|---|
| `hover` | `hover` | markdown: a code block with the type or declaration head, then the doc, then the doc-stated cost; `range` the hovered token |
| `completion` | `complete` | `Completion` from `features/complete.md`; `sortText` = rank zero-padded to 6 digits; `filterText` = label; plain text, no snippets; `isIncomplete: false`; unfiltered (clients filter) |
| `signatureHelp` | `signature_at` | parameter label offsets converted to the negotiated encoding here |
| `definition` | `declaration_at` | a `Location` (std locations use std URIs) |
| `references` | `uses` | `includeDeclaration: false` drops the declaration's own span |
| `documentHighlight` | `uses` within the file | kind `Write` for assignment targets, else `Read` |
| `prepareRename`, `rename` | `name_at`, `rename` | `{range, placeholder}`; `null` off a name; std declarations and invalid names fail with `RequestFailed` (-32803) and one-line messages; `Unchanged` returns an empty edit |
| `codeAction` | full diagnostics at the request's revision intersecting the range | ignores `context.diagnostics`; filters by `context.only`; one `quickfix` per fix, `isPreferred` when it is the diagnostic's only `Safe` fix; versioned `documentChanges` when supported |
| `formatting` | `syntax` + `cpl-fmt` | one minimal `TextEdit` list; none on a file that does not parse |
| `semanticTokens/full` | `highlights` | §8 |
| `documentSymbol`, `foldingRange` | `outline`, `folds` | hierarchical symbols; folds as line ranges |
| `cpl/run` | `ProgramApi` | §9 |

## 8. Semantic tokens

Legend, append-only: types `keyword, type, function, method, property, variable, parameter,
enumMember, number, string, comment, operator, decorator, domain`; modifiers `declaration,
readonly, mutable, defaultLibrary`. Only names get tokens (the grammar colours keywords,
literals and comments); an unresolved name gets none. Tokens are sorted, never overlap, and
are split per line.

## 9. `cpl/run`

Params `{ textDocument, stdin, limits? }`. Result `{ kind: "diagnostics", diagnostics }` when
the program does not build, or `{ kind: "ran", stdout, stdoutLossy, stderr, status:
"exit" | "trap" | "limit", exitCode, trap?: { code, message, location? }, limit?, steps }`.
Running is resumable (`features/run.md`): natively a thread steps it and checks the cancel
flag; in the browser it runs in the run worker (`web.md`). `cpl/cancelRun { id }` stops it.

## 10. Not in the first release

Inlay hints, code lenses, the `cpl.exec`/`cpl.import`/`cpl.show`/`cpl.clear` commands and
`cpl/command(s)`, storage size in hover, `completionItem/resolve`, range formatting, type
definition, implementation, call hierarchy, workspace symbols. Each is a `tests/debt.toml`
row expiring at release 2; `editors/lsp-matrix.json` and `spec/tools/lsp.md`'s conformance
rows are cut to §7 in the same change; editor plugins hide what the server does not
advertise.

## 11. Tests

Transcripts `tests/transcripts/*.jsonl` (`test.lsp-protocol`): initialize, lifecycle errors,
sync with both encodings and all three line breaks, out-of-range changes, version order,
no-flicker diagnostics, cancellation and `ContentModified`, every §7 mapping on a fixture,
`MethodNotFound`. The core is driven directly (no process), natively and under wasm, with
identical outputs (`lsp.wasm-agree`).
