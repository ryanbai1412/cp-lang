# 01. Crates and dependency edges

Crate boundaries are the strongest check Rust gives us: a crate that does not
list another cannot name its types. So every architectural boundary that
matters is a crate boundary, and the allowed edges are a table that a check
compares against `cargo metadata` (08, check `arch-deps`).

Names keep the `cpl-next-` prefix until the old pipeline is deleted
(10, step 9); then one mechanical commit renames `cpl-next-X` to `cpl-X`.

## The crates

Ranks go up the pipeline. A crate may depend only on crates of a lower rank,
and only along the edges listed in the table below.

| Rank | Crate | Owns | Must not contain |
|---|---|---|---|
| 0 | `cpl-diag` (exists) | `Span`, `Diagnostic`, rendering of a diagnostic to text | anything compiler-specific |
| 0 | `cpl-persist` | `Encode`/`Decode` over explicit contexts, `persist!`, the library-artifact file (std-artifact.md §7) | workspace dependencies, hashing (callers pass `StableHasher` results) |
| 0 | `cpl-prim` (exists) | wrapping/checked integer and float primitives shared by every backend | IR types |
| 1 | `cpl-base` (new) | `FileId`, `ModulePath`, `ItemId`, `SourceId`, `LocalIx`, `StableHasher`, `Interner<K>`, `Text`, `Msg`/`Fix`/`Stage`/`Code`, `Unbuilt`, `BuildSettings`, `JudgeProfile`, `Entry` | logic beyond constructors, hashing and display |
| 2 | `cpl-syntax` | lexer, lossless green/red tree, parser with recovery, typed AST views, doc comments | names resolution, types |
| 2 | `cpl-db` | the generic query engine: `Query`, `Input`, `Db`, cycles, early cutoff, dependency recording, revision counters | any compiler type (it is generic over `Query`) |
| 3 | `cpl-ty` (new) | `Ty` (generic types), `CTy` (concrete types), interned semantic handles (`FnId`, `TypeId`, `TraitId`, `DomId`, `LambdaId`, `GlobalId`), `Intr` (the intrinsic enum) with its type signature, `CheckKind`, `Role` | syntax nodes, IR nodes |
| 4 | `cpl-items` | module loading plan, item trees, scopes, signatures, impl index and coherence, records, roles, synthesized items | bodies (it never reads one), the database |
| 5 | `cpl-check` | the typed tree, body and instance answers, inference, conversions, pattern exhaustiveness, typing diagnostics | IR, ownership decisions, instance discovery |
| 5 | `cpl-ir` | IR node kinds (`Func<T>`, `Stmt`, `Expr`, `Place`), stages, the intrinsic table (semantics + C++ text), `ops` (one meaning per operation), layouts, the IR verifier, IR printer | inference, name lookup |
| 6 | `cpl-lower` | typed answer → generic IR | diagnostics, re-resolution, re-inference |
| 7 | `cpl-link` | roots → instances, function-value set closure, global initialization order, growth detection | checker types, decls types |
| 8 | `cpl-own` | copy/move/lend/drop decisions over linked instances, ownership diagnostics | type inference |
| 9 | `cpl-opt` (new) | canonical rewrites, event instrumentation, facts and proofs (`Proved`/`Estimated`), check removal, inlining, instance sharing | backend-specific code |
| 10 | `cpl-interp` | reference interpreter over `Canonical` | anything an engine or C++ reads |
| 10 | `cpl-engine` | register-VM compiler and executor over `Optimized` | anything from interp or cpp |
| 10 | `cpl-cpp` | C++17 emitter over `Optimized` + `JudgeProfile` | anything from interp or engine |
| 11 | `cpl-dev` | the driver: queries over the `Db`, implementations of every `*Inputs` trait, `Session`, the `api` module | semantic decisions (a `match` over IR, types or syntax kinds beyond dispatch) |
| 12 | `cpl-facade` (exists; re-pointed) | the tool API: `Session`, `Snapshot`, `Program`, `Outcome`, `Diag`, hover/complete/goto/explain queries | compiler internals; it re-exports `cpl_driver::api` types wrapped in `cpl-contract` shapes |
| 13 | tools | `cpl-cli`, `cpl-lsp`, `cpl-lint`, `cpl-fmt`, `cpl-doc`, `cpl-stress`, `cpl-contest`, `cpl-judge`, `cpl-wasm`, `cpl-conform` | any `cpl-next-*` crate other than `cpl-syntax` |

Plain-data shared crates usable by tools (rank 0, no compiler deps):
`cpl-contract`, `cpl-json`, `cpl-config`, `cpl-env`, `cpl-corpus`, `cpl-wait`, and `cpl-persist`
(the codec, so `cpl-diag` can persist `Span` and `FileId`).

## Allowed edges (the whole table)

