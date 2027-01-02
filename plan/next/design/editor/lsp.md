# Language server adapter (`cpl-lsp`)

> Status: reviewed (2026-12-03; reviews 2 and 5 folded in). Part of `README.md`.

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

- `stdio` (native): reads framed messages on one thread, calls `handle`, and runs each `step`'s
  task on a thread, up to one per core (§5); the only IO is here (files, `cp.toml`, watched
  files). A frame over 64 MiB is answered `ParseError` (-32700) and skipped unread; a header
  with no length answers the same and ends input, as no next frame can be found.
- `messages` (wasm): `cpl-wasm` calls `handle` per message and `tick` from the worker's event
  loop until `idle` (`web.md`).
- Feature modules map one api answer to one protocol value each, at most 300 lines; none
  computes a compiler fact (`lsp.no-analysis`: `cpl-lsp` depends on `cpl-api`,
  `cpl-api-edit` and `cpl-json` only).

## 2. Lifecycle and capabilities

`initialize` returns exactly (pinned byte for byte by transcript `lsp.t-initialize`):

- `positionEncoding`: `utf-8` if offered, else `utf-16`;
- `textDocumentSync: { openClose: true, change: 2 }`;
- `hoverProvider`, `definitionProvider`, `referencesProvider`, `documentHighlightProvider`,
  `documentFormattingProvider`, `documentSymbolProvider`, `foldingRangeProvider`,
  `inlayHintProvider`: `true`;
- `completionProvider: { triggerCharacters: ["."], resolveProvider: false }`;
- `signatureHelpProvider: { triggerCharacters: ["(", ","], retriggerCharacters: [")"] }`
  (`,` already triggers; `)` asks again, so help moves to the outer call or closes);
- `renameProvider: { prepareProvider: true }`;
- `codeActionProvider: { codeActionKinds: ["quickfix"] }`;
- `semanticTokensProvider: { legend: §8, full: true, range: false }`;
- `serverInfo: { name: "cpl", version: "<public compiler version>" }` (signals.md).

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
  non-increasing version is applied and logged (a warning). A `didChange` with no version
  drops the document as an invalid range does; a `didOpen` with none is not opened.

## 4. Positions

A position maps to a byte offset by the document's `LineIndex` (`core.md` §7; line breaks
`\n`, `\r\n`, `\r`). It resolves to the token whose `[start, end)` contains it, else the
identifier ending exactly at it (`far|` hovers `far`). Spans in other files are converted with
that file's index (`FileApi::text`, `FileApi::line_index`).

## 5. Scheduling, versions, cancellation

- Jobs are taken in queue order. `handle(didChange)` updates its `Doc` (text, version,
  `LineIndex`) and queues an `Apply` of that text, captured then; it does not call
  `Workspace::apply` itself. Consecutive `Apply` jobs merge, so queue order is revision order.
  `handle` replies itself only to what needs no checked body (formatting is a job;
  `initialize`, `shutdown`, unknown methods are not).
- `Server::step` takes the next job: it applies an `Apply` itself, or hands out a `Task` (a
  snapshot and the documents as asked, `Send`) that a host runs on any thread and gives back
  to `Server::finish`; `tick` is `step`, run, `finish` on one thread (the browser, tests).
  `cpl lsp` runs tasks on threads, up to one per core, and keeps reading messages.
- One rule says which jobs an edit supersedes (`Job::superseded_by_edit`): those whose answer
  is about the old text: diagnostics, semantic tokens, inlay hints, formatting, code actions, rename,
  and a `cpl/run` not yet started. When an `Apply` is queued, the queued ones are dropped,
  each request answered `ContentModified` (-32801) at once. A running one is cancelled when
  the `Apply` takes its write (`Db::write` unwinds its lease) or, finishing after an edit
  came, answers `ContentModified` and publishes nothing. Every other request stays ahead of
  the `Apply` and answers at its revision; an `Apply` waits (`Step::Wait`) for those running.
  A started run is the program as asked; edits do not stop it.
- `$/cancelRequest` drops a queued job and replies `RequestCancelled` (-32800); a running
  one answers as it would have (open: `cpl-db` cancels every lease at once, so stopping one
  running query needs a per-lease cancel flag).
- A request carries no version; it answers at the revision of the last `Apply` before it in
  the queue, and its positions use that revision's `LineIndex` (`Task` checks the snapshot
  holds the very text its `Doc` does).
- Stale means a reply or `publishDiagnostics` whose version is below the client's version
  when it is sent; the server never sends one.

## 6. Diagnostics

- Push (`publishDiagnostics`), per open document, carrying that document's version at the
  revision; the server never publishes a lower version than one it has published for a URI.
