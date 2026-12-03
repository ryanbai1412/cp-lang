# Editor core: workspace, snapshots, incrementality, cancellation, results

> Status: draft for review (2026-12-03). Part of `README.md`. Reviewed for durability, and for
> incrementality and cost.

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
pub struct Workspace { shared: Arc<Shared>, files: BTreeMap<FileId, Arc<str>>, config: Config }
struct Shared { db: Db, pending: AtomicU64, readers: Readers }

impl Workspace {
    pub fn new(config: Config, std: StdSource) -> Workspace;
    pub fn apply(&mut self, changes: Vec<Change>) -> Revision;
    pub fn snapshot(&self) -> Snapshot;
}
#[non_exhaustive] pub enum Change { SetText { file: FileId, text: Arc<str> }, Remove { file: FileId }, SetConfig(Config) }
pub enum StdSource { Embedded, Dir(PathBuf) }      // read once, in `new`, never per query
impl Snapshot {
    pub fn revision(&self) -> Revision;
    /// Files the roots need that the workspace lacks (libraries named in `cp.toml`); the host
    /// reads them and applies them as `SetText`. The api itself does no IO.
    pub fn missing(&self) -> Answer<Vec<FileId>>;
}
```

- One writer, salsa's discipline. `apply` (1) stores the next revision in `pending`; (2) waits
  until every reader has dropped (`Readers` is a count and a condvar; every api call holds one
  for its duration, and a `Snapshot` holds none while idle); (3) sets the changed inputs;
  (4) returns. Readers never set an input, and an answer never mixes two revisions, because
  no input changes while any reader runs (db.md 5a.4 by construction).
- Cancellation unwinds; it is not an error value. `Db::get` checks `pending > revision` at
  entry, in each `Db::each` worker, and at checkpoints a long single query places between
  waves (link per instance, optimizer passes); on cancel it calls
  `std::panic::resume_unwind(Box::new(Cancelled))`. The api boundary catches exactly that
  payload and returns `Err(Cancelled)`. Layer code never sees it, so no `unwrap_or`, `.ok()`
  or memoized `DbError` in the driver can turn a cancel into a wrong cached answer.
- `cpl-db` invariants this adds: a memo is never written while unwinding; a drop guard pops
  the thread's `Stack` frames and in-flight claims on unwind (today only flight waits have
  one, `Landing`); a waiter on a key whose computing thread unwound recomputes it or unwinds
  itself. Tests: `db.cancel-no-memo` (a write during a long query yields `Cancelled` and no
  memo for it), `db.unwind-stack` (stack and claims empty after a cancelled and after a
  panicking query); arch check `api.no-swallowed-db` bans `.ok()`/`unwrap_or*` on
  `Db::get` results in compiler crates.
- The writer waits for at most one checkpoint interval. `bench.editor-keystroke` measures the
  longest interval; a query that exceeds 20 ms between checkpoints gets one more.
- Wasm has one thread, so nothing runs during `apply`: no unwinding is needed there (and
  wasm aborts on panic). Requests between edits are coalesced by the adapter (`lsp.md`).
- A `ProgramApi` (from `program(root)`) owns its linked program as an `Arc` and holds no
  reader, so a running program never blocks `apply`.

Rejected: a forked db per snapshot (`Db::fork` clones every memo table, O(answers) per
keystroke, and a fork's new answers never reach the next snapshot); multi-version memos (they
buy concurrent readers of two revisions, which an editor never needs).

## 3a. Inputs and identity

```rust
#[non_exhaustive] pub enum FileId { Workspace(Arc<str>), Std(Arc<str>), Library { root: Arc<str>, path: Arc<str> }, Untitled(u32) }
pub struct DeclId { item: ItemPath, local: Option<u32> }   // opaque; item path + local index
pub struct DeclRef { pub id: DeclId, pub revision: Revision, pub name: String, pub kind: DeclKind, pub name_span: Span }
#[non_exhaustive] pub struct Config { pub checks: Checks, pub judge: JudgeProfile, pub lints: LintLevels, pub fmt: FmtConfig }
```

- `FileId` kinds keep a user's `std/list.cp` apart from std's `list` module; the URI mapping
  (`file://`, `cpl-std:`, `untitled:`) lives once in `cpl-lsp`.