Normal (non-dev) dependencies. Anything not listed is forbidden.

```text
cpl-persist -> (none)
cpl-base    -> cpl-diag, cpl-persist
cpl-syntax  -> cpl-base, cpl-diag
cpl-db      -> (none)
cpl-ty      -> cpl-base, cpl-prim, cpl-diag, cpl-persist
cpl-items   -> cpl-base, cpl-syntax, cpl-ty, cpl-diag
cpl-check   -> cpl-base, cpl-syntax, cpl-ty, cpl-items, cpl-diag
cpl-ir      -> cpl-base, cpl-ty, cpl-prim
cpl-lower   -> cpl-base, cpl-ty, cpl-items, cpl-check, cpl-ir
cpl-link    -> cpl-base, cpl-ty, cpl-ir
cpl-own     -> cpl-base, cpl-ty, cpl-ir
cpl-opt     -> cpl-base, cpl-ty, cpl-ir, cpl-prim
cpl-interp  -> cpl-base, cpl-ty, cpl-ir, cpl-prim
cpl-engine  -> cpl-base, cpl-ty, cpl-ir, cpl-prim
cpl-cpp     -> cpl-base, cpl-ty, cpl-ir
cpl-driver         -> every cpl-next-* crate, cpl-db, cpl-config, cpl-contract, cpl-diag
cpl-facade       -> cpl-driver, cpl-contract, cpl-diag, cpl-json
tools            -> cpl-facade, cpl-syntax, plain-data shared crates, other tools
                    (cpl-wasm -> cpl-cli is removed: shared CLI logic moves into a lib both use)
```

Dev-dependencies: a layer crate may dev-depend on any crate of lower rank
and on `cpl-testkit` (new, rank 11): fixtures that build a `Db` from
source text so a layer's unit test can get its real inputs. No layer crate
dev-depends on `cpl-dev` or anything above it.

Notable consequences, each deliberate:

- **The front end has no IR.** `decls` and `check` cannot name an IR
  node. They cannot lower, decide ownership, or emit code. Constant
  evaluation is a query in the driver that runs the ordinary pipeline
  (05, constants).
- **No layer sees the database.** Only `cpl-dev` depends on
  `cpl-db`. A layer cannot read a query it did not declare in its
  `*Inputs` trait; adding a dependency means changing a reviewed trait.
- **Link, own, opt and the backends cannot see declarations.** What they
  need from declarations (impl choice for a concrete type, a fn's lend
  summary) is a method on their `*Inputs` trait, answered by the driver.
  This is what makes S4 ("link reads facts only through IR") true by
  construction.
- **Lower does not read syntax.** Everything it needs is in the typed
  tree, including `SourceId`s. If lowering wants a syntax fact, the checker
  is missing an answer.
- **Backends are siblings.** No backend can call another; their agreement
  is a test, not shared code. Shared operation meaning lives in
  `cpl-ir::ops` and the intrinsic table.

## Purity of layer crates (rule P1)

Every crate of rank 1–10 is a pure library:

- No `std::fs`, `std::env`, `std::process`, `std::net`, `std::thread`,
  `std::time::{Instant, SystemTime}`, no `rand`, no `println!`/`eprintln!`/
  `dbg!`, no `static mut`, `thread_local!`, `OnceLock`/`LazyLock` holding
  mutable state, no `Mutex` outside `cpl-db`.
- No `std::collections::HashMap`/`HashSet` in types that are part of an
  answer or whose iteration order reaches an answer: answers use `Vec`
  sorted by a stable key, `BTreeMap`, or `IndexMap` with insertion in a
  deterministic order. `HashMap` is allowed for private lookups whose
  iteration never leaks; the check permits it only behind
  `#[allow(clippy::disallowed_types)]` with a reason.
- Interned handles (`FnId`, `TypeId`, …) implement `Eq + Hash` and do
  **not** implement `Ord`. Code that needs an order sorts by the item's
  path (`ItemId: Ord`). This makes "order depends on interning order" a
  compile error.

This is what lets the same crates run in the browser (J1), in the LSP, and
in parallel test harnesses with identical results.

## Visibility inside a crate

- Each layer crate's `lib.rs` declares its public surface explicitly:
  the answer types, the `*Inputs` trait and the entry fns. Everything
  else is `pub(crate)`.
- `cpl-dev`'s `lib.rs` contains exactly `pub mod api;` plus private
  modules. Tests that need internals live in `cpl-driver/src/**/tests.rs`
  (unit tests) or use `api`.
- `cpl-facade` is the only crate that names `cpl_driver::api`.

## Size limits

A `.rs` file in a `cpl-next-*` crate is at most 1,200 lines; a fn at most
150 lines (clippy `too_many_lines` with that threshold). Files over the
limit today are listed in the allowlist and may only shrink (08).
