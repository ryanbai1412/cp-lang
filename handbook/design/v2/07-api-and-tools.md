# 07. The API and the tools

## Layering

```text
tools (cli, lsp, lint, doc, stress, contest, wasm, conform)
   └── cpl-facade      Session/Snapshot/Program/Diag in cpl-contract shapes; the only compiler door
         └── cpl-next::api   the driver's public module; only cpl-facade names it
               └── queries over Db -> layer crates
```

Today `cpl-facade` wraps the old pipeline, and the tools also call the old
parser directly (about 80 files in cli, lsp, lint, stress, doc, fmt and
contest name `cpl_syntax::`). So the switch is not a re-point: each tool
is ported (10, step 7) — syntax-only tools (fmt, doc, lint's syntax rules)
onto `cpl-next-syntax`, semantic needs onto `api` queries — with a parity
suite per tool, old vs new, before the old pipeline goes.

## `cpl_next::api` (the driver's whole public surface)

```rust
pub struct Session { db: Db, snapshot: Snapshot }
impl Session {
    pub fn open(s: Snapshot) -> Session;              // computes nothing
    pub fn at(self, s: Snapshot) -> Session;          // keeps the Db; sets only changed inputs
    pub fn snapshot(&self) -> &Snapshot;
    // typing path: never runs link/own/opt/backends
    pub fn diagnostics(&self, f: &FileId) -> Arc<[Diag]>;     // syntax + decls + check
    pub fn units(&self, f: &FileId) -> Arc<[Unit]>;
    pub fn hover(&self, f: &FileId, at: TextSize) -> Option<Hover>;
    pub fn complete(&self, f: &FileId, at: TextSize) -> Vec<Completion>;
    pub fn goto(&self, f: &FileId, at: TextSize) -> Vec<Location>;
    pub fn references(&self, f: &FileId, at: TextSize) -> Vec<Location>;
    pub fn std_docs(&self) -> Arc<DocIndex>;                  // the std doc model, from signatures + doc comments
    // program path
    pub fn program(&self, f: &FileId, entry: Entry) -> Result<Program, Arc<[Diag]>>; // includes own diagnostics
    pub fn verdict(&self, f: &FileId) -> Verdict;             // Accepted | Rejected | Refused(Unbuilt): the one exit rule
    pub fn missing(&self, f: &FileId) -> Vec<FileId>;          // library files the snapshot lacks
}
pub struct Program(Arc<Optimized>, Arc<Canonical>);
impl Program {
    pub fn run(&self, b: Backend, input: &RunInput, sink: &mut dyn Sink) -> Outcome;  // Backend: Engine | Reference
    pub fn cpp(&self, profile: &JudgeProfile) -> Arc<CppFile>;
    pub fn facts(&self) -> &Facts;                             // explain
    pub fn entries(&self) -> &[EntryInfo];                     // tests, alts, checkers, interactors found by role
    pub fn input_schema(&self) -> Option<InputSchema>;         // stress generators (J7), from the reads in main
}
```

## Diagnostics: one type, one printer

```rust
pub struct Diag {
    code: DiagCode,                   // E/W codes from the registry spec/diagnostics.md; Unbuilt has its own namespace U
    stage: Stage, at: Option<SourceRange>, message: String,
    labels: Vec<Label>, help: Vec<String>, fixes: Vec<Fix>, docs: Option<DocLink>,
}
impl Diag { pub fn render(&self, files: &Files) -> String; pub fn json(&self) -> Json; }
```

- Every code is in the registry; a test fails on a code emitted that the
  registry lacks, and on a registry code no test exercises.
- `Unbuilt` is never shown as a user error: the CLI prints "not supported
  yet" with the feature and exits with `Refused` status (exit code 3).
- `verdict` is the single place the exit rule lives.

## Tools over the API

| Tool | Reads | Never does |
|---|---|---|
| `cpl run` | `program`, `Program::run(Engine)`, problem package samples via `cpl-contest` | decide pass/fail from diagnostics text |
| `cpl build` | `program`, `cpp(profile)` | post-process C++ |
| `cpl test` | `Program::entries()` (`@test`), `run` | find tests by name pattern |
| `cpl stress` | entries (`@alt`, `@check`), `input_schema`, `run` in parallel, shrinking over `RunInput` | its own parser of the program |
| `cpl trace` / debugger | `run` with a recording `Sink`, `Recording` replay | its own interpreter |
| `cpl explain` | `facts`, `units` | estimate costs itself |
| LSP | typing-path queries, `program` on save for own diagnostics | hold its own parse state beyond `Session` |
| `cpl fmt` | `cpl-next-syntax` directly | semantic reads |
| `cpl lint` | syntax + `units` (typed info) through the facade | its own type inference |
| `cpl-wasm` | the same facade compiled to wasm32 (Reference backend, or engine when built) | depend on `cpl-cli` |

The CLI binary owns process concerns: files, clipboard, g++, terminal,
parallelism, caches. It turns them into `Snapshot`s and `RunInput`s.
