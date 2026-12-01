# 02. Identity, the snapshot and the query database

## Inputs: the snapshot

Everything the compiler knows arrives through a `Snapshot`. Nothing reads a
file, an environment variable or the clock.

```rust
// cpl-next (driver), re-exported through api
pub struct Snapshot {                      // Arc inside; clone is O(1); never mutated in place
    files:    BTreeMap<FileId, Text>,      // user files the session knows
    std:      StdSource,                   // std's module texts + content hash, read once by the tool
    libraries: BTreeMap<FileId, LibraryMap>, // per root: module path -> FileId, from that root's cp.toml
    build:    BuildSettings,               // checks level, judge profile, entry, events on/off, limits
}
impl Snapshot {
    pub fn new(std: StdSource, build: BuildSettings) -> Self;
    pub fn with_file(&self, file: FileId, text: Text) -> Self;
    pub fn without_file(&self, file: &FileId) -> Self;
    pub fn with_libraries(&self, root: FileId, map: LibraryMap) -> Self;
    pub fn with_build(&self, build: BuildSettings) -> Self;
}
```

Database inputs (set only by `Session::at(snapshot)`, which diffs the new
snapshot against the old one and sets only what changed):

| Input | Key | Value | Durability |
|---|---|---|---|
| `FileText` | `FileId` | `Text` | volatile |
| `StdText` | `ModulePath` | `Text` | durable |
| `Libraries` | `FileId` (a root) | `LibraryMap` | volatile |
| `Build` | `()` | `BuildSettings` | volatile |

A query never sets an input. A missing library file is an answer
(`Missing(FileId)`) the tool layer reads, fetches, and feeds back as a new
snapshot; the bound is one round per file.

## Identity

All ids live in `cpl-next-base` and are plain values with `Ord`.

```rust
pub struct FileId(Arc<str>);               // normalized path or "mem:<name>" for unsaved buffers
pub struct ModulePath(Arc<[Sym]>);         // `std.graph.dsu`, `main`
pub struct ModuleId { root: FileId, path: ModulePath } // a file read as a module of one program
pub struct ItemId {                        // stable across edits that do not rename the item
    module: ModuleId,
    name: Sym,                             // `solve`, `Dsu`, `impl Show for V` gets name "impl"
    disamb: Disamb,                        // None | ImplOf(TypeText, TraitText) | Nth(u32) for repeated names / top-level blocks
    parent: Option<Box<ItemId>>,           // methods inside impls and traits
}
pub struct LocalIx(u32);                   // pre-order index of a node inside one item's syntax
pub struct SourceId { item: ItemId, local: LocalIx } // every diagnostic, IR node, event and fact points here
pub enum AnswerKey { Body(ItemId), Instance(ItemId, Targs), Top(ModuleId) }
pub struct BuildKey { root: FileId, entry: Entry, settings: Settings } // interned value, never a hash (V2-A5)
```

Rules:

- **No byte offsets in identity.** Spans inside an item are relative to the
  item's start. The absolute span is `spans(ItemId) -> SpanTable`, the only
  query a blank line above an item invalidates.
- **Ids are by value (V2-A1).** Semantic handles from `cpl-next-ty`
  (`FnId` etc.) are `struct X(ItemNo)`, the stable hash of the item's key, and
  derive `Ord`; an interner is only ever a private cache. Any
  ordered output (instance numbering, C++ function order, diagnostics) is
  sorted by `ItemId`/`SourceId`/`AnswerKey`, which are `Ord`.
- **Instances are keyed by what they are, not when they were found:**
  `InstKey { func: FuncKey, targs: Vec<CTy>, ctx: Vec<ConstValue> }`.
  Link numbers instances by sorting `InstKey`s at the end, never by
  discovery order.
- A diagnostic's position is `SourceId` + a sub-span; line/column are
  computed only when rendering, from `spans`.

## The database

`cpl-next-db` stays as built (memoization, dependency recording, early
cutoff, cycle fixpoint with declared bottom). Additions in step 2 of the
plan:

1. **Durability**: inputs carry `Durability::{Volatile, Durable}`; a query
   that read only durable inputs is not re-verified when only volatile
   inputs changed (one revision counter per durability level).
2. **Persisted std**: the answers of `parse`, `item_tree`, `signature`,
   `body` for std modules are serialized to
   `~/.cache/cpl/std-<compiler-hash>-<std-hash>.bin` by the CLI and loaded
   as pre-verified durable answers. The format is `postcard` over the answer
   types (all derive `serde`). A load failure falls back to computing.
3. **LRU for bodies**: `body` and `lowered` answers of items not read for
   N revisions may be evicted (default unlimited; the LSP sets a cap).

### How a layer declares what it reads

A layer crate never names `Db`. It defines a trait of exactly the facts it
needs, and a pure fn over it. The driver implements the trait by calling
queries. This is the core pattern of the whole compiler.

