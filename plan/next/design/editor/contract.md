# Contract: api core, language server and playground (first release)

> Status: draft for review (2026-12-03). Once reviewed, this is the contract the build follows;
> a change found while building changes this file first, then the code. It narrows `api.md`,
> `lsp.md` and `web.md` to exact interfaces for the first release on cp-lang.org; what it does
> not cover keeps those designs.

## 0. Scope

First release, on cp-lang.org: diagnostics (with fixes as code actions), hover, completion,
signature help, definition, references, document highlight, rename, formatting, semantic
highlighting, outline, folding, and running a program on the engine with its output or trap.
The same server runs natively (`cpl lsp`, stdio) and in the browser (Web Worker).

Later, unchanged in their designs: costs and layout in hover, inlay hints, code lenses, stress,
trace/replay, DAP, `run_many`, refactors, `cpp` in the playground, call hierarchy,
workspace symbols.

## 1. Crates and edges

| Crate | Holds | Depends on |
|---|---|---|
| `cpl-api` | `Workspace`, `Snapshot`, `FileApi`, `ProgramApi`, result types, `LineIndex`, the JSON schema | compiler crates through `cpl-driver` only; `cpl-syntax`, `cpl-fmt` |
| `cpl-api-edit` | `EditSet`, `apply`, `rename` | `cpl-api` |
| `cpl-lsp` | protocol core: document store, scheduling, feature mappers; transports `stdio` and `messages` | `cpl-api`, `cpl-api-edit`, `cpl-json` |
| `cpl-wasm` | `handle(msg)`: a `cpl-lsp` core on the `messages` transport, std embedded | `cpl-lsp` |

`cpl-driver`'s `facade.rs` (Session, hover, type_at, types_in, complete, definition,
diagnostics) is the seed: its answers move behind `cpl-api` types, and `facade.rs` stops being
public once every caller uses `cpl-api` (checked: no tool crate names `cpl_driver`).

Decision C1. The worker speaks LSP, not a second message enum (`web.md` section 2 changes): the
site editor is already an LSP client (`web/components/editor/intelligence.ts`,
`lsp-actions.ts`), and one server in both places makes "same answers" true by construction.
Non-LSP needs are custom requests on the same connection: `cpl/run`, `cpl/cancelRun`.

## 2. Model

```rust
pub struct Workspace { /* owns the Db; the single writer */ }
impl Workspace {
    pub fn new(config: Config) -> Workspace;
    pub fn apply(&mut self, change: Change) -> Revision;
    pub fn snapshot(&self) -> Snapshot;
}
pub enum Change { SetText { file: FileId, text: Arc<str> }, Remove { file: FileId }, SetConfig(Config) }
pub struct Config { pub checks: Checks, pub judge: JudgeProfile }
pub struct Revision(pub u64);

#[derive(Clone)] pub struct Snapshot { /* Send + Sync; one revision */ }
impl Snapshot {
    pub fn revision(&self) -> Revision;
    pub fn file(&self, file: &FileId) -> Option<FileApi<'_>>;
    pub fn program(&self, root: &FileId) -> Answer<Result<ProgramApi, Vec<Diagnostic>>>;
}
pub type Answer<T> = Result<T, Cancelled>;
pub struct Cancelled;
```

- `FileId` is a workspace-relative path (`main.cp`, `std/list.cp`). Std files are read-only
  members of every workspace.
- Cancellation (C2): `Workspace::apply` bumps a shared revision counter; `Db::get` checks it at
  every query boundary and returns `DbError::Cancelled` for a snapshot older than the
  counter, which the api turns into `Cancelled`. Memoized answers stay valid for the revision
  they were computed in. Natively, readers on other threads see it at their next query; in
  wasm (one thread) a request runs to completion and the check matters between requests.
- Determinism: same snapshot, same call, same answer, natively and in wasm (no hash order,
  clocks or threads in answers).

## 3. Positions

- Every api offset and `Span { file, start, end }` is in UTF-8 bytes, on char boundaries.
- `LineIndex::new(text)` is the only converter: `to_lsp(offset, Encoding) -> (line, character)`
  and `from_lsp(line, character, Encoding) -> Option<u32>`, for `Utf8` and `Utf16`. A position
  past a line's end clamps to the end; past the last line is `None`.
- The server offers `utf-8` in `positionEncodings` and falls back to `utf-16`.

## 4. File calls (first release)

