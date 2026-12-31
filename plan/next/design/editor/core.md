# Editor core: workspace, snapshots, incrementality, cancellation, results

> Status: reviewed (2026-12-03; reviews 1 and 5 folded in). Part of `README.md`.

## 1. What it is

`cpl-api` is the only door from a tool to the compiler. It owns the database, turns client
edits into input changes, answers questions at one revision, and returns plain data. Tools
(LSP, wasm, CLI, case runner, docs) never name a compiler crate.

## 2. Today, and why it cannot stay

`cpl-driver`'s `Session` (`facade.rs`) keeps one `Db` behind a `Mutex<Work>` and sets inputs
lazily: the first query of a session whose snapshot differs from what the db holds rewrites
the db's `Source`/`Libraries` inputs, and reads missing library files from disk, under the
lock. Three consequences an editor cannot live with:

1. A reader writes inputs. Two sessions on different snapshots that share the db (`at`)
   alternate rewriting it, so neither keeps warm answers and each recheck is from its
   last set, not from the edit.
2. The whole query runs under one lock: a hover waits for a full diagnostics pass.
3. Nothing stops an obsolete computation: after an edit, the old pass runs to the end.

`cpl-db` itself is sound for the job: red-green memos (`verified`/`changed` per memo, deps
recorded per frame), early cutoff by value, `Db::each` on threads with in-flight waits and
cycle settlement (`db/flight.rs`). What is missing is the writer/reader discipline above it
and a cancellation check inside it.

## 3. The model

```rust
pub struct Workspace { db: Arc<Db>, files: BTreeMap<FileId, Arc<str>>, config: Config, revision: Revision }
impl Workspace {
    pub fn new(config: Config, std: StdSource) -> Workspace;
    pub fn apply(&mut self, changes: Vec<Change>) -> Revision;
    pub fn snapshot(&self) -> Snapshot;
}
#[non_exhaustive] pub enum Change { SetText { file: FileId, text: Arc<str> }, Remove { file: FileId }, SetConfig(Config) }
pub enum StdSource { Embedded, Dir(PathBuf) }      // read once, in `new`, never per query
pub type Revision = u64;                           // the workspace's, one per `apply`
pub type Answer<T> = Result<T, Cancelled>;         // `cpl_db::db::Cancelled`
```

- One writer, salsa's discipline, built on `cpl_db` (landed, `db/cancel.rs`): every api call
  takes a `Db::lease()` for its duration; `apply` calls `Db::write(|db| set inputs)`, which
  marks the write pending (every `get` of a leased query, and `Db::checkpoint()` in long
  queries, then unwinds with `Cancelled`), waits until every lease is back, sets the inputs,
  and lets new leases start. No input changes while a reader runs, so an answer never mixes
  two revisions (db.md 5a.4 by construction).
- A call on a `Snapshot` whose revision is below the workspace's committed revision returns
  `Err(Cancelled)` before any query: a snapshot never answers from another revision's inputs.
- Cancellation unwinds; it is not an error value. The api boundary catches exactly the
  `Cancelled` payload; layer code never sees it, so no `unwrap_or`, `.ok()` or memoized
  `DbError` can turn a cancel into a wrong cached answer (`api.no-swallowed-db`).
- `cpl-db` guarantees (tested: `db.cancel-no-memo`, `db.unwind-stack`): a cancelled or
  panicking compute writes no memo; guards pop the unwound thread's frames, its cycle
  `settling` count and `Db::each` parent edges, and drop its unsettled cycle answers; a
  waiter on a key whose computing thread unwound wakes, checks in and recomputes or unwinds;
  the driver's threads raise a job's panic with its own payload. Native builds keep
  `panic = "unwind"` (a check refuses `abort` in `profile.release`/`profile.ci`).
- The writer waits for at most one checkpoint interval; `bench.keystroke` measures the
  longest, and a query exceeding 20 ms between checkpoints gets one more.
- Wasm has one thread, so nothing runs during `apply` and nothing unwinds there.
- `Snapshot::program(root)` builds under a lease and is cancellable like any call; the
  `ProgramApi` it returns owns its built program as an `Arc` and holds no lease, so a running
  program never blocks `apply` and an edit never affects a started run.

Rejected: a forked db per snapshot (`Db::fork` clones every memo table, O(answers) per
keystroke, and a fork's new answers never reach the next snapshot); multi-version memos (they
buy concurrent readers of two revisions, which an editor never needs).

