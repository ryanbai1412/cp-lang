# Design: api (the one surface tools use)

Status: design draft, written blind; section 9 compares it with prior designs and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `editor.same-answers`, `cli.json`, `fix.engine`

## 1. Responsibilities

- The only way a tool reaches compiler facts: tools depend on `cpl-api` and `cpl-syntax`, never
  on another compiler crate (guardrail G1).
- Owns the snapshot/workspace model, cancellation, plain-data result types, the JSON schema
  and the edit engine.
- Not responsible for: computing facts (compiler crates do, through the database), protocol
  framing (LSP, DAP, CLI argument parsing), presentation text beyond one canonical rendering
  per fact.

## 2. Consumers and needs (derived from spec/tools/*.md and product journeys)

Columns: CLI, LSP, wasm/playground, fmt, lint, stress/locate, trace/replay/DAP, doc,
contest (build/submit), case runner. `x` = needs it.

| Need | CLI | LSP | wasm | fmt | lint | stress | trace | doc | contest | runner |
|---|---|---|---|---|---|---|---|---|---|---|
| N1 diagnostics with fixes, cheapest stage first | x | x | x | | x | | | | x | x |
| N2 lossless syntax tree (also on broken files) | | x | x | x | x | | | x | | x |
| N3 resolution: declaration of a name, uses of a declaration | x (rename, migrate) | x | x | | x | | | x | | x |
| N4 type of an expression / binding / item | x (explain) | x | x | | x | x | x | x | | x |
| N5 completion candidates at a cursor | | x | x | | | | | | | x |
| N6 signature and active parameter at a call | | x | x | | | | | | | x |
| N7 representation, storage, peak memory, costs | x (explain) | x | x | | x | | | x | x | x |
| N8 checks kept per build and proven ranges | x (explain) | x | | | x | | | | x | x |
| N9 roots: `@alt @gen @check @interactor @test @lint`, parts, multitest | x | x (lenses) | x | | x | x | x | x | x | x |
| N10 input model from the program's reads | x (run validation) | | x | | | x | | | | x |
| N11 build: C++ per judge profile and checks level, size | x | | x | | | | | | x | x |
| N12 run on an engine: fixed / streamed / live input, limits, outcome, trap in source terms | x | x (live values) | x | | x (witness) | x | x | | x | x |
| N13 record, filter, replay a run; step it (DAP) | x | | x | | | | x | | | x |
| N14 profile and coverage counters | x | | | | | | | | | |
| N15 edits: apply a set of text edits safely; mark safe / needs-a-choice | x (fix, migrate) | x | x | x | x | | | | | x |
| N16 doc items: public declarations, signatures, doc comments, examples | x (doc) | x (hover) | x | | | | | x | | x |
| N17 outline: items of a file | | x | x | | | | | | | |
| N18 cancellation of an outdated request | | x | x | | | | | | | |
| N19 cost counters for tests (queries run, ops, allocations) | | | | | | | | | | x |
| N20 cost notes with certainty (proven / estimated / unknown) per loop, container, copy | x (explain) | x | x | | x | | | x | | x |
| N21 one value printer (traces, DAP, live values, trap locals) | x | x | x | | | x | x | | | x |
| N22 evaluate an expression in a paused frame (DAP watch) | | | x | | | | x | | | |
| N23 refactors: extract, inline, add dimension, array to map | | x | | | | | | | | x |
| N24 run many inputs in parallel, results in input order; substitute an alt at call sites | x (test) | | x | | | x | | | x | x |

Every column is a consumer; every row is one api module (section 4). A need served twice is a
design bug (same-answers).

## 3. Model

```rust
pub struct Workspace { /* owns the database; single writer */ }
impl Workspace {
    pub fn new(config: Config) -> Workspace;            // std version, libraries, judge, checks
    pub fn apply(&mut self, change: Change);            // set file text, add/remove file, config
    pub fn snapshot(&self) -> Snapshot;                 // cheap; readers never block the writer
}

#[derive(Clone)]
pub struct Snapshot { /* Send + Sync, immutable view of one revision */ }
impl Snapshot {
    pub fn file(&self, path: &FilePath) -> Option<FileApi<'_>>;
    pub fn program(&self, root: &FilePath, build: BuildSpec) -> Answer<ProgramApi>;
    pub fn std_items(&self) -> Answer<Vec<DocItem>>;
}

pub type Answer<T> = Result<T, Cancelled>;              // every query can be cancelled
```

- A `Change` bumps the revision; queries on older snapshots return `Cancelled` once the writer
  needs exclusive access. LSP and wasm retry on the new snapshot.
- All results are owned plain data defined in `cpl-api` (section 5). No compiler type appears in
  a public signature (checked by the public-surface snapshot, G4).
- Positions are `Span { file: FileId, start: u32, end: u32 }` in bytes. Conversion to
  line/column (UTF-8 for CLI and JSON, UTF-16 for LSP) is one `LineIndex` in the api.

## 4. Modules (one per need)