- A `DeclRef` names its declaration by item path, not by span; used at another revision it
  is re-resolved by path, and a path that no longer exists answers empty.
- `Config` and every public enum are `#[non_exhaustive]` with constructors, so adding a field
  or variant is not a breaking change.

## 3b. Crates

The authority is `plan/next/architecture.md` (one `cpl-api`); this retires `v2/07`'s
`cpl-facade`/`Session::at` door and `handbook/design/architecture.md`'s facade rows.

| Crate | Holds | Depends on |
|---|---|---|
| `cpl-diag` | `Span` (with `FileId`), `Diagnostic`, and the edit data `TextEdit`/`EditSet`/`Safety` (`Fix` becomes `EditSet`) | `cpl-base` |
| `cpl-api` | `Workspace`, `Snapshot`, queries' public answers, `LineIndex`, `Wire` impls, schema | `cpl-driver`, `cpl-diag`, `cpl-json` |
| `cpl-api-edit` | `apply`, `rename`, `diff(old, new) -> EditSet` | `cpl-api` |
| `cpl-lsp` | the adapter; formatting through `cpl-fmt` on `FileApi::syntax()` | `cpl-api`, `cpl-api-edit`, `cpl-fmt`, `cpl-json` |
| `cpl-wasm` | `handle(msg)` | `cpl-lsp` |

`arch.toml` gets these rows before the first of them lands. `facade.rs` is deleted when
`cpl-api` lands; its only callers are `cpl-cases-bin` and seven tests, which move to the api.
It keeps three things, moved: the input diffing of `Session::work` (into `apply`, minus its
disk reads), `verdict`'s exit rule, and `file_roots`/`interactor` (a roots query).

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

Costs are measured, not assumed: `bench.editor-keystroke` (spike S5, before the build) types
the 30 longest corpus solutions character by character into a native and a wasm workspace and
records per-query time. The budgets in `web.md` are fixed from those numbers; if one stage
misses them, this table changes before the build.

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
offset inside a char is rounded down. `LineIndex` (in `cpl-api`) is the one converter:
`line_col(offset) -> (u32, u32)` in bytes, `to_utf16(offset) -> (u32, u32)`,
`from_utf16(line, col) -> Option<u32>`, `from_utf8(line, col) -> Option<u32>`; columns past a
line's end clamp to it, lines past the end are `None`; `\n`, `\r\n` and `\r` each break a line,
exactly as LSP does, and the compiler's `file:line:col` uses the same index (the lexer's
error for a lone `\r` stays); an offset between `\r` and `\n` rounds down to the end of the
line. Check `api.line-index`: property test round-trips on generated text with astral
chars, CRLF and empty lines.

## 8. Result types

All plain data, `Clone + Eq + Debug`, no references into compiler data. There is one
`Diagnostic` type, `cpl_diag::Diagnostic` (code, severity, message, span, labels, notes, help,
fixes as `EditSet`s, witness); the api does not wrap it. Its `Span` carries a `FileId`.
Feature results (`Hover`, `Completion`, `Signature`, `Highlight`, `OutlineItem`, `Outcome`)
are defined in their feature documents and live in `cpl-api::types`. Ranges given to the api
are `Range { start: u32, end: u32 }` within the file the call is on, never a `Span`.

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

## 10. Open

- S2 (from the contract) is answered by section 3 (review 1 agrees: salsa's model, not forks).
- S5. `bench.editor-keystroke` numbers, which fix section 4's table or change it.
- Memo retention: removed files leave stale memos; a sweep on `Remove` (drop memos whose
  key's file is gone) keeps a long session's memory flat. Measured by
  `bench.editor-session` (memory after 10k edits within 1.2x of after 100).
