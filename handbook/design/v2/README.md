# cpl-next architecture, version 2

**Status:** draft 2026-11-30 (Devin, for Ryan). Supersedes
`handbook/design/next/*` and the cpl-next parts of
`handbook/design/architecture.md` once landed; until the migration plan's
step 0 lands, where they disagree this directory wins.

**Revision 2026-11-30 (after a critical review).** Decided: handles stay
by-value hashes of stable keys (the W12 fix), not interner indices; there
is one API (`cpl_next::api`, re-exported by `cpl-facade`), not three; the
tools are ported one by one with parity suites, not re-pointed; std is
warm in process (no serialized answers yet); the intrinsic table has one
row per `Intr` and every backend matches it exhaustively; name gates and
one-owner are checked structurally (visibility, no `Sym::as_str` in
layers) rather than by regex; conformance status is relative to each
case's expectation and soundness regressions block CI. The plan (10)
starts with a stock-take of what Phase 1 already did and orders work
loop → traits → crate moves → semantics → tool ports.

This is the architecture the compiler and its tools are built to for the
next year. It is written so that two agents given these files build the same
thing: every crate, every dependency edge, every cross-layer type, every
query and every check that keeps it that way is named here. Where a choice
was open it is made, with the reason, so nobody re-decides it.

## Read in order

| File | Says |
|---|---|
| [00-goals.md](00-goals.md) | What the product needs from the architecture, journey by journey, and the non-goals |
| [01-crates.md](01-crates.md) | The crate graph, what each crate owns, the allowed dependency edges |
| [02-identity-and-queries.md](02-identity-and-queries.md) | Snapshot, ids, the query database, every query, incrementality, determinism |
| [03-front-end.md](03-front-end.md) | Syntax, declarations, the checker: their inputs, outputs and invariants |
| [04-ir.md](04-ir.md) | The one IR, its stages, the intrinsic table, operation semantics |
| [05-middle-end.md](05-middle-end.md) | Lower, link, own, canonical and optimized programs |
| [06-backends-and-events.md](06-backends-and-events.md) | Reference interpreter, engine, C++ emitter, the event stream, value display |
| [07-api-and-tools.md](07-api-and-tools.md) | The one API tools use, diagnostics, the CLI/LSP/stress/trace/explain over it |
| [08-enforcement.md](08-enforcement.md) | The mechanical checks that make each rule in this directory impossible to break quietly |
| [09-ci-and-dev-loop.md](09-ci-and-dev-loop.md) | Hooks, test tiers, CI jobs, time budgets, what gets deleted |
| [10-plan.md](10-plan.md) | The migration from today to this, step by step, and the end state with exit numbers |

## The design in one page

```text
 Snapshot (files, std, cp.toml, build settings)          immutable, cheap to clone
   │  inputs of
   ▼
 Db (cpl-next-db) ── memoized pure queries, early cutoff, the only state in the compiler
   │
   │  FRONT END: per file / per item, everything an editor needs
   ├─ parse(FileId)            -> Parse            cpl-next-syntax   lossless tree + errors
   ├─ item_tree(ModuleId)      -> ItemTree         cpl-next-decls    names, kinds, ItemIds
   ├─ scope(ModuleId)          -> Scope            cpl-next-decls    what each name means
   ├─ signature(ItemId)        -> Signature        cpl-next-decls    never reads a body
   ├─ impls(TraitId)           -> ImplIndex        cpl-next-decls    coherence per trait
   ├─ body(ItemId)             -> BodyAnswer       cpl-next-check    typed tree + diags
   ├─ instance(ItemId, Targs)  -> BodyAnswer       cpl-next-check    only per-instance fns
   │
   │  MIDDLE END: per answer, then per build
   ├─ lowered(AnswerKey)       -> Lowered          cpl-next-lower    generic IR, pure translation
   ├─ program(BuildKey)        -> Linked           cpl-next-link     instances, fn-value sets, globals
   ├─ owned(BuildKey)          -> Owned            cpl-next-own      every copy/move/lend/drop
   ├─ canonical(BuildKey)      -> Canonical        cpl-next-opt      required rewrites, events
   ├─ optimized(BuildKey)      -> Optimized        cpl-next-opt      proofs, check removal, inlining
   │
   │  BACK END: siblings, each reads one stage, none reads another
   ├─ interp::run(&Canonical, RunInput, &mut dyn Sink) -> Outcome    reference model
   ├─ engine::compile(&Optimized) -> Code; Code::run(...)  -> Outcome    the fast local VM
   └─ cpp::emit(&Optimized, &JudgeProfile) -> CppFile                    the submission
   │
   ▼
 cpl-next (driver): implements every layer's `*Inputs` trait over the Db, exposes `api` only
   ▼
 cpl-facade: Session/Snapshot API every tool uses (CLI, LSP, lint, fmt, doc, stress, trace, wasm)
```

Seven rules carry the design; every other page elaborates them.

1. **One owner per fact.** Each question (what a name means, a type, an
   instance set, an ownership decision, an operation's meaning, a value's
   display) is answered in exactly one crate. Everyone else reads it.
2. **Layers are pure functions over input traits.** A layer crate exports
   `fn answer(inputs: &dyn XInputs, key) -> Answer`. It never sees the
   database, the file system, the clock or the environment. Only the
   driver implements the traits, over the database.
3. **Keys are stable paths, answers are values.** Every query is keyed by
   an id that does not change when unrelated text changes, and every answer
   is `Eq`, owns its data and has deterministic content.
4. **Std is an ordinary library.** No crate after the parser branches on
   a module, type, fn or decorator name. Behaviour std needs comes from
   declared roles and the intrinsic table, which any library may use.
5. **One IR, three stages, many readers.** Lowering produces generic IR;
   link, own and opt produce instance IR stages with identical node kinds;
   all backends read them and decide nothing semantic.
6. **Tools see one API.** Tool crates depend on `cpl-facade` and on
   shared plain-data crates, never on a compiler layer.
7. **Every rule has a check.** The rule's check is named in
   [08-enforcement.md](08-enforcement.md); a rule without a check is a
   wish and is not in this directory.
