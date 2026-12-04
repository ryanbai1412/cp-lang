# 11. Amendments after review (2026-11-30)

Two independent reviews of v2 were checked against the code. This page lists the
outcome for every point. **Where this page and an earlier page disagree, this page
wins** until the earlier page is edited to match; the pages marked *edited* below
already match. Each amendment is numbered `V2-A<n>` so code and commits can cite it.

## Contracts

| # | Amendment | Replaces |
|---|---|---|
| V2-A1 | **Semantic ids are by value.** `FnId`, `TypeId`, `TraitId`, … are `struct X(ItemNo)`, `ItemNo` the stable hash of the item's `ItemKey`, and they derive `Ord`. An interner may exist only as a private cache inside one crate and never appears in an answer. `CTy`, `InstKey` and `Targs` derive `Ord` structurally from that. *Edited:* 02, 08. | "interned handles, no `Ord`" (01, 02, 08, 10 step 2.2) |
| V2-A2 | **Written vs inferred facts.** `FnSig` holds only what the user wrote: `lends T`, effects from roles. Inferred facts are per-answer queries over `lowered`: `lend_sig(AnswerKey)` (owned by `cpl-own`, fixpoint bottom = lends nothing, for recursion) and `per_instance(ItemId)` (owned by `cpl-check`). Link reads `lend_sig` through `LinkInputs` and keys lend-specialised instances on it, as `Ty::Lent` does today. "Own runs once" means *ownership decisions* (moves, copies, drops) are made once, after link; the pre-link `lend_sig` pass only summarises. *Edited:* 03. | `FnSig::lends`, `FnSig::per_instance` |
| V2-A3 | **Top-level values.** `BodyInputs::global(GlobalKey) -> Ty` reads a top-level `var`'s type. Cycle rule (today's `tops` dimension): a fn called from `top` is checked without top-level types, keyed `AnswerKey::Body(item, tops: false)`; reading a global there is the user diagnostic "top-level value read before it is defined". | silent cycle → `CompilerBug` |
| V2-A4 | **Constants inside a unit.** `const_value(ConstKey { item, within: Within })` where `Within` is the running set and batch of the unit being checked (today's `consts.rs` design); a const not yet computable returns `ConstError::Pending` and the caller retries after the batch. Definition cycles are detected from syntax first and reported as user diagnostics. `DeclInputs` gets `const_value` too, for `Mod<P>` and array sizes. Const builds use the program's `BuildSettings` with `Entry::Const` and the compile-time limits of V2-A9. | 05.5's single const build |
| V2-A5 | **Build settings in keys.** Every query that reads settings is keyed by an interned `BuildSettings` value (or the slice it reads), never by a hash: `BuildKey { root, entry, settings: Settings }`. Same for contexts: `FuncKey::Ctx(ItemId, CtxKey)`, `CtxKey` a value. | `settings_hash: u64`, `CtxHash` |
| V2-A6 | **User cycles are diagnostics.** Alias cycles, by-value recursive structs, const↔signature cycles each get a named diagnostic where they are detected (`cycles.rs`). `DbError::Cycle → CompilerBug` applies only to what remains. | 02 cycle rule |
| V2-A7 | **Intrinsic table split by consumer.** Front fields (name, signature, effects, cost class, role) live in `cpl-ty::intr`. Back fields (model, facts, C++ snippet, engine op) live in `ir`/opt/backends as functions that `match` `Intr` exhaustively with no `_` arm, so a new intrinsic fails to compile until every consumer handles it. Rule `intr-exhaustive`. *Edited:* 04. | one `IntrinsicRow` in `ir` |
| V2-A8 | **Methods by slot after check.** The checker resolves a method call to a trait item id; link maps `(ImplRef, TraitItemId) -> ItemId`. No `Sym` in `LinkInputs`. | `method_item(&ImplRef, Sym)` |
| V2-A9 | **Budgets.** Link keeps growth-chain detection for the message and adds a deterministic budget (instances and IR nodes per build, in `BuildSettings`) whose diagnostic names the chain. "Strictly larger" = larger type size (node count). Compile-time const runs use `BuildSettings::const_limits` (steps, memory) with a diagnostic when hit. | no budget |
| V2-A10 | **Bisectable agreement.** The reference interpreter runs on both `Canonical` and `Optimized`: interp-vs-interp blames opt, interp-vs-engine on the same stage blames the engine. | interp on `Canonical` only |
| V2-A11 | **One key space for text.** Std files are ordinary `FileId`s whose `Source` input is durable; `StdText(ModulePath)` goes. | two key spaces |
| V2-A12 | **`ItemId` stability.** `Disamb::ImplOf` uses the normalised resolved self type and trait (from tokens, not source text). `Nth` stays; inserting a same-name sibling above invalidates the later siblings, and that is accepted (CP files are small). `top(ModuleId)` is one unit; any top-level edit rechecks all top-level statements, accepted for CP sizes. | — |
| V2-A13 | **Per-instance caches after link.** `owned`, `canonical`, `optimized`, engine code and C++ text are cached per `InstKey` (as `next/incremental.md`), with the whole-program step only assembling. Stages nest by `Arc` so early-cutoff compares pointers first. Scheduled after step 6. | whole-program `BuildKey` answers |
| V2-A14 | **Superseded 2026-12-04 by `plan/next/design/std-artifact.md`:** cold `print(1)` measured 0.77 s native and 1.5-2.7 s wasm against 150 / 600 ms. Original: **No persisted std yet.** Warm std in process (`Db::fork`, landed) covers tests, LSP and conformance. Persisting answers (and `serde`/`postcard`) waits until `cpl run` cold start is measured too slow. | 02 db item 2 |
| V2-A15 | **One API type set, opaque program.** Tools name `cpl_driver::api` types; `cpl-facade` becomes `pub use cpl_driver::api::*` plus JSON serialisation, then is deleted when no tool needs JSON from it. `Program` has private fields; tools get plain data (`FactView`, `EntryInfo`, `Outcome`). One diagnostic type: `cpl_diag::Diagnostic` with its renderer; codes come from `spec/diagnostics.md`, read by `cpl-diag`'s build. | facade wrapping api in contract shapes; `Program(Arc<Optimized>, ..)`; a second `Diag` |
| V2-A16 | **Formatting.** User-visible values are formatted only by std's `Show` role impls (run by interp/engine/C++); `ir::show` is debug output for compiler developers and may not reach a user. | "no other value formatter" |
| V2-A17 | **Testkit.** `cpl-testkit` is a dev-dependency of `cpl-dev` and tools only. Layer crates test through hand-written `*Inputs`. | testkit dev-dep for layers (A8 cycle) |

## Enforcement

| # | Amendment |
|---|---|
| V2-E1 | `ids-by-value` replaces `no-ord-handles`: handles are `struct X(ItemNo)`; interner types are `pub(crate)`. |
| V2-E2 | `inputs-shape`: every method of a `*Inputs` trait takes one id-like key; a method returning a collection of ids or answers needs an `arch-allow.toml [inputs]` row. |
| V2-E3 | `no-name-text`: rank 4–10 crates may not call `Sym::as_str`/`text()` except in files listed in `arch.toml [names]`. Replaces the literal scan once it lands. |
| V2-E4 | `one-owner` by visibility: a decided fact's type (`ImplRef`, closed `FnSet`, decided `Mode`) has `pub(crate)` constructors in its owner. Regex rows only where visibility can't say it. |
| V2-E5 | `hash-order`: answer types (any `Query::Value`) may not contain `HashMap`/`HashSet`; xtask scans answer-defining modules; the determinism suite adds a third run answering bodies in fresh forks in seeded random order, and runs on the conformance smoke set in `xtask check`. |
| V2-E6 | `xtask arch` prints the total allowlisted count; each plan step's exit names the sections it empties. |
| V2-E7 | `wasm-size`: `full.yml` builds `cpl-wasm`, compares gzipped bytes to `arch.toml [budgets]`. |
| V2-E8 | `xtask check` prints each step's wall time; CI `static` fails if `xtask arch` takes > 2 s. |
| V2-E9 | **The debt ratchet stays in CI** until xtask covers its data-flow and soundness counters (whole-program inputs, relay sites, lent/ownership outside own, link reads check, wrong outputs/accepts). It is CI-only; it is not in the local loop. |

## CI and conformance

| # | Amendment |
|---|---|
| V2-C1 | `status.tsv` status is relative to the case's expectation: `ok | refused | mismatch | crash | timeout` (`mismatch` = wrong output, wrong diagnostics, or accepting what should be rejected). Order for "worse": ok < refused < timeout < crash < mismatch. |
| V2-C2 | "No new `mismatch` on an accepted program" is blocking in `ci.yml` from the day the ratchet goes. `--bless` is checked in CI against the base commit's `status.tsv`: a bless that worsens a case fails. |
| V2-C3 | Workflow moves: editors, acceptance → `full.yml`; culprit, unstick, watchdog, commit-status → deleted; `ci.yml` = static, tests (sharded), conform (sharded). |
| V2-C4 | `frozen` old pipeline: a user-facing bug fix with its test is allowed until step 7; anything else is deletion only. |
| V2-C5 | Conformance on cpl-driver after the switch: `cpl-conform` drives `cpl_driver::api`; `status.tsv` replaces `passing.txt`, `masked.txt`, `refused-unbuilt.tsv`, `std-unchecked.tsv` in the step that ports `cpl-conform`. |

## Plan

| # | Amendment |
|---|---|
| V2-P1 | **Traits before moves.** Remaining steps define each layer's `*Inputs` first (decls → check → lower → link → own), then move types where the traits show they belong. (`base`, `ty`, `opt` landed already; decls is pure since `front` moved into the driver.) |
| V2-P2 | **Tool switch is its own step** with per-tool ports in risk order: fmt, doc (syntax only) → lint (syntax rules onto `cpl-syntax`; semantic facts become named `api` queries) → lsp → cli → stress → contest → wasm. Each port has a parity suite (old vs new on the corpus) that passes before that tool's old-pipeline edge is removed. |
| V2-P3 | **Step 4 exits** add conformance (`status.tsv` no worse) and perf/size (engine ≤ 5× `-O2`, C++ ≤ 32 KB on the bench set) besides `independence`. |
| V2-P4 | **Step 5 exit:** `crates/cpl-driver/src/consts.rs` is gone (`test ! -e`); consts build through the one back half. |
| V2-P5 | **Targets need numbers.** End-state rows without a command and today's value are marked *aspiration* until one exists (reference interpreter lines, engine ratio, LSP p95). |
| V2-P6 | **Phase 1 stock-take** (below) so no step redoes or undoes landed work. |
| V2-P7 | **Decision recorded:** queries live in the driver, layers are pure over `*Inputs`. This deliberately reverses the move of the declaration queries into `cpl-next-decls` and `architecture.md`'s "db below the layers, each layer defines its queries", for purity, wasm and unit tests without a database. Do not reverse it without amending this page. |

### Phase 1 stock-take

| Goal | True today? | Evidence | Remaining |
|---|---|---|---|
| Bodies answered alone equal their whole-program answer | yes | `tests::independence`-style test in `cpl-dev`; by-value ids | keep |
| Keyed answers for bodies, instances, ctx copies, top, consts | mostly | `linked.rs` keys; `consts.rs` `Within` | consts via one back half (V2-P4) |
| Evaluator deleted, one back half for programs and consts | partly | one `back()`; `consts.rs` still drives | V2-P4 |
| Instance discovery in link | no | checker still discovers (`next_per_instance_checks`, `next_check_set_facts`) | step 4 |
| Ownership after link only | partly | `next_lent_outside_own` = 0; `next_own_before_sites` = 4 | V2-A2 |
| Decls pure over inputs | yes | `cpl-items` has no `cpl-db` code path for std (`StdInputs`); queries in `cpl_driver::front` | program side of `DeclInputs` |
| `cpl-db` generic | yes | depends on `cpl-base` only | — |

## Not adopted

- Content-hash `ItemId`s for repeated names (review 1, C): more machinery than the rare
  edit it helps; V2-A12 documents the invalidation instead.
- Persisting std answers now (review 1, B2): see V2-A14.