- No flicker: after `Apply` at revision r, each open document whose list changes gets
  `Depth::Settled` at r (syntax and item diagnostics plus the body diagnostics of items whose
  answers still hold), then `Depth::Full` at r when its job finishes (a newer `Apply` drops
  that). Transcript tests: a type error in item A stays published while item B is edited; a
  completion queued before a `didChange` gets its list (no tick between them).
- Full is defined in `features/diagnostics.md` (syntax, items, check, ownership, lints at their
  `cp.toml` levels; never link or later stages).
- Std and unopened files are never published.
- Mapping: severity error 1, warning 2, note 3; `code`; `codeDescription.href` from
  `cpl_api::code_page(code)`; `source: "cpl"`; `message` from `Diagnostic::lsp_message()`
  (message, notes, help, as `cpl check` prints them); each label a `relatedInformation`
  with its own file's URI; `tags: [Unnecessary]` for codes the registry marks unused; `data`
  the diagnostic's index for code actions.
- When notes or help exist, `details` also supplies `{ headline, notes, help, helpIsFix }`
  for cards. Hide help only if `helpIsFix` and the card shows fix rows; read-only
  editors still show it. The standard `message` remains complete for other clients.
- A quick fix may carry `data.preview: { code, when? }`: the expression after
  applying the edits and, when alternatives exist, when to choose it. Clients
  show `title` without a preview and always apply `edit`, never the preview.

## 7. Feature mappings

| Method | Api | Mapping rules |
|---|---|---|
| `hover` | `hover` | markdown: a code block with the type or declaration head, then the doc, then the doc-stated cost; `range` the hovered token; beyond LSP, `card`: the head (`title`, `type`) and the same doc in parts (`Card` of `crates/cpl-api/schema.json`: summary, more, params, examples, facts, related; a part the doc lacks is left out), for a client that lays out a card (`handbook/design/ux/editor-hover.md`) |
| `completion` | `complete` | `Completion` from `features/complete.md`; `sortText` = rank zero-padded to 6 digits; `filterText` = label, or the other library's name the typed text matched, sent again as `alias` = `{lib, name}`; plain text, no snippets; `isIncomplete` = `truncated` (the api filters by prefix and returns at most 200); beyond LSP, `gives` and, for an item with a head, `card`: the head (`title`) and the doc in parts as hover's, for a client that lays out a row's type, cost and gloss and the selected row's card (`handbook/design/ux/editor-completion.md`) |
| `signatureHelp` | `signature_at` | parameter label offsets converted to the negotiated encoding here |
| `definition` | `declaration_at` | a `Location` (std locations use std URIs) |
| `references` | `uses` | `includeDeclaration: false` drops the declaration's own span |
| `documentHighlight` | `uses` within the file | kind `Write` for assignment targets, else `Read` |
| `prepareRename`, `rename` | `name_at`, `rename` | `{range, placeholder}`; `null` off a name; std declarations and invalid names fail with `RequestFailed` (-32803) and one-line messages; `Unchanged` returns an empty edit |
| `codeAction` | full diagnostics at the request's revision intersecting the range | ignores `context.diagnostics`; filters by `context.only`; one `quickfix` per fix, `isPreferred` when it is the diagnostic's only `Safe` fix; versioned `documentChanges` when supported |
| `formatting` | `format` | one minimal `TextEdit` list; none on a file that does not parse |
| `semanticTokens/full` | `highlights` | §8 |
| `inlayHint` | `inlay_hints` | type (`kind: 1`), at the end of each unannotated `let` or `var` binding in the requested range, including destructured names; use hover's inferred type and omit unknowns |
| `documentSymbol`, `foldingRange` | `outline`, `folds` | hierarchical symbols; folds as line ranges |
| `cpl/run` | `ProgramApi` | §9 |

## 8. Semantic tokens

Legend, append-only: types `keyword, type, function, method, property, variable, parameter,
enumMember, number, string, comment, operator, decorator, domain, typeParameter, namespace`; modifiers `declaration,
readonly, mutable, defaultLibrary`. Only names get tokens (the grammar colours keywords,
literals and comments); an unresolved name gets none. Tokens are sorted, never overlap, and
are split per line.

## 9. `cpl/run` and `cpl/build`

