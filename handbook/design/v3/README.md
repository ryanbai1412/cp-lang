# cpl architecture, v3

**Status:** adopted 2026-11-30 (Devin, sole owner). Replaces `handbook/design/v2/`
where they differ; v2's pages stay as background and are cited by number where v3
keeps a decision unchanged. The exhaustive rules, each with its check, are in
[reference.md](reference.md). The critique of v2 that led here is
[review-of-v2.md](review-of-v2.md). How we get there, and what "there" is, is
[plan.md](plan.md).

This page is the picture. Read it once; agents then work from the reference.

## 1. What the architecture is for

CPL has to be three products at once, and the architecture is the thing that
keeps them one product:

| Product | Needs from the compiler | Hard number |
|---|---|---|
| A contest language (`cpl run`, `cpl build`) | correct, deterministic, fast to compile and run | warm `cpl run` of 200 lines < 300 ms; C++ ≤ 32 KB |
| An editor (`cpl lsp`, browser playground) | per-item answers, error recovery, no whole-program pass while typing | keystroke → diagnostics p95 < 50 ms |
| A debugger and stress lab (`cpl stress`, `cpl trace`) | one event stream that every backend agrees on | interp = engine = C++ on every corpus case |

Everything below follows from asking: *what shape lets each of these grow for a
year without the others breaking, and without an agent quietly smearing one
concern into another?*

## 2. The picture

```text
                ┌──────────────────────── tools ────────────────────────┐
                │ cpl-cli  cpl-lsp  cpl-lint  cpl-fmt  cpl-stress  ...    │  process concerns:
                │ cpl-wasm cpl-conform cpl-doc cpl-contest               │  files, g++, terminal,
                └───────────────┬─────────────────────────┬─────────────┘  threads, caches
                                │ only door                │ (fmt only)
                          ┌─────▼─────┐               ┌────▼──────┐
                          │  cpl-api  │               │ cpl-syntax│
                          └─────┬─────┘               └───────────┘
                     Session, Snapshot, Program, Diagnostic, Outcome (plain data)
                          ┌─────▼──────┐
                          │ cpl-driver │  the only crate that sees the Db:
                          └─────┬──────┘  one query per layer entry point, ≤ 40-line fns
          ┌──────────┬──────────┼───────────┬──────────┬──────────┐
     FRONT END       │     MIDDLE END       │      BACK END (siblings)
   syntax → decls → check → lower → link → own → opt → interp | engine | cpp
     (per item, no IR)       (per answer, then per build)   (read one IR stage each)
          └──────────┴──── every layer: fn(&dyn XInputs, key) -> Answer ────┘
                                │ reads
            cpl-ir (node kinds, ops, verify, print/parse)   cpl-types (Ty, CTy, ids, Intr)
            cpl-base (FileId, ItemId, SourceId, Sym, Span, Msg)   cpl-query (generic Db)
            cpl-std (std's text, data only; binaries and tests feed it into a Snapshot)
```

The names are the post-rename names. Until the old pipeline is deleted the
compiler crates keep the `cpl-next-` prefix and the driver is `cpl-next`
(plan.md, step R).

## 3. Seven ideas

**1. Layers are pure functions; the driver is a switchboard.** A layer crate
exports `fn answer(inputs: &dyn XInputs, key: &Key) -> Answer`. It cannot see
the database, files, the clock, the environment, threads or stdout, because its
crate does not depend on anything that could give it those, and the lints that
cover what `std` hands out anyway are denied in its manifest. The driver
implements every `*Inputs` trait by calling queries. A driver function that
grows past 40 lines, or that `match`es on a layer's node kinds, is a layer's
logic in the wrong crate, and `xtask arch` says so.

```rust
// cpl-check (a layer)                      // cpl-driver
pub trait BodyInputs {                      struct Body; impl Query for Body {
    fn signature(&self, i: &ItemId)             type Key = AnswerKey;
        -> Arc<Signature>;                      fn compute(db: &Db, k: &AnswerKey) -> Answer<Body> {
    fn resolve(&self, at: ScopeRef, n: Sym)         Ok(Arc::new(check::body(&In(db), k)))
        -> Resolution;                          }
    /* exactly what bodies read */          }
}
pub fn body(i: &dyn BodyInputs, k: &AnswerKey) -> BodyAnswer;
```

**2. Identity is by value and edit-stable.** `ItemId` is a path (module, name,
disambiguator, parent), never a byte offset or an interning index. `SourceId` is
`(ItemId, local pre-order index)`. Semantic handles (`FnId`, `TypeId`, …) wrap
the item's stable hash and derive `Ord`; any ordered output sorts by them. A
blank line above an item invalidates only the span table. (v2 02, V2-A1.)

