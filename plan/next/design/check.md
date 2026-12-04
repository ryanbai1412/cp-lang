# Design: checker (bodies, facts, input model)

Status: revision 2, proposed 2026-12-04. Owner: the lead session. Implementers build exactly this;
a change to it is an edit to this doc first, reviewed like the original. Companion: `items.md`
(signatures, scopes, impls, `lookup_member`, `solve`), `editor/resolution.md` (name facts),
`editor/recovery.md` (broken code).
Requirements owned: `lang.std-ordinary`, `diag.one-per-cause`, `diag.first-on-broken-line`,
`cost.visible`, `debug.input-model`.

## 0. Why a revision, and what changed

Rev 1 was written blind. Four research reports (`plan/next/research/check-redesign/`: state,
failure, name facts, items) measured the code at 9422d3021:

- **One cause-less failure type.** `Ty::Error` means six things: broken (with a diagnostic),
  inherited from an upstream error, unbuilt, unsolved (every variable still open at `zonk`,
  `unify.rs` ~226), a wildcard (`_` holes, impl heads not set yet), and a fallback for a missing
  shape. About 285 sites produce it; 122 of them say nothing about which. Fifteen consumers
  treat an open variable and `Error` the same. This week's four checker bugs (f0e86fb65,
  d2935c7d5, 00c667826, bc65b7cf7) are all a move between `Var` and `Error` by code that did not
  know which it held.
- **Silencing by count, not by cause.** E0806, the E9999 guard and the driver (which drops E9999
  whenever any other diagnostic exists) suppress by "some error happened since a watermark".
  An unrelated error hides a real problem; a real undiagnosed problem shows as E9999.
- **Broken code.** 36 of the 200 recovery-mutant files (about 3,240 mutants) gave 275 diagnostics
  far from the damage (E0301 62, E0302 56, E0204 28, ...), 7 panics in `imports.rs` and 5
  "token resolved twice" panics. The gate samples 4 files, so CI never saw them.
- **State.** `Infer` has 57 fields and its `Body` 67; 718 reads and writes go through
  `self.b.*`. Lifetimes are managed by hand: two whole-`Body` swaps, a 14-field save in
  `Body::open`, per-fn resets in `check_fn` that restore only some fields, 53 save/restore pairs
  and 28 set/clear flag pairs inside single fns; `probe`/`rewind` does not roll back solver
  solutions. 824 fns form one recursive cluster with no layer boundary.
- **Name facts** are recorded at about 60 sites across check, items and the driver; three node
  kinds can be recorded twice ("one fact per token" is a debug assertion); several planned
  kinds are unbuilt.
- **Incrementality.** `decls` reruns on every edit, even a comment; a signature edit reruns 46 of
  89 bodies, std's included; a comment reruns `lends` 16 times.

Rev 2 keeps rev 1's principles (local bidirectional inference, item firewall, typed body as
data, items owns member lookup and solving) and adds what the evidence demands: a failure model
that carries causes (section 4), state split by lifetime (section 5), one resolution funnel
(section 6), and an incremental migration with measured ratchets instead of a rewrite
(section 8).

## 1. Responsibilities

- Names, signatures, type terms, matching against declared types and trait solving live in
  items (`items.md`); the checker calls them and never re-implements them.
- Bodies: a type for every expression node, a resolution for every name/member/call/operator
  node, inserted coercions, diagnostics, each failure with its cause.
- Facts: per-item facts tools need (ranges, loop bounds, representation hints), a plain-data
  pass over the finished body.
- Input model: the type of each `read()` site, as data.
- Not: ownership, representation choice, any std-specific rule.

## 2. Requirements and how each is met