## 3c. The surface

```rust
impl Snapshot {
    pub fn revision(&self) -> Revision;
    pub fn file(&self, file: &FileId) -> Option<FileApi<'_>>;
    pub fn program(&self, root: &FileId) -> Answer<Result<ProgramApi, Vec<Diagnostic>>>;
    /// Files the roots need that the workspace lacks; the host reads them and applies them.
    pub fn missing(&self) -> Answer<Vec<FileId>>;
}
pub enum Depth { Syntax, Settled, Full }
impl FileApi<'_> {
    pub fn text(&self) -> &Arc<str>;
    pub fn line_index(&self) -> &LineIndex;
    pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>>;
    pub fn hover(&self, at: u32) -> Answer<Option<Hover>>;
    pub fn complete(&self, at: u32) -> Answer<Completions>;
    pub fn signature_at(&self, at: u32) -> Answer<Option<SignatureHelp>>;
    pub fn declaration_at(&self, at: u32) -> Answer<Option<DeclRef>>;
    pub fn name_at(&self, at: u32) -> Answer<Option<(Range, DeclRef)>>;
    pub fn uses(&self, decl: &DeclRef) -> Answer<Vec<Use>>;
    pub fn rename(&self, decl: &DeclRef, to: &str) -> Answer<Result<EditSet, RenameError>>;
    pub fn highlights(&self) -> Answer<Vec<Highlight>>;
    pub fn outline(&self) -> Answer<Vec<OutlineItem>>;
    pub fn folds(&self) -> Answer<Vec<Fold>>;
    pub fn format(&self) -> Answer<Option<Vec<TextEdit>>>;
}
impl ProgramApi { pub fn run(&self, input: RunInput) -> RunHandle; }   // features/run.md
```

`Depth::Syntax` is the file's syntax diagnostics; `Depth::Full` is `features/diagnostics.md`'s
closed list; `Depth::Settled` is syntax and item diagnostics plus the body and ownership
diagnostics of every item whose memo validates without recomputing (`Db::get_if_fresh`,
which validates dependencies and never computes): what `lsp.md` §6 publishes right after an
edit, so unchanged items keep their errors without a recheck.

## 3a. Inputs and identity

```rust
#[non_exhaustive] pub enum FileId { Workspace(Arc<str>), Std(Arc<str>), Library { root: Arc<str>, path: Arc<str> }, Untitled(u32) }
pub struct DeclId { item: ItemPath, local: Option<u32> }   // opaque; item path + local index
pub struct DeclRef { pub id: DeclId, pub revision: Revision, pub name: String, pub kind: DeclKind, pub name_span: Span }
#[non_exhaustive] pub struct Config { pub checks: Checks, pub judge: JudgeProfile, pub lints: LintLevels, pub fmt: FmtConfig }
```

- `FileId` kinds keep a user's `std/list.cp` apart from std's `list` module. URIs, mapped once
  in `cpl-lsp`: natively std's real files under the std dir; in wasm
  `file:///std/<module>.cp`; `untitled:` buffers get `Untitled(n)` numbered per server.
  Edits to std are refused.
- A `DeclRef` names its declaration by item path, not by span; used at another revision it
  is re-resolved by path, and a path that no longer exists answers empty.
- `Config` and every public enum are `#[non_exhaustive]` with constructors, so adding a field
  or variant is not a breaking change.

## 3b. Crates

The authority is `plan/next/architecture.md` (one `cpl-api`); this retires `v2/07`'s
`cpl-facade`/`Session::at` door and `handbook/design/architecture.md`'s facade rows.

| Crate | Holds | Depends on |
|---|---|---|
| `cpl-diag` | stage diagnostics (`Span` item-relative, keyed by `SourceId`) and the edit data `TextEdit`/`EditSet`/`Safety` | `cpl-base` |
| `cpl-api` | `Workspace`, `Snapshot`, `FileApi`, `ProgramApi`, the result types, `LineIndex`, formatting through `cpl-fmt`, `Wire` impls, schema | `cpl-driver`, `cpl-diag`, `cpl-json`, `cpl-fmt` |
| `cpl-api-edit` | `apply`, `rename`, `diff(old, new) -> EditSet` | `cpl-api` |
| `cpl-lsp` | the adapter | `cpl-api`, `cpl-api-edit`, `cpl-json` |
| `cpl-wasm` | `handle(msg)`, `tick()`, `idle()` | `cpl-lsp` |