```rust
impl FileApi<'_> {
    pub fn syntax(&self) -> Answer<cpl_syntax::Tree>;                         // N2
    pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>>;        // N1
    pub fn declaration_at(&self, at: u32) -> Answer<Option<DeclRef>>;          // N3
    pub fn uses(&self, decl: &DeclRef) -> Answer<Vec<Span>>;                   // N3, workspace-wide
    pub fn type_at(&self, at: u32) -> Answer<Option<TypeInfo>>;                // N4
    pub fn types_in(&self, range: Span) -> Answer<Vec<(Span, TypeInfo)>>;      // N4 (inlay, lint)
    pub fn complete(&self, at: u32) -> Answer<Vec<Completion>>;                // N5
    pub fn signature_at(&self, at: u32) -> Answer<Option<Signature>>;          // N6
    pub fn layout(&self, decl: &DeclRef) -> Answer<Option<Layout>>;            // N7
    pub fn checks(&self, build: BuildSpec) -> Answer<Vec<CheckSite>>;          // N8
    pub fn roots(&self) -> Answer<Roots>;                                      // N9
    pub fn input_model(&self) -> Answer<Option<InputModel>>;                   // N10
    pub fn outline(&self) -> Answer<Vec<OutlineItem>>;                         // N17
    pub fn hover(&self, at: u32) -> Answer<Option<Hover>>;                     // composes N4, N7, N16, N20
    pub fn costs(&self) -> Answer<Vec<CostNote>>;                              // N20
}

impl ProgramApi {
    pub fn cpp(&self) -> Answer<Emitted>;                                      // N11: text, size, judge limit
    pub fn run(&self, input: RunInput, opts: RunOpts) -> Outcome;              // N12, Backend::{Reference, Engine}
    pub fn record(&self, input: RunInput, filter: TraceFilter) -> Recording;   // N13
    pub fn replay(&self, rec: &Recording, step: u64, edited: &Snapshot) -> Answer<Replayed>;
    pub fn profile(&self, input: RunInput) -> Answer<Profile>;                 // N14
}

// N24: what to build. Submission strips tests, alts, debug and local-only code; stress
// substitutes a brute force at call sites.
pub struct Job { pub roots: Vec<DeclRef>, pub strip: StripSet, pub substitute: Vec<(DeclRef, DeclRef)>, pub checks: Checks, pub judge: JudgeProfile }
impl ProgramApi {
    pub fn run_many(&self, inputs: Vec<RunInput>, jobs: usize, opts: RunOpts) -> impl Iterator<Item = Outcome>;
    pub fn show(&self, v: &Value, budget: usize) -> String;                   // N21, the only value printer
    pub fn eval(&self, at: &Paused, expr: &str) -> Result<String, Vec<Diagnostic>>; // N22
}

// Journey findings (validation/journeys.md): F5.1 entry, F6.1 interactive, F7.2 compare, F8.1 limits.
pub enum Entry { Main, Call { decl: DeclRef, args: Vec<Value> } }      // RunInput carries one
impl ProgramApi {
    pub fn run_interactive(&self, peer: &ProgramApi, opts: RunOpts) -> (Outcome, Outcome);
    pub fn compare(a: &Recording, b: &Recording) -> Vec<Aligned>;
}
impl FileApi<'_> { pub fn highlights(&self, range: Span) -> Answer<Vec<(Span, Highlight)>>; } // lsp.md: semantic tokens + site
impl FileApi<'_> { pub fn costs_under(&self, limits: &Limits) -> Answer<Vec<CostNote>>; } // input bounds + judge limits

pub mod edit {                                                                   // N15
    pub struct EditSet { pub edits: Vec<TextEdit>, pub safety: Safety }         // Safe | NeedsChoice(Vec<Choice>)
    pub fn apply(text: &str, set: &EditSet) -> Result<String, EditConflict>;
    pub fn rename(snap: &Snapshot, decl: &DeclRef, to: &str) -> Answer<Result<EditSet, RenameError>>;
    pub fn refactor(snap: &Snapshot, kind: Refactor, range: Span) -> Answer<Result<EditSet, RefactorError>>; // N23
}
```

- `hover` is the only composite; it is built from N4/N7/N16 answers, so hover and explain cannot
  disagree (`cost.visible`, `editor.same-answers`).
- Lint is a consumer of `syntax`, `types_in`, `declaration_at`, `checks` and `roots`; library
  `@lint` declarations arrive through `roots`, so a library lint is data like a built-in one
  (`lint.library-declared`).
- `Depth::{Syntax, Names, Types, Ownership, Full}`: the cheapest-first order the editor shows
  (Rlsp.1). It is a request for how far to compute, not a stage name tools must know.

## 5. Result types

Plain data, `Clone + Eq + Debug + ToJson + FromJson`:

- `Diagnostic { code, severity, span, message, rule: Option<RuleId>, labels: Vec<(Span, String)>, fixes: Vec<EditSet> }`
- `Type`: opaque; its queries are its whole surface: `text()` (the one type printer), `range()`,
  `prim()`, `decl()`, `args()`, `implements(TraitId)`, `members()`. Traits are found by path
  once (`trait_at("std.laws.Sample")`), never compared as text, so no tool names a std type
  (`lang.std-ordinary`).