```rust
impl FileApi<'_> {
    pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>>;
    pub fn hover(&self, at: u32) -> Answer<Option<Hover>>;
    pub fn complete(&self, at: u32) -> Answer<Vec<Completion>>;
    pub fn signature_at(&self, at: u32) -> Answer<Option<Signature>>;
    pub fn declaration_at(&self, at: u32) -> Answer<Option<DeclRef>>;
    pub fn uses(&self, decl: &DeclRef) -> Answer<Vec<Span>>;
    pub fn highlights(&self, range: Span) -> Answer<Vec<(Span, Highlight)>>;
    pub fn outline(&self) -> Answer<Vec<OutlineItem>>;
    pub fn folds(&self) -> Answer<Vec<Span>>;
    pub fn format(&self) -> Answer<Result<EditSet, FormatError>>;
}
pub enum Depth { Syntax, Full }
```

| Call | Semantics | Acceptance checks |
|---|---|---|
| `diagnostics` | `Syntax`: parse errors only. `Full`: every stage the file reaches, cheapest first; a stage that cannot run because an earlier one failed adds nothing. Sorted by `(span.start, code)`, no two equal. Same list as `cpl check --json`. | `api.diag-same-as-check` (every check case), `api.diag-spans-in-file` (prefixes and mutants of corpus files) |
| `hover` | The innermost expression, binding or item name at `at`: its type text (the one printer), its declaration and its `///` doc. `None` on whitespace, comments and keywords. | `api.hover-every-token` (type equals the checker's type at every expression token of the check cases) |
| `complete` | Candidates valid at `at`: after `.` the receiver's members (fields, methods, trait methods in scope); otherwise names in scope, std items, keywords. Filtered by the identifier prefix before `at`, ranked by `sort_key` (scope depth, then kind, then name). Each carries the edit replacing the prefix. | `corpus.completion-replay` (delete each identifier in the corpus sample, completing at its start finds it; recall 100%, median rank recorded) |
| `signature_at` | Innermost call whose parens contain `at`: label `name(p1: T1, p2: T2) -> R`, each param's byte range in the label, active param from commas before `at`. Overloaded methods: the one the checker chose, else all candidates. | `api.signature-active` |
| `declaration_at` / `uses` | The declaration a name at `at` refers to (into std too); `uses` returns every reference in the workspace including the declaration's name span. | `api.def-uses-roundtrip` (every use's declaration lists that use) |
| `highlights` | Classifies tokens in `range` into `Highlight` (keyword, type, function, method, field, variable, parameter, constant, domain, number, string, comment, operator, macro-like attribute). Syntax-only classes on files that do not check. | `api.highlight-total` (every non-trivia token gets one class) |
| `outline` / `folds` | Items (fn, struct, enum, trait, impl, domain, global) with children; folds for blocks and multi-line literals. Both from syntax, so a broken file still answers. | `api.outline-broken` |
| `format` | `cpl-fmt` on the file: one `EditSet` with the minimal edits; `FormatError` when the file does not parse. Byte-identical to `cpl fmt`. | `api.fmt-same-as-cli` |

Every call answers on a file that does not parse or check, from what the stages it reached
produced; a call that cannot answer returns empty or `None`, never an error.

## 5. Edits

```rust
pub struct TextEdit { pub span: Span, pub text: String }
pub struct EditSet { pub title: String, pub edits: Vec<TextEdit>, pub safety: Safety }
pub enum Safety { Safe, NeedsChoice }
pub fn apply(text: &str, set: &EditSet) -> Result<String, EditConflict>; // overlap -> conflict
pub fn rename(snap: &Snapshot, decl: &DeclRef, to: &str) -> Answer<Result<EditSet, RenameError>>;
pub enum RenameError { InStd, NotAName, Collides { with: DeclRef }, Unchanged }
```

Rename edits every `uses(decl)` span; after applying, the workspace checks with the same
diagnostics and every former use resolves to the renamed declaration
(`corpus.rename` over every renamable declaration of the check cases). Fixes in
diagnostics are `EditSet`s and apply cleanly to their snapshot (`test.fix-applies`).

## 6. Program calls

```rust
impl ProgramApi {
    pub fn run(&self, input: RunInput, limits: Limits) -> Outcome; // engine backend
}
pub struct Limits { pub steps: u64, pub memory_mb: u64, pub output_bytes: u64 }
pub struct Outcome { pub stdout: String, pub status: Status, pub steps: u64 }
pub enum Status { Exit, Trap(Trap), Limit(LimitKind) }
pub struct Trap { pub code: String, pub message: String, pub span: Option<Span> }
```

The engine polls a cancel flag every 2^16 steps; `cpl/cancelRun` sets it.

## 7. Result types and JSON