`arch.toml` gets these rows before the first of them lands. `facade.rs` is deleted: its
callers (`cpl-cases-bin`, the driver's tests) use the api, developer builds through
`cpl_api::dev`. Three of its parts moved: the input diffing of `Session::work` (into `apply`,
minus its disk reads), `verdict`'s exit rule, and `file_roots`/`interactor` (a roots query).
Its editor answers (`hover`, `complete`, `type_at`, `definition`, `word_at`) went with it;
`resolution.md`'s facts replace them.

`cpl-api`'s `Workspace` is this section's: an `Arc<Db>` from `cpl-driver::host`, inputs set
only in `apply` under `Db::write`, every snapshot query under a lease, `Answer<T>` at the
boundary. `Workspace::new(Config, StdSource)`, where `Config` holds the world, the checks and
the judge; in the disk world `apply` also reads the library files the files `use`, inside the
write (decisions.md 796). Open: `Depth::Settled` is unbuilt. `arch.no-facade` keeps the facade's
callers and `word_at` answers at zero (decisions.md 795).

## 4. What one keystroke recomputes

The query chain for one file, with early cutoff (`incremental.md`, "Early cutoff"):

| Query | Key | Recomputed on a keystroke inside a body | Cut off by |
|---|---|---|---|
| `Source` | file | input | — |
| `syntax` | file | yes (whole file; incremental reparse is not needed under the budget) | text equality |
| `items` | file, module | yes; equal unless a signature changed | signature equality |
| `spans` | item | the edited item and the items after it | — |
| `body` | item | the edited item only (spans in a body are item-relative) | typed-body equality |
| `generic` (ownership check) | item | the edited item only | equality |
| `diagnostics` | file | yes, as a merge of per-item diagnostics already computed | — |
| link, ownership lowering, optimization, engine/C++ | program | only for `run`, never for editor answers | — |

Requirements this places on the compiler, each checked:

- R1. Spans inside `body` and `generic` answers are item-relative; the absolute span is
  `spans(item).start + relative` and is added by the api (`incremental.md`, "Identity").
  Check `incr.blank-line-local`: inserting a blank line above an item recomputes no `body`.
- R2. `items` equality ignores bodies: an edit inside a body leaves `items` equal. Check
  `incr.body-edit-local`: one character inside one fn recomputes exactly one `body` and one
  `generic` (the db's `computed` counts).
- R3. Diagnostics per item are an answer of `body`/`generic`, never collected by a walk that
  reruns checks.

Measured (`cpl-dev perf FILE --edit EDITED`, landed): after the per-item body work, one edit
inside a body of a 183-line program rechecks 1 body of 140 and lowers 1 of 128; the front half
of an edit costs about 35 ms natively (`web.md` §1). `incr.body-edit-local` is the
`early_cutoff` driver test. Budgets: requirement `editor.keystroke-latency`.

## 5. Concurrency

- Native: the LSP adapter runs each request on a pool thread with its own lease; `Db::each`
  checks bodies in parallel for diagnostics. A hover during a diagnostics pass reads the
  memos the pass already settled and computes the rest itself (the db's in-flight wait means
  no answer is computed twice).
- Wasm: one thread. Requests run one at a time in arrival order; the adapter drops requests
  for an older document version before running them (`lsp.md`). Running a program happens in
  a second worker (`web.md`), so it never blocks editor answers and is cancelled by
  terminating that worker.

## 6. Determinism and failure

- Same snapshot, same call: same answer, natively and in wasm, single- or multi-threaded
  (`case.parallel-agree` extended to api answers: `api.parallel-agree`).
- A compiler panic natively is caught per request (`catch_unwind` at the adapter), reported
  once per revision as an `ICE` diagnostic at the file start with the panic message, and
  answered as an LSP `InternalError`; the db stays usable (drop-guarded frames). In wasm a
  panic aborts; `web.md` restarts the worker.
- No call returns `Err` for bad input: a broken file answers from what its stages reached
  (`recovery.md`); a position out of range answers empty.

## 7. Positions

Api offsets are UTF-8 bytes into the file text at the snapshot, on char boundaries; an
offset inside a char is rounded down. `LineIndex` (in `cpl-diag`, which renders `file:line:col`; `cpl-api` re-exports it) is the one converter:
`line_col(offset) -> (u32, u32)` in bytes, `to_utf16(offset) -> (u32, u32)`,
`from_utf16(line, col) -> Option<u32>`, `from_utf8(line, col) -> Option<u32>`; columns past a
line's end clamp to it, lines past the end are `None`; `\n`, `\r\n` and `\r` each break a line,
exactly as LSP does, and the compiler's `file:line:col` uses the same index (the lexer's
error for a lone `\r` stays); an offset between `\r` and `\n` rounds down to the end of the
line. Check `api.line-index`: property test round-trips on generated text with astral
chars, CRLF and empty lines.

## 8. Result types

All plain data, `Clone + Eq + Debug`, no references into compiler data, in `cpl-api::types`.
Ranges given to and returned by `FileApi` are `Range { start: u32, end: u32 }` in the file
the call is on.

- **Diagnostics.** Stages produce `cpl_diag::Diagnostic` with item-relative spans. The api
  returns `cpl_api::Diagnostic { file: FileId, range: Range, code, severity, message,
  labels: Vec<(FileId, Range, String)>, notes, help, fixes: Vec<EditSet> }`, made by one
  function from a stage diagnostic and `spans(item)`, so a relative span can never leave the
  api.
- **Authoritative feature types** (their documents give the semantics):

```rust
pub struct Hover { pub range: Range, pub kind: HoverKind, pub title: String, pub ty: Option<String>, pub docs: Option<String>, pub card: Option<Card>, pub notes: Vec<String>, pub decl: Option<DeclRef> }
pub struct Completions { pub items: Vec<Completion>, pub truncated: bool }   // filtered by prefix, at most 200
pub struct Completion { pub label: String, pub kind: CompletionKind, pub detail: String, pub insert: TextEdit, pub edits: Vec<TextEdit>, pub head: Option<String>, pub gives: Option<String>, pub alias: Option<Foreign>, pub docs: Option<String>, pub card: Option<Card>, pub sort: u32 }
pub struct SignatureHelp { pub signatures: Vec<Signature>, pub active_signature: u32, pub active_param: Option<u32> }
pub struct Signature { pub label: String, pub params: Vec<Range>, pub docs: Option<String> }
pub struct Use { pub file: FileId, pub range: Range, pub kind: UseKind }      // Decl | Read | Write
pub enum RenameError { NotInWorkspace, InvalidName, Conflict { at: (FileId, Range), with: DeclRef }, Stale, Unchanged }
pub struct Highlight { pub range: Range, pub kind: TokenKind, pub mods: TokenMods }  // legend: lsp.md §8
pub struct OutlineItem { pub name: String, pub kind: SymbolKind, pub range: Range, pub name_range: Range, pub children: Vec<OutlineItem> }
pub struct Fold { pub start_line: u32, pub end_line: u32, pub kind: FoldKind }
// Built: OutlineItem, SymbolKind, Fold and FoldKind live in cpl-base::tool (the driver, which
// parses, makes them; cpl-api re-exports them). `format` is built as `FileApi::format_edits`
// returning `(Span, String)` edits to whitespace runs (line edits if tokens change).
```

`Hover::notes` is empty in the first release (costs come later). Run's types are
`features/run.md`'s.

A type changes only by adding an optional field in a minor schema version; a removal or a
change of meaning is a major version.

## 9. JSON

`cpl-json` is a hand-written `Value` with no derive. Each result type implements one trait,

```rust
pub trait Wire: Sized { fn to_json(&self) -> Value; fn from_json(v: &Value) -> Result<Self, WireError>; fn schema() -> Schema; }
```

generated by one `wire!` `macro_rules!` per struct or enum, so the encoder, decoder and schema
cannot disagree. `crates/cpl-api/schema.json` is generated from `schema()` and committed;
`api.schema-current` fails when it is stale and `api.schema-compatible` fails when a change
is not additive within the major version. Every message carries `"schema": [major, minor]`.
Built (`cpl-api::wire`): `schema(defs)` takes the named types it reaches and answers a `$ref`,
so recursive types work; a `None` field is left out; `Diagnostic` waits on its api shape (§8).
`api.schema-compatible` walks the file's git history, each commit over the one before it.
Version 2.0 adds `Keyword` to the closed `CompletionKind` enum; a 1.x decoder cannot
read that variant. LSP clients receive the standard keyword kind.

## 10. Open

- Memo retention: removed files leave stale memos; a sweep on `Remove` (drop memos whose
  key's file is gone) keeps a long session's memory flat; `Untitled` memos are swept on `didClose`. Measured by
  `bench.editor-session` (memory after 10k edits within 1.2x of after 100).