```rust
// cpl-next-check
pub trait BodyInputs {
    fn build(&self) -> &BuildSettings;
    fn syntax(&self, item: &ItemId) -> Arc<ItemSyntax>;
    fn resolve(&self, scope: ScopeRef, name: Sym) -> Resolution;      // reads scope(ModuleId)
    fn signature(&self, item: &ItemId) -> Arc<Signature>;
    fn impls(&self, tr: TraitId) -> Arc<ImplIndex>;
    fn record(&self, r: &RecordName) -> Arc<RecordSig>;
    fn return_type(&self, item: &ItemId) -> Arc<RetSig>;             // inferred returns, its own query
    fn const_value(&self, c: &ConstKey) -> Result<ConstValue, ConstError>; // the driver runs the pipeline
}
pub fn body(i: &dyn BodyInputs, item: &ItemId) -> BodyAnswer;
pub fn instance(i: &dyn BodyInputs, item: &ItemId, targs: &Targs) -> BodyAnswer;

// cpl-next (driver)
struct Body; impl Query for Body {
    type Key = ItemId; type Value = Arc<BodyAnswer>; const NAME: &str = "body";
    fn compute(db: &Db, k: &ItemId) -> Result<Arc<BodyAnswer>, DbError> {
        Ok(Arc::new(cpl_next_check::body(&DbInputs(db), k)))
    }
}
```

Consequences: a layer is unit-testable with a hand-written `*Inputs`; a
new read is a reviewed change to a trait; there is no "context" struct that
grows to hold the world.

### Every query

The full list. Adding a query means adding a row here.

| Query | Key | Value | Crate computing | Reads |
|---|---|---|---|---|
| `parse` | `FileId` | `Arc<Parse>` (green tree + syntax errors) | syntax | `FileText`/`StdText` |
| `module_file` | `ModuleId` | `Result<FileId, Missing>` | driver | `Libraries`, std index |
| `item_tree` | `ModuleId` | `Arc<ItemTree>` (items, kinds, `ItemId`s, item syntax pointers) | decls | `parse` |
| `item_syntax` | `ItemId` | `Arc<ItemSyntax>` (the item's subtree, relative spans) | syntax via driver | `parse`, `item_tree` |
| `spans` | `ItemId` | `Arc<SpanTable>` | syntax via driver | `parse` |
| `scope` | `ModuleId` | `Arc<Scope>` (imports + own items + prelude) | decls | `item_tree` of the module and of every module it imports |
| `providers` | `Sym` (method name) | `Arc<[ItemId]>` | decls | std/library item index; replaces "reload until fixpoint" |
| `signature` | `ItemId` | `Arc<Signature>` | decls | `item_syntax`, `scope`, other `signature`s it names |
| `impls` | `TraitId` | `Arc<ImplIndex>` + coherence diagnostics | decls | `signature` of every impl of the trait |
| `record` | `RecordName` | `Arc<RecordSig>` | decls | signatures that build it |
| `roles` | `RoleName` | `Arc<[ItemId]>` | decls | attributes of items in loaded modules |
| `return_type` | `ItemId` | `Arc<RetSig>` | check | `body` (cycle: bottom = `Never`) |
| `body` | `ItemId` | `Arc<BodyAnswer>` | check | via `BodyInputs` |
| `instance` | `(ItemId, Targs)` | `Arc<BodyAnswer>` | check | via `BodyInputs`; only for items whose `Signature::per_instance` is true |
| `top` | `ModuleId` | `Arc<BodyAnswer>` | check | program-file top-level statements as one unit |
| `lowered` | `AnswerKey` | `Arc<Lowered>` | lower | `body`/`instance`/`top`, `signature` |
| `linked` | `BuildKey` | `Arc<Linked>` | link | `lowered`, `impl_choice`, `roles` via `LinkInputs` |
| `impl_choice` | `(TraitId, Vec<CTy>)` | `ImplRef` | decls via driver | `impls` |
| `owned` | `BuildKey` | `Arc<Owned>` | own | `linked`, lend summaries |
| `canonical` | `BuildKey` | `Arc<Canonical>` | opt | `owned` |
| `optimized` | `BuildKey` | `Arc<Optimized>` | opt | `canonical` |
| `const_value` | `ConstKey` | `Result<ConstValue, ConstError>` | driver: `canonical` of a const build + `interp::run` | the ordinary pipeline (rule S7) |
| `cpp` | `(BuildKey, JudgeProfile)` | `Arc<CppFile>` | cpp | `optimized` |
| `diagnostics` | `FileId` | `Arc<[Diag]>` | driver | `parse`, item-level answers of the file's items |
| `units` | `FileId` | `Arc<[Unit]>` | driver | the editor's view: per item: kind, span, typed-at table |

Typing-path guarantee: `diagnostics`, `units`, `hover`, `complete`,
`goto` read only queries above `lowered` in this table, so an editor never
waits for link, own, opt or a backend.

### Cycles

Allowed cycles are declared by giving the query a `bottom`:
`return_type` (bottom `Never`, grows to a join), `signature` for recursive
type aliases is not allowed (a cycle there is a decls diagnostic produced
by `cycles.rs`). Every other cycle is a `DbError::Cycle`, which the driver
turns into a `CompilerBug` diagnostic: a cycle means a missing query split.

### Determinism contract

For equal snapshots, every query answer is equal (`Eq`) and every rendered
output (diagnostics text, JSON, IR dump, C++ bytes, events) is
byte-identical, regardless of the order queries were asked in or which
answers were cached. Enforced by the `determinism` suite (08): each case is
built twice in two fresh sessions, once forward and once asking queries in
reverse item order, and the outputs are compared.