| Requirement | Mechanism | Proof |
|---|---|---|
| One diagnostic per cause on broken code (`diag.one-per-cause`, recovery.md R4) | every failed type is `Error(ErrId)` naming its cause; a diagnostic whose inputs hold an `ErrId` is not emitted (section 4.3) | `recover.cause-local` over the full `CPL_RECOVER_ALL=1` set, a counted ratchet from today's measured count to 0 |
| Unsolved is never broken | open variables are `Var` until the body closes; closing defaults or reports each at its origin (4.2); no code turns a `Var` into `Error` except binding it to one | unit tests per rule in 4.2; the four regression cases of section 0 |
| No internal error from broken code (recovery.md R3) | an `Error` without a registered cause cannot be built (`ErrId` comes only from `Sink::fail`); the driver's E9999 filter is deleted | `recover.no-internal`; the guard runs unfiltered on every case |
| Stable per-node facts when a parent fails | `TypedBody` is total: every expression node has a type, every name node a resolution (`Unresolved(ErrId)` allowed), keyed by syntax node | `check.total` over std, corpus, conformance and every mutant |
| One fact per token, never text search (resolution.md) | names resolved by `resolve(item)`; type-dependent resolutions through `Sink::resolve`, whose map rejects a second insert as a compiler bug in every build | `check.one-fact`; the panic class of section 0 at 0 |
| Per-keystroke latency (db.md; `front.check-latency`) | `body(item)` reads only `resolve(item)`, signatures, scopes and impls (items' per-item queries); early cutoff on `TypedBody` equality | `incr.body-edit-local`; new `incr.edit-work`: a body edit reruns 1 body, a comment 0, a signature edit only its callers |
| Item firewall | `body(i)` reads no other body (db records reads) | existing firewall test, plus `-> _` results through items' `result_type(scc)` |
| Programs mean what the spec says | migration steps preserve verdicts | status ledger per commit, no row worse; same-ir `--stage generic` (lower.md 7.1) on steps that claim no IR change |
| Std is ordinary (`lang.std-ordinary`) | no std names, roles only | G3 checks, unchanged |
| Compile speed (budgets, section 9) | solver state is flat vectors; no whole-state clones | `bench.check-cold`, `bench.corpus-front` nightly with debt rows |

## 3. Queries

`resolve(item) -> Arc<NameFacts>`, `body(item) -> Arc<TypedBody>`, `facts(item) -> Arc<ItemFacts>`,
`input_model(root) -> Arc<InputModel>`. Inputs from items: `scope(module)`, `signature(item)`,
`result_type(scc)`, `impls_of(trait)`, `lookup_member`, `solve`, `role`. A body never reads
`Decls` whole (items.md section 2 replaces it).

## 4. The failure model

### 4.1 Types

```rust
// cpl-ty
pub enum Ty { /* ...unchanged... */ Var(usize), Error(ErrId), Hole, /* ... */ }
pub struct ErrId(NonZeroU32);           // index into the body's causes
```

- `Ty::Error(ErrId)` is the only failed type. `ErrId` indexes `TypedBody::causes`:
  ```rust
  pub enum Cause {
      Said(DiagIdx),        // this body's diagnostic at this node
      Parse(Span),          // the parser's error node or missing node here
      Unbuilt(Unbuilt, Span),
      Item(ItemId),         // a signature or item error items reported (its own diagnostic)
      From(ErrId),          // poison: an input of this node failed
  }
  ```
- `Ty::Hole` is a written `_` (items' `tyconv.rs` today encodes it as `Error`). The checker turns
  it into a fresh `Var` where it is read; nothing else does.
- Wildcards and sentinels go: "impl head params not set yet" is a fresh `Var` per param
  (`oblige.rs` ~269, ~630); "any fn type of arity n" is `ProbeFn(n)` in the solver's query, not a
  type; a missing-shape fallback (`unwrap_or(Ty::Error)`, 25 sites) becomes `Sink::fail` with the
  reason, or, where the shape is guaranteed, an `expect` with the invariant named.
- After the checker, published types (generic IR, facts) carry `Error(ErrId)` unchanged; lowering
  ignores the id (it traps, contract 4); `cpl-ir`'s printer shows `<error>`.

### 4.2 Unsolved variables

A `Var` carries its origin: `Solver::fresh(origin: Origin)` with `Origin { node, kind:
Literal | Param | TypeArg(ItemId, k) | Lambda | Hole | Default }`. When the body closes,
`Solver::close` handles each still-open variable, in order of origin node:

1. a literal, an omitted default argument or an unwritten lambda parameter takes `Int`
   (R08.2.11) if nothing fixed it;
2. a variable whose origin's subtree holds an `Error(e)` becomes `Error(From(e))`;
3. otherwise one E0806 at the origin node ("nothing here says what `T` is"), and the variable
   becomes `Error(Said(that))`.

`zonk` never maps `Var` to `Error`; before `close` it leaves open variables open. Unifying
`Var ~ Error(e)` binds the variable to `Error(e)`: that is poison with its cause, not a guess.
`poison` after a failed bound binds open arguments to `Error(From(bound's diagnostic))`.

### 4.3 Who reports

- A check site reports only when every input type it read is free of `Error`. `Sink::report(node,
  msg, inputs: &[&Ty])` drops the message and returns the first input's `ErrId` when one holds
  an error; otherwise it records the diagnostic and returns `Said`. This replaces every
  count-based watermark (`erred_since`, the `errs` checkpoints, `call.rs` ~148, `decided.rs` ~91,
  `lib.rs` ~1410).
- The open/broken split for consumers: `fits`, member lookup, patterns, conditions and the final
  solve treat `Var` as *not known yet* (defer: an obligation, or a re-check at close) and
  `Error` as *known broken* (silent, result `Error(From(e))`). Each of the 15 sites listed in the
  failure report gets one of the two, never both.
- items' impl matching (`impls.rs` ~536, ~1037, ~1200, ~1221, ~1227) treats `Var` as open and
  `Error` as matching nothing silently (the caller already failed).
- The E9999 guard becomes an assertion at `body` close: no `Var` survives `close` and every
  `ErrId` resolves to a cause. The driver's filter (`cpl-driver/src/lib.rs` ~899) is deleted.

## 5. Inside `body(item)`: state by lifetime

```rust
struct Cx<'a> {            // read-only for the whole check of one item
    items: ItemsView<'a>,  // signature, scope, impls, lookup_member, solve, role (items.md)
    names: &'a NameFacts,  // resolve(item)
    item: ItemId, sig: &'a Signature, build: &'a BuildFacts,
}
struct Solver {            // per item: type and set variables, obligations, defaults, origins
    tys: Vec<Option<Ty>>, origins: Vec<Origin>, sets: SetStore,
    obligations: Vec<Obligation>, defaults: Vec<usize>,
}
struct Env {              // lexical: scopes, locals, frames of nested fns
    scopes: Vec<Scope>, locals: Vec<Local>, frames: Vec<Frame>,
}
struct Sink {             // the answer being built
    types: NodeMap<Ty>, resolved: NodeMap<Resolution>, coercions: NodeMap<Coercion>,
    diagnostics: Vec<Diagnostic>, causes: Vec<Cause>,
}
struct Check<'a> { cx: Cx<'a>, solver: Solver, env: Env, sink: Sink }
```

- Every other field of today's `Infer`/`Body` is assigned to one of these four or deleted; the
  state report's groups A–L are the map (A -> `Cx`; B, C -> `Solver`; D -> `Sink`; E -> `Env` and
  `NameFacts`; F -> `Cx`; G -> `Env::frames`; H -> `Env` locals' facts; I -> parameters of the
  functions that read them, not fields; J -> `Cx`; K -> items' queries; L -> deleted). Section 8's
  K3 commit publishes the field-by-field table in this doc before it moves code.
- **No whole-state swaps.** A lambda, a nested fn, a default argument and a constructor body are
  checked in a nested frame: `env.nested(frame, |c| ..)` pushes and pops it whole. A library
  constant is its own `body` query, not a swapped-in `Body`.
- **Probes are transactions.** `Solver::snapshot()`/`rollback(s)` cover every solver field
  (today's `probe` leaves solutions behind); `Sink::snapshot()` covers diagnostics, resolutions
  and causes. `Check::probe(|c| ..)` takes both.
- **Mode flags are arguments.** The 28 set/clear pairs (`joining`, `assigning`, `allow_region`,
  ...) become parameters of the functions that read them.
- **Layers** (module directories with arch rules forbidding upward imports):
  `solve/` (Solver, unify, close) <- `env/` <- `sink/` <- `expr/`, `stmt/`, `pattern/`,
  `call/`, `member/` (each reads the three and `Cx`) <- `body.rs` (the query) ; `facts/` and
  `input/` read only `TypedBody`.

## 6. Name facts: one funnel

- `resolve(item)` resolves every name whose meaning needs no types: locals, params, items,
  modules, library roots, labels, decorators, domains, context fields, type paths. It walks the
  item's syntax with the scopes items provides and records `NameFacts: NodeMap<Resolution>`.
  A name it cannot resolve gets `Unresolved(ErrId)` with one diagnostic and near names.
- `body(item)` reads `NameFacts` and records only type-dependent resolutions (members, methods,
  operators, record fields, overload choices, `T.m` on a type) through `Sink::resolve(node, r)`.
  The map rejects a second insert for a node as a compiler bug in every build.
- The editor index (`cpl-driver/src/index*`) reads `NameFacts` and `TypedBody::resolved` and
  never re-derives a lookup; items' and the driver's own recording sites go (resolution report
  section 5 lists them).
- `Resolution` is one enum shared by both (`resolution.md`); `DeclKey` derives from it.

## 7. Errors (kept from rev 1, sharpened)

- `diag.first-on-broken-line`: syntax before names before types before bounds, ordered by
  `CauseKey`.
- `Unbuilt` is `Cause::Unbuilt` with its own code; target count zero.
- Internal invariant failures are `CompilerBug { stage: Check, item, node }`, never a user
  diagnostic and never a panic.

## 8. Migration: an incremental replacement, each step measured

Not a rewrite: each commit is green, moves one concern, and is gated by the status ledger plus
the ratchets below (`tests/metrics.toml`, only falling). Owner: the lead designs, one checker
child implements, in order.

| # | Step | Gate beyond the ledger |
|---|---|---|
| K0 | Measure: full `CPL_RECOVER_ALL=1` in nightly (sharded); metrics `recover.far` (spurious far diagnostics), `recover.panics`, `check.error-sites` (sites building `Ty::Error`), `check.infer-fields` (57+67), `incr.edit-work` | baselines recorded |
| K1 | `Ty::Hole` for written `_`; sentinels to fresh `Var`/`ProbeFn` | `check.error-sites` falls |
| K2 | `Ty::Error(ErrId)` + `Cause` + `Sink::fail`/`report`; every site classified per the failure report's appendix; the driver's E9999 filter deleted | 0 E9999 on all cases; `recover.far` falls |
| K3 | `Origin` on variables; `Solver::close` (4.2); `zonk` stops mapping `Var` to `Error` | the four regression cases; 0 `Var` after close |
| K4 | consumers split open/broken (4.3), items' impl matching included | `recover.far` falls |
| K5 | `Solver` extracted with snapshot/rollback; probe covers solutions | `check.infer-fields` falls |
| K6 | `Env` with `nested`; whole-`Body` swaps, `Body::open` and `check_fn` resets deleted | same |
| K7 | `Sink`; one-insert `resolve`; mode flags to parameters | `check.one-fact`; panics 0 |
| K8 | `resolve(item)` query; editor index reads facts only; items/driver recording sites deleted | editor sweep floors hold; `check.total` |
| K9 | items' per-item queries replace `Decls` reads (items.md) | `incr.edit-work` at target |
| K10 | layers as module dirs with arch rules; file/fn caps | arch counts for cpl-check at 0 overrides |

K2–K4 come first because they are what the editor needs; K5–K10 are the shape.

## 9. Budgets

| What | Budget | Measured |
|---|---|---|
| `body(item)`, 50-line fn | < 2 ms | nightly counter: unifications and `solve` calls per body |
| 200-line program, std artifact loaded | < 50 ms | `bench.check-cold` (796 ms today; debt row, p1.9) |
| corpus front end | p95 < 100 ms, max < 500 ms | `bench.corpus-front` (p95 81 ms, max 866 ms) |
| a body edit | reruns 1 body | `incr.edit-work` |
| crate size | < 15,000 lines in the layer modules (26.8k today) | G4 |

## 10. Tests

- The isolated check harness of rev 1 (source in, typed body out, `// at $n:` markers) is built
  in K0 and used by every step.
- Per failure rule in section 4: a case for each class of the failure report's section 1, and
  each of the four regression mechanisms.
- Recovery: full mutant set nightly; the 4-file sample per commit; a minimal case for each
  failure class found.

## 11. Rejected alternatives

| Option | Why not |
|---|---|
| Rewrite the checker from scratch beside the old one | 26.8k lines and 5,317 passing cases of behavior; a rewrite has no ledger to stand on until it is done, and the editor needs K2–K4 now |
| Keep `Ty::Error` and add a side table of causes | a side table drifts from the type it describes; the bug class is code reading the type and guessing |
| A separate `Ty::Unknown` for unsolved | `Var` already means unsolved; the bug was turning it into `Error` early, which 4.2 forbids |
| Whole-module inference | breaks per-item recheck and error locality (decision 131) |
| Debug-only "one fact per token" | the panic class shows it fires on users' broken code in release builds as wrong facts |

## 12. Open questions for reviewers

1. Should `resolve(item)` be its own query or part of items (it needs only syntax and scopes)?
2. Is `Origin` per variable affordable in memory on the largest std bodies (measure in K3)?
3. Does any consumer need a third state besides open and broken (for example, "unbuilt, keep
   checking")?