**3. One owner per fact, enforced by visibility.** Each decided fact has a type
whose constructor is `pub(crate)` in its owner: `ImplRef` in decls, a closed
`FnSet` in link, a decided `Mode` in own, `Removed` in opt. Nobody else can make
one, so nobody else can decide one. Where visibility cannot express it, a named
row in `arch.toml [owners]` does.

**4. Std is a library, fed in as data.** `cpl-std` is a data crate: std's source
text and its content hash. Only binaries and test kits depend on it; they put it
into the `Snapshot` like any other file (durable input). No compiler crate has a
`build.rs`, embeds std, or reads a directory. No crate after the parser branches
on a module, type, fn or decorator name: std's powers are declared roles and
the intrinsic table, which user libraries may use too.

**5. One IR, staged, many readers.** Lowering produces generic IR; link
produces concrete IR; own decides every move/copy/lend/drop; opt produces
`Canonical` (meaning complete) then `Optimized` (proof-backed rewrites only).
Interp reads both stages (so opt bugs bisect), engine and C++ read `Optimized`.
Backends are siblings: their agreement is a test, never shared code. Operation
meaning has one home (`ir::ops`), and every `Intr` is matched exhaustively, with
no `_` arm, in every consumer.

**6. Tools see one door.** `cpl-api` is the public surface: `Session`,
`Snapshot`, `Program`, `Outcome`, `Diagnostic`, `Hover`, `Completion`,
`FactView`, all plain data or opaque handles. Tool crates depend on `cpl-api`
(and `cpl-syntax` for formatting and highlighting) and on nothing else in the
compiler. The CLI owns process concerns and turns them into snapshots and run
inputs.

**7. Every rule has a check, and the checks are cheap.** In order of
preference: the crate graph (cannot compile), visibility (cannot construct), a
denied lint in the crate manifest (cannot pass clippy), a `cargo xtask arch`
rule (< 2 s, no compile), a test. Prose and review are not enforcement. Known
violations are rows in one shrink-only `arch-allow.toml`; the end state is an
empty file.

## 4. A request, end to end

`cpl run a.cp` on a warm session:

```text
cli: read a.cp, cp.toml           → Snapshot { files, std (from cpl-std), build }
api: Session::at(snapshot)        → sets changed inputs only (one FileText)
api: session.program(file, Main)  → driver: optimized(BuildKey)
       optimized ← canonical ← owned ← linked ← lowered(AnswerKey)* ← body(AnswerKey)*
       ← signature(ItemId)* ← scope(ModuleId) ← item_tree ← parse(FileId)
       every arrow is a memoized query; unchanged items cut off early
api: program.run(Engine, input, sink) → Outcome::Finished { stdout, .. }
cli: compare against samples, print
```

The editor uses the same session but stops at `body`: the typing path never
runs link, own, opt or a backend.

## 5. How it stays this way

| Slop an agent might write | What stops it |
|---|---|
| a layer reads a file, env var, clock or prints | `[lints]` + per-crate `clippy.toml` `disallowed-methods` in every layer crate (clippy fails) |
| a layer reaches into the database or a later layer | crate graph in `arch.toml`, checked against `cargo metadata` |
| a tool calls a compiler internal | crate graph: tools may name only `cpl-api`, `cpl-syntax` and plain-data crates |
| logic piles up in the driver | `driver-thin`: driver fns ≤ 40 lines, no layer node-kind paths in driver code |
| a second impl selector / value formatter / verdict rule | `pub(crate)` constructors of the decided types; `[owners]` rows otherwise |
| std gets a secret power | `no-name-gates` (no name literals compared after parsing) and `intrinsics-specced` |
| nondeterminism | `HashMap`/`HashSet` disallowed in answer types; determinism suite in the fast gate |
| god files and fns | file ≤ 1,200 lines, fn ≤ 150 lines (clippy `too_many_lines`), allowlisted debt shrinks only |
| a conformance case silently gets worse | `status.tsv` regression rule in CI; `--bless` checked against the base |
| process creep | no pre-push hook, pre-commit ≤ 3 s, local gate ≤ 60 s, CI fast tier ≤ 10 min; each is printed and a budget blown is a scaffold bug |

## 6. What stays out, for a year

No macro system (synthesized items come from roles), no parallel queries inside
one database (the Db stays `Sync`-safe for later), no second user-facing
backend, no package manager beyond pinned paths and git revisions in `cp.toml`,
no salsa, no persisted std cache until cold start is measured too slow.
