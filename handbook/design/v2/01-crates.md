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
| 0 | `cpl-prim` (exists) | wrapping/checked integer and float primitives shared by every backend | IR types |
| 1 | `cpl-next-base` (new) | `FileId`, `ModulePath`, `ItemId`, `SourceId`, `LocalIx`, `StableHasher`, `Interner<K>`, `Text`, `Msg`/`Fix`/`Stage`/`Code`, `Unbuilt`, `BuildSettings`, `JudgeProfile`, `Entry` | logic beyond constructors, hashing and display |
| 2 | `cpl-next-syntax` | lexer, lossless green/red tree, parser with recovery, typed AST views, doc comments | names resolution, types |
| 2 | `cpl-next-db` | the generic query engine: `Query`, `Input`, `Db`, cycles, early cutoff, dependency recording, revision counters | any compiler type (it is generic over `Query`) |
| 3 | `cpl-next-ty` (new) | `Ty` (generic types), `CTy` (concrete types), semantic handles (`FnId`, `TypeId`, `TraitId`, `DomId`, `LambdaId`, `GlobalId`) by value (each wraps the `ItemNo` hash of its item's key; `Ord` included), `Intr` (the intrinsic enum) and its one table row (signature, effect, cost class, role), `CheckKind`, `Role` | syntax nodes, IR nodes |
| 4 | `cpl-next-decls` | module loading plan, item trees, scopes, signatures, impl index and coherence, records, roles, synthesized items | bodies (it never reads one), the database |
| 5 | `cpl-next-check` | the typed tree, body and instance answers, inference, conversions, pattern exhaustiveness, typing diagnostics | IR, ownership decisions, instance discovery |
| 5 | `cpl-next-ir` | IR node kinds (`Func<T>`, `Stmt`, `Expr`, `Place`), stages, the intrinsic table (semantics + C++ text), `ops` (one meaning per operation), layouts, the IR verifier, IR printer | inference, name lookup |
| 6 | `cpl-next-lower` | typed answer → generic IR | diagnostics, re-resolution, re-inference |
| 7 | `cpl-next-link` | roots → instances, function-value set closure, global initialization order, growth detection | checker types, decls types |
| 8 | `cpl-next-own` | copy/move/lend/drop decisions over linked instances, ownership diagnostics | type inference |
| 9 | `cpl-next-opt` (new) | canonical rewrites, event instrumentation, facts and proofs (`Proved`/`Estimated`), check removal, inlining, instance sharing | backend-specific code |
| 10 | `cpl-next-interp` | reference interpreter over `Canonical` | anything an engine or C++ reads |
| 10 | `cpl-next-engine` | register-VM compiler and executor over `Optimized` | anything from interp or cpp |
| 10 | `cpl-next-cpp` | C++17 emitter over `Optimized` + `JudgeProfile` | anything from interp or engine |
| 11 | `cpl-next` | the driver: queries over the `Db`, implementations of every `*Inputs` trait, `Session`, the `api` module | semantic decisions (a `match` over IR, types or syntax kinds beyond dispatch) |
| 12 | `cpl-facade` (exists; re-pointed) | the tool API: `pub use cpl_next::api::*` plus JSON/contract serialization for tools; no logic and no second set of types | compiler internals, a wrapper type per api type, any `match` over compiler data |
| 13 | tools | `cpl-cli`, `cpl-lsp`, `cpl-lint`, `cpl-fmt`, `cpl-doc`, `cpl-stress`, `cpl-contest`, `cpl-judge`, `cpl-wasm`, `cpl-conform` | any `cpl-next-*` crate other than `cpl-next-syntax` |

Plain-data shared crates usable by tools (rank 0, no compiler deps):
`cpl-contract`, `cpl-json`, `cpl-config`, `cpl-env`, `cpl-corpus`, `cpl-wait`.

## Allowed edges (the whole table)

Normal (non-dev) dependencies. Anything not listed is forbidden.

```text
cpl-next-base    -> cpl-diag
cpl-next-syntax  -> cpl-next-base, cpl-diag
cpl-next-db      -> (none)
cpl-next-ty      -> cpl-next-base, cpl-prim
cpl-next-decls   -> cpl-next-base, cpl-next-syntax, cpl-next-ty, cpl-diag
cpl-next-check   -> cpl-next-base, cpl-next-syntax, cpl-next-ty, cpl-next-decls, cpl-diag
cpl-next-ir      -> cpl-next-base, cpl-next-ty, cpl-prim
cpl-next-lower   -> cpl-next-base, cpl-next-ty, cpl-next-decls, cpl-next-check, cpl-next-ir
cpl-next-link    -> cpl-next-base, cpl-next-ty, cpl-next-ir
cpl-next-own     -> cpl-next-base, cpl-next-ty, cpl-next-ir
cpl-next-opt     -> cpl-next-base, cpl-next-ty, cpl-next-ir, cpl-prim
cpl-next-interp  -> cpl-next-base, cpl-next-ty, cpl-next-ir, cpl-prim
cpl-next-engine  -> cpl-next-base, cpl-next-ty, cpl-next-ir, cpl-prim
cpl-next-cpp     -> cpl-next-base, cpl-next-ty, cpl-next-ir
cpl-next         -> every cpl-next-* crate, cpl-next-db, cpl-config, cpl-contract, cpl-diag
cpl-facade       -> cpl-next, cpl-contract, cpl-diag, cpl-json
tools            -> cpl-facade, cpl-next-syntax, plain-data shared crates, other tools
                    (cpl-wasm -> cpl-cli is removed: shared CLI logic moves into a lib both use)
```

Dev-dependencies: a layer crate may dev-depend on any crate of lower rank
and on `cpl-next-testkit` (new, rank 11): fixtures that build a `Db` from
source text so a layer's unit test can get its real inputs. No layer crate
dev-depends on `cpl-next` or anything above it.

Notable consequences, each deliberate:

- **The front end has no IR.** `decls` and `check` cannot name an IR
  node. They cannot lower, decide ownership, or emit code. Constant
  evaluation is a query in the driver that runs the ordinary pipeline
  (05, constants).
- **No layer sees the database.** Only `cpl-next` depends on
  `cpl-next-db`. A layer cannot read a query it did not declare in its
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
  `cpl-next-ir::ops` and the intrinsic table.

## Purity of layer crates (rule P1)

Every crate of rank 1–10 is a pure library:

- No `std::fs`, `std::env`, `std::process`, `std::net`, `std::thread`,
  `std::time::{Instant, SystemTime}`, no `rand`, no `println!`/`eprintln!`/
  `dbg!`, no `static mut`, `thread_local!`, `OnceLock`/`LazyLock` holding
  mutable state, no `Mutex` outside `cpl-next-db`.
- No `std::collections::HashMap`/`HashSet` in types that are part of an
  answer or whose iteration order reaches an answer: answers use `Vec`
  sorted by a stable key, `BTreeMap`, or `IndexMap` with insertion in a
  deterministic order. `HashMap` is allowed for private lookups whose
  iteration never leaks; the check permits it only behind
  `#[allow(clippy::disallowed_types)]` with a reason.
- Semantic handles (`FnId`, `TypeId`, …) are values, not interner
  indices: each wraps the `ItemNo` hash of its item's stable key, so the
  same item has the same handle in every database, whatever was asked
  first (this was the Phase-1 W12 fix; keep it). They may implement `Ord`.
  Interning is allowed only as a private cache inside a crate; an interned
  index never appears in an answer (check `ids-by-value`).
- std enters only as `Snapshot` input files. No layer crate embeds std
  (`include_str!`, `build.rs` lists); the driver or a data crate supplies
  the texts.

This is what lets the same crates run in the browser (J1), in the LSP, and
in parallel test harnesses with identical results.

## Visibility inside a crate

- Each layer crate's `lib.rs` declares its public surface explicitly:
  the answer types, the `*Inputs` trait and the entry fns. Everything
  else is `pub(crate)`.
- `cpl-next`'s `lib.rs` contains exactly `pub mod api;` plus private
  modules. Tests that need internals live in `cpl-next/src/**/tests.rs`
  (unit tests) or use `api`.
- `cpl-facade` is the only crate that names `cpl_next::api`; it re-exports
  it. During the transition the driver's older public modules (`facade`,
  `interact`, `linked`, `trace`, the `pub struct`s in `lib.rs`) move into
  `api` or become private; there is one API, not three.
- The intrinsic table has one row per `Intr` in `cpl-next-ty`. Every
  consumer (`ir::ops`, interp, engine, cpp) matches on `Intr` with no `_`
  arm, so adding an intrinsic fails to compile until every backend has it
  (check `intr-exhaustive`).

## Size limits

A `.rs` file in a `cpl-next-*` crate is at most 1,200 lines; a fn at most
150 lines (clippy `too_many_lines` with that threshold). Files over the
limit today are listed in the allowlist and may only shrink (08).