- `CostNote { at: Span, what: LoopCount | Size | Width | Copy | Alloc | Complexity, amount, certainty: Proven { from } | Estimated { how } | Unknown { why } }` (`cost.visible`).
- `DeclRef { file, span, name, kind }`, `Completion { label, kind, detail, edit: EditSet, rank_key }`,
  `Layout { size, align, fields, niche, peak_at_bounds }`, `CheckSite { span, kind, kept, why }`,
  `Outcome { stdout, stderr, status: Exit | Trap(Trap) | Limit(Limit), counters }`,
  `Trap { rule, span, message, locals: Vec<(String, String)>, stack: Vec<Frame> }`.

## 6. JSON

- One schema generated from the result types (`cpl-api/schema.json`, committed). CLI `--json`,
  LSP custom requests, wasm and the case runner all serialize through it.
- Schema changes are visible in review (generated file diff) and versioned by a `schema`
  integer; removing or renaming a field bumps it.

## 7. Errors and invariants

- No user input makes the api panic. A compiler panic inside one unit becomes an `ICE`
  diagnostic at that unit with a crash bundle path; other units still answer.
- Tools never parse source, keep their own cache of compiler answers, or build messages from
  parts of a diagnostic: the tree comes from `FileApi::syntax`, text from the one printer.
- Same snapshot, same question, same answer (deterministic, also in wasm).
- Every `Span` returned lies inside its file; every `DeclRef` resolves in the same snapshot.
- `edit::apply` rejects overlapping edits; every fix the api returns applies cleanly to the
  snapshot it came from (tested: 2.2 fix row of `design/testing.md`).

## 8. Budgets

- `diagnostics(Types)` after a one-line edit in a 500-line file: p95 < 50 ms
  (`editor.keystroke-latency`), measured by O7 recomputation counts in CI, wall clock nightly.
- `hover`, `complete`, `signature_at`: p95 < 20 ms warm on the same file.
- Typing-path queries read one unit plus the signatures it names; their cost does not grow with
  the file (checked by the O7 count gate on fixed edits).
- `cpl-api` builds without any tool crate; a change in a tool never rebuilds it.

## 9. Alternatives

| Option | For | Against | Verdict |
|---|---|---|---|
| Tools use compiler crates directly | no wrapper code | today's state: 291 old-AST uses; any compiler change rebuilds and breaks tools; facts re-derived per tool | rejected |
| LSP-shaped api (UTF-16, LSP types) | LSP is the largest consumer | CLI, wasm, lint are not LSP; protocol leaks into the core | rejected |
| JSON-only api (tools send requests as JSON) | one schema by construction; wasm boundary natural | Rust tools lose types; serialization cost on lint-sized fact sets | rejected for Rust tools; JSON is the wasm and CLI boundary only |
| Wrap the syntax tree in api types | one dependency for tools | duplicates a stable, pure, lossless tree; fmt must be a pure fn of it | rejected: `cpl-syntax` is an allowed tool dependency |
| Expose stage results (`Layer`, IR) | flexible | stage names become public; tools couple to pipeline shape | rejected; `Depth` instead, IR only via `dump-ir` debug command |

## 10. Differences from prior designs and code

Compared after drafting with `handbook/design/next/contracts/09-facade.md` (contract 9), the old
`cpl-facade` and `crates/cpl-next/src/facade.rs`.

| Prior | This draft before comparison | Decision |
|---|---|---|
| Opaque `Type` with queries, `implements(TraitId)`, `trait_at(path)` | structural `TypeShape` enum | adopt prior: a structural enum invites matching on std shapes |
| `costs()` with `Certainty` | no cost notes (only layout) | adopt; my need grid missed it (N20 added) |
| `show` (one value printer), `eval` at a paused frame, `run_many`, `Job` with roots / strip / substitutions, `refactor` | missing | adopt (N21–N24 added) |
| Crash isolated per unit | crash caught per query | adopt prior |
| No tool parses source | tools may depend on `cpl-syntax` | combine: tools get the tree from the api; `cpl-syntax` stays a type dependency so fmt is a pure fn of it |
| `diagnostics(upto: Layer)` | `Depth` | keep `Depth`: stage names stay private |
| `Session::with_file` | `Workspace` writer + `Snapshot` readers | keep mine: one writer, cancellable readers, explicit revisions |
| Unversioned | JSON `schema` integer | keep both: api unversioned, JSON schema versioned for external readers |
| No JSON schema, no position encoding, no numeric budgets, no alternatives | present | keep mine |
| "Facade built first over today's compiler, tools move once, then the pipeline swaps behind it" | not considered | a migration strategy, not an api decision: carried to stage 6 as option S-api-first |
| Old facade's hand-kept `BUILTIN_MEMBERS` tables | completion from the checker | keep mine (spec Rlsp.2 forbids hand tables) |

Method note: four of the misses (costs, show, eval, run_many) came from deriving needs from the
spec's feature list instead of from each consumer's journeys step by step. Stage 4 journey walks
re-derive the need table that way.