Params `{ textDocument, stdin, record?: boolean, caseSpans?: boolean, limits?: { steps?, outputBytes? } }`. A limit is clamped to
`[0, Limits::default()]`, the server's maxima. Result `{ kind: "diagnostics", diagnostics }`
when the program does not build, or `{ kind: "ran", stdout, stdoutLossy, truncated, stderr,
status: "exit" | "trap" | "limit" | "cancelled", exitCode?, trap?: { code, message,
location? }, limit?, steps, recording? }`. `stdoutLossy` when stdout was not UTF-8 (replaced with U+FFFD),
`truncated` when stdout passed `outputBytes` (the rest is dropped and the run goes on).
With `caseSpans: true`, the first 4096 multitest calls return as `caseSpans` entries
`{input: [start,end], output: [start,end], complete}` with half-open UTF-8 byte offsets
in stdin and stdout. A stopped call is incomplete. `countedCases` distinguishes a count
read before the first call from `until_eof`. Both fields are absent without calls or
when output is truncated or lossy.
The build is `Snapshot::prepare_run` under a lease. An edit before the run is taken supersedes it
(`ContentModified`, §5); once taken, an edit never affects it (core.md §3). Running is
resumable (`features/run.md`): natively a thread steps it and checks the cancel flag; in the
browser the page sends `didOpen` with the text and then `cpl/run` to the run worker's own
`Server` (`web.md` §3). The notification `cpl/cancelRun { id }` names the run's request: a
queued run answers `RequestCancelled`, a started one stops at its next slice and answers
`status: "cancelled"`. Only a host that calls `Server::allow_runs` serves `cpl/run` (native
and the run worker); the browser's language worker answers it `MethodNotFound`.

On the same document, optional `stress` selects one operation. The run worker
keeps the current document open across roles and each execution starts fresh.

- `{action: "plan"}` returns `kind: "plan"`, alternative names and targets,
  generators and independent read bounds. Source offsets count UTF-16 code
  units. Bounds are decimal strings so JavaScript preserves all integer bits.
- `{action: "generate", seed, index}` draws the zero-based case in the CLI
  seed stream. Inferred inputs return `{kind: "generated", input}`. A custom
  generator runs with empty stdin and returns the usual run result.
- `{action: "brute", name}` runs the named program alternative or substitutes
  the named function and runs the driver on `stdin`. The browser compares
  printed tokens using the Tests policy. Execution limits and cancellation
  apply to generator and brute runs. Malformed requests return `kind: "invalid"`.

Only `record: true` includes `recording: { truncated: boolean, events: Event[] }` on a
`ran` result. The same execution supplies the output, status, steps and events, including
the prefix before a trap, cancellation or step limit. A trap keeps its usual location.
Showing values consumes engine steps. Each event has this shape:

```ts
type Event = {
  kind: "enter" | "exit" | "write" | "bind"
  name: string
  func: string
  frame: number
  depth: number
  values: string[]
  range?: Range
  binding?: string
}
```

- At top level `frame` and `depth` are zero. Each user call opens a unique frame.
  Entry and exit both name the callee and belong to its frame and depth. Their
  `values` show arguments in order and the result, when available (Rtrace.7–9).
- `write` names a top-level binding. Group by `binding` across frames. `bind`
  names a parameter or local, including later writes. Group by `(frame, binding)`.
  Binding IDs are opaque within this recording. A repeated value still records a write.
- `func` names the executing function. `range` uses the negotiated position encoding
  in the original document, where the event has a user site. Entry, parameters and
  implicit returns use the declaration. Writes and explicit results use expression sites.
- The engine keeps a prefix of at most 10,000 events and 1 MiB of payload
  (UTF-8 names and values plus 24 bytes per value). The first event that would
  exceed either budget seals the prefix and sets `recording.truncated`. Execution
  continues. The prefix can end inside a call. The top-level `truncated` flag
  applies only to stdout.

`cpl/build` takes `{ textDocument }` and builds the program on the same hosts for the judge the
file names with `// judge:` (else `generic`; a name cpl does not know answers `InvalidParams`),
with every check off (`Snapshot::emit_cpp`). Its result is `{ kind: "diagnostics", diagnostics }`
or `{ kind: "built", cpp, bytes, limit, fit, judge: { name, title } }`: the C++ the judge takes,
headed by the compiler version and the CP Lang source; its size in UTF-8 bytes; the judge's source limit; `fits`, `warn`
or `over` against it (decision 762); and the judge. The playground's Copy C++ builds and copies
it in one click, over the limit too, with a warning.

## 10. Not in the first release

Every other method answers `MethodNotFound`; the site client stops sending `typeDefinition`,
`implementation`, `rangeFormatting`, `onTypeFormatting`, `documentLink`,
`prepareCallHierarchy` and `workspace/symbol`. Other inlay hints, code lenses, the `cpl.exec`/`cpl.import`/`cpl.show`/`cpl.clear` commands and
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