Plain data in `cpl-api`, `Clone + Eq + Debug`, serialized through `cpl-json`:
`Diagnostic { code, severity, message, span, labels: Vec<(Span, String)>, notes, help,
fixes: Vec<EditSet> }`, `Hover { span, ty: Option<String>, decl: Option<DeclRef>, doc:
Option<String> }`, `Completion { label, kind, detail, edit: EditSet, sort_key }`,
`Signature { label, params: Vec<(u32, u32)>, active: Option<u32>, doc }`, `DeclRef { file,
name_span, name, kind }`, `OutlineItem { name, kind, span, name_span, children }`.
The schema (`crates/cpl-api/schema.json`, generated and committed, `schema: 1`) is diffed in
review; fields are add-only within a version (`api.schema-current`).

## 8. Language server

| Method | Call |
|---|---|
| `initialize`, `shutdown`, `exit` | capabilities below, encoding negotiation |
| `textDocument/didOpen`, `didChange` (incremental), `didClose` | `Workspace::apply` |
| `textDocument/publishDiagnostics` (push) | `diagnostics(Syntax)` at once, then `Full` on the same snapshot |
| `hover`, `completion`, `signatureHelp` | `hover`, `complete`, `signature_at` |
| `definition`, `references`, `documentHighlight` | `declaration_at`, `uses` |
| `prepareRename`, `rename` | `declaration_at`, `rename` |
| `codeAction` | fixes of the diagnostics under the range |
| `formatting` | `format` |
| `semanticTokens/full` | `highlights` |
| `documentSymbol`, `foldingRange` | `outline`, `folds` |
| `$/cancelRequest` | drops the request; replies `RequestCancelled` |
| `cpl/run`, `cpl/cancelRun` | `ProgramApi::run`, the cancel flag |

Every other method answers `MethodNotFound`; the site client stops sending the ones it uses
today that are not listed (`typeDefinition`, `implementation`, `rangeFormatting`,
`onTypeFormatting`, `inlayHint`, `documentLink`, `prepareCallHierarchy`, `workspace/symbol`).
Invariants: a reply is for the revision current when its request arrived, or
`ContentModified`; diagnostics for version v are never followed by older ones; each feature
module is a pure mapping of an api result (at most 300 lines). Transcript tests in
`tests/transcripts/*.jsonl` cover sync, both encodings, cancellation, version order and
`MethodNotFound` (`test.lsp-protocol`).

## 9. Browser

- `cpl-wasm` exports `handle(msg: &str) -> String`: one JSON-RPC message in, the JSON array of
  messages it produces out (replies and notifications). No threads, clock, file system or
  network (`site.wasm-pure`).
- Std: the std texts are embedded in the wasm (open question S1 measures the size against
  loading modules on demand as today's `web/lib/cpl.ts` does).
- A panic aborts the module: the worker reports it to the page, restarts, and replays the open
  documents (`web/worker`), so a compiler bug costs one request, not the session.
- `web/lib/cpl.ts` keeps its worker and `lspTask` shape; the editor files drop the methods
  §8 removes; `/wasm/cpl.js` and `cpl_bg.wasm` come from `wasm-pack build crates/cpl-wasm`.
- Deploy: `.github/workflows/site.yml` on pushes to main touching `web/`, `crates/`, `std/`,
  `handbook/`, `spec/`: build the wasm, `pnpm --filter cp-lang-web build`, `wrangler deploy`
  with `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`; a browser smoke test (open, type an
  error, see the diagnostic, run) gates the deploy (`smoke.playground`).

## 10. Budgets (first release)

| What | Budget |
|---|---|
| wasm, keystroke to full diagnostics, 200-line file | p95 < 150 ms |
| wasm, worker start to first diagnostics | < 2 s |
| native, hover / complete / signature warm | p95 < 30 ms |
| wasm bundle, gzipped | measured in S1, then fixed as the budget |

## 11. Build order

1. Contract checks named above written as failing cases (cursor directives in the case runner).
2. Thinnest slice: `Workspace` + `diagnostics` -> `cpl-lsp` push diagnostics -> `cpl-wasm` ->
   site worker -> deployed; proves the whole path before features widen.
3. Widen in parallel lanes, each owning its rows of §4–§6 and the matching §8 mappers.

## 12. Open questions (for review)

- S1. Std in the wasm: embed all std text, embed a prebuilt checked std artifact, or fetch
  modules on demand. Measure size and cold start.
- S2. Cancellation: confirm `Db::fork` gives readers an isolated revision cheaply, or design
  the revision check into the memo tables.
- S3. How much of `facade.rs` survives as `cpl-api`'s internals versus a fresh implementation
  over the queries.
- S4. Completion ranking beyond the first release: whether `sort_key` should include usage
  frequency from the corpus.
