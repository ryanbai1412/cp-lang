# Design: checker (bodies, facts, input model)

Status: revision 3.1, proposed 2026-12-04. Owner: the lead session. Implementers build exactly this;
a change to it is an edit to this doc first, reviewed like the original. Companion: `items.md`
(signatures, scopes, impls, `lookup_member`, `solve`, its own step list I0–I7),
`editor/resolution.md` (name facts), `editor/recovery.md` (broken code), `db.md`.
Requirements owned: `lang.std-ordinary`, `diag.one-per-cause`, `diag.first-on-broken-line`,
`cost.visible`, `debug.input-model`.

## 0. Why, and what changed

### 0.1 Evidence (research in `plan/next/research/check-redesign/`, measured at 9422d3021)

- **One cause-less failure type.** `Ty::Error` means six things: broken (with a diagnostic),
  inherited from an upstream error, unbuilt, unsolved (every variable still open at `zonk`,
  `unify.rs` ~226), a wildcard (`_` result holes, impl parameters a head does not fix), and a
  fallback for a missing shape. About 285 sites produce it, 122 of them ambiguous. The failure
  report's section 2a lists 14 consumers (about 20 sites) that treat an open variable and `Error`
  the same. This week's four checker bugs (f0e86fb65, d2935c7d5, 00c667826, bc65b7cf7) are each a
  move between `Var` and `Error` by code that did not know which it held.
- **Silencing by count.** E0806, the E9999 guard and the driver (which drops E9999 whenever any
  other diagnostic exists) suppress by "an error happened since a watermark".
- **Broken code.** A partial mutant run (36 of 200 files) found 275 diagnostics far from the damage,
  7 panics in `imports.rs` and 5 "token resolved twice" panics; the per-commit gate samples 4
  files. Some far diagnostics also appear on the intact file, so K0 re-measures the baseline
  against the intact file. A design reviewer measured 21 typing scenarios on `cpl check` and
  `cpl lsp` (section 0.3).
- **State.** `Infer` has 57 fields and its `Body` 67; 718 accesses go through `self.b.*`; two
  whole-`Body` swaps, a 14-field save in `Body::open`, partial per-fn resets in `check_fn`, 53
  save/restore and 28 set/clear pairs; `probe`'s `Mark` covers no solver solutions. 824 fns form
  one recursive cluster. `RefCell`/`Cell` fields remain (`zonking`, `cyclic`, `early`, `as_body`,
  `foreign_reads`, `index_reads`; `Handed = Rc<RefCell<..>>`).
- **Name facts** are recorded at about 60 sites in check, items and the driver; three node kinds
  can be recorded twice ("one fact per token" is a debug assertion).
- **Incrementality.** Every edit recomputes `decls`; a signature edit reran 46 of 89 bodies, std's
  included (1 since I3a's `decl_read`, items.md 7a); a comment reruns `lends` 16 times (items.md section 0).

### 0.2 Changes from revision 2 (990146dd6), after four reviews

- `Error` carries a **self-describing `Cause`** (item + diagnostic, or parse damage), meaningful in
  every crate; no body-local id table, no remap. `Eq`/`Hash` on `Ty` ignore it (4.1).
- `Var ~ Error` **binds nothing**: the variable remembers the error and stays open, so facts do not
  depend on statement order (4.2). A node keeps every part of its type its failed input does not
  decide (4.3). Statements with parse damage publish only their annotation (4.4). A depth cap
  replaces stack overflow (5.6).
- `close` runs to a fixpoint with today's defaulting order and keeps today's silent case for an
  unobserved variable (4.2). Consumers get a per-site table (4.3).
- The `Solver` **never reports**; obligations, defaults and coercions live in the check layer;
  layers are enforced by which struct a method is on, not by imports (5.1, 5.5).
- Copies and instances of other fns are a **fresh `Check`** (their own query); per-answer sticky
  state is an `Answer`; probes are undo logs (5.2–5.4).
- `resolve(item)` is the **only reader of scopes**; `body` reads its `NameFacts` and the
  signatures of named items; `Env` has no scope stack (6).
- Steps reordered and split: `close` before causes, causes in three steps, facts-stability and
  keystroke gates on every step, and the step rows go into `migration.md` (8).

### 0.2a Revision 3.1 (final-gate review, `final-gate-review.md`)

Keys by visibility (`vis_of`) so std never depends on a program; `scc_of`/`result_type` are
check's; header and `use` tokens recorded by `resolve`; punned tokens and `self` fields placed;
open receivers, parse-damaged statements and copy duplicates specified; one interleaved step with
items; K0's harness inlined; S5 and a lambda-arity case gated.

### 0.2b Revision 3.2 (code audit at 99e6f9263)

A read of cpl-check against this design found four faults no step removed: 33 count-based
watermarks where 4.3 named 5; function-set members one body writes into another fn's or a
global's set; `coerce`, one 374-line chain whose arm order is its meaning; and `shallow`, which
clones a type tree on each of its 251 calls. 3, 4.3, 4.5 and steps K3b, K4b, K5, K6c now cover them.

### 0.3 The scenarios this design is judged on

Base program: `add(a, b)`, `main` with `n`, `xs: List<Int>`, a push loop, `total`, `m = add(total, 1)`.

| # | Edit | Required outcome | Mechanism |
|---|---|---|---|
| S1 | `xs.push(i *` | one diagnostic | parser (`syntax.md`); 4.3 drop at parse damage |
| S3 | `let m = add(total,` | one diagnostic; `m: Int` | 4.3 declared result |
| S4 | rename the decl `total` -> `tota` | one diagnostic for all uses; uses highlighted as unresolved | 6.3 |
| S6 | `fn add(a: Int, b: List<` | one diagnostic; `a` and the body keep their facts | items' partial signature; 4.1 `Said` from items |
| S10 | `0..n` -> `0.n` | the diagnostic at the damage, none after | 4.4 is not needed (no parse error); 4.3 at the member |
| S15 | `xs.push(foo(` above `xs.push(3)` | one diagnostic | 4.3 drop at parse damage |
| S16/S17 | `xs.push(foo(1))` before / after `xs.push(3)` | both: `xs: List<Int>`, one diagnostic | 4.2 |
| S19 | `use std.` at end of file | one diagnostic | items (I-steps) |
| S20 | parens nested 1000 deep | one "nested too deep" diagnostic, no abort | 5.6 |
| S21 | hover on a domain `[m]` | no sentinel id printed | K1 |

## 1. Responsibilities

- Module-level names and scopes, signatures, type terms, matching against declared types and
  trait solving live in items; the checker calls them and never re-implements them.
- Bodies: a type for every expression node, a resolution for every name node, inserted
  coercions, diagnostics, each failure with its cause. Lexical names: `resolve(item)` (6).
- Facts: per-item facts tools need (ranges, loop bounds, representation hints), a plain-data
  pass over the finished body. Input model: the type of each `read()` site.
- Not: ownership, representation choice, any std-specific rule.

## 2. Requirements and how each is met

| Requirement | Mechanism | Proof |
|---|---|---|
| One diagnostic per cause (`diag.one-per-cause`, recovery R4) | `Cause` on every failed type; `report` drops at a failed input or parse damage (4.3); one diagnostic per unresolved spelling (6.3) | `recover.cause-local` (full mutant set, against the intact file) and `metric.diag-cascade`, ratchets to 0; scenarios S1–S19 as cases |
| Facts stay when a parent fails (recovery R1) | 4.2 (no binding to `Error`), 4.3 (declared parts kept), 4.4 | `recover.stable-before`, `recover.stable-cross-item`, `recover.missing-typed` through the api on the mutant set; S16/S17 order-independence case |
| Unsolved is never broken | `Var` stays open until `close`; `close` defaults, attributes or reports (4.2) | the four regression cases; `check.no-open-after-close` |
| No crash, no internal error (recovery R3, R6) | depth cap (5.6); a `Cause::Said` exists only from `Sink`; the driver filter goes | `recover.no-internal` counting E9999, CompilerBug and panics, `perf.hostile-growth` |
| One fact per token, no text search (resolution.md) | `NameFacts` and `Sink::resolve` are disjoint and each rejects a second insert in every build (6) | `check.one-fact`; resolution panics at 0 |
| Per-keystroke latency (db.md; `editor.keystroke-latency`) | `resolve` alone reads scopes; `body` reads `NameFacts`, signatures and items' memoized `members`/`impls_for` queries; item-relative node ids and `spans(item)` (3) | `incr.body-edit-local`, `incr.blank-line-local`, `bench.keystroke` on every K step |
| Item firewall; std never rechecked for a program edit | `body(i)` reads no other body; SCC inference through `scc_bodies` (3) | firewall test; std-firewall test from K1 |
| Programs mean what the spec says | each step keeps verdicts | status ledger per commit; `same-ir --stage generic` where a step claims no IR change |
| Std is ordinary | roles only | G3 checks |
| Compile speed | flat solver vectors; undo logs, not clones | `bench.check-cold`, `bench.corpus-front` (debt rows) |

## 3. Queries and incrementality

- `resolve(item) -> Arc<NameFacts>`: reads the item's syntax and `scope` of its module (and the
  scopes of what that scope imports). The only checker query that reads a scope.
- `body(item) -> Arc<TypedBody>`: reads `resolve(item)`, `signature` of each item `NameFacts`
  names, items' memoized `members(vis_of(item), head, name)`, `member_names(vis_of(item), head)`,
  `impls_for(vis_of(item), trait, head)` and `role(vis_of(item), r)` (items.md 2a). A generic
  library body sees program impls only through bounds on its parameters, so std bodies never
  depend on a program. For an item in an SCC of inferred results (`-> _`, R06.2.3), `body(i)` is
  `scc_bodies(scc)[i]`, which checks the SCC's bodies once and gives `result_type(scc)`. `scc_of(item)` and
  `result_type(scc)` are check queries (`check::Cx`): `scc_of` reads `resolve` of the `-> _`
  items and names an SCC by its smallest `ItemId`; items' `signature` leaves an omitted result as
  `Ty::Hole`, and a reader of a `-> _` callee asks `result_type(scc_of(callee))`.
- A copy or instance of another fn: `copy_body(fn, Copy { ctx, targs })` (5.3) until decision
  756's deletion of per-instance checking lands as its own step (8, K6b).
- **Function sets are answers, not writes.** Today a lambda passed to another fn's parameter or
  stored in a global adds its member to a set keyed by that parameter or global
  (`lambda.rs` ~142-151), and whichever instance closes next drains the sets
  (`instances.rs` ~217), so one body's check writes facts another body's copy reads. Instead each
  `TypedBody` lists the members it adds per key (`FnParam(item, k)` or `Global(item)`), and
  `fn_set(key)` unions them over the bodies whose `resolve` facts name the key, ordered by source
  position, never by `ItemId` or check order. `body(i)` writes nothing outside its answer, and
  editing one body reruns only the `fn_set` keys its answer changes.
- `facts(item)`, `input_model(root)` read only `TypedBody`s.
- Node keys are item-relative preorder ids over the tree without trivia. Diagnostics hold node
  ids; spans come from `spans(item)`. The item's syntax input is cut off by a hash that ignores
  trivia, so a comment or blank line inside a body reruns no `body`.

## 4. The failure model

### 4.1 Types

```rust
// cpl-ty
pub enum Ty { /* ...unchanged... */ Var(usize), Error(Cause), Hole, /* ... */ }
#[derive(Clone, Copy, Debug)]
pub enum Cause {
    Said(DiagRef),          // a diagnostic: in a body, or an item's own error (items)
    Parse(SourceId),        // the parser's error or missing node
    Unobserved(SourceId),   // a variable nothing observed and nothing fixed (4.2, silent)
}
pub struct DiagRef { pub item: ItemId, pub layer: Layer /* Items | Body */, pub k: u32 }
// Eq, Hash and Ord on Ty ignore the Cause: two errors are the same type; the cause is provenance.
```

- A `Cause` names its own diagnostic, so it means the same in every crate: a signature's broken
  part is `Said { item, layer: Items, k }`, a callee's inferred result keeps the callee's causes.
  A cause may go stale when its item is rechecked (its `k` renumbered) while a reader keeps an
  equal answer; causes are provenance for navigation and ordering, never for correctness.
- `TK::Error(Cause)` matches. The never-reached arm that today builds `TK::Error` with a real
  type (`variants.rs` ~518-531) becomes `TK::Unreachable`.
- `Ty::Hole` is a written `_` in a result (`tyconv.rs` ~494). The checker turns it into a fresh
  `Var` where it is read; elsewhere `_` stays unbuilt as today.
- Sentinels go (K1): impl parameters a head does not fix are `None` (`Impls::impl_args ->
  Vec<Option<Ty>>`, `impls.rs` ~900; `take_impl` takes `Option<Ty>`); the blanket-impl count at
  `impls.rs` ~788 uses `ProbeAny`; "any fn type of arity n" is `ProbeFn(n)` in the solver's
  query; `Subst::ty` expects every parameter; no `u32::MAX` id reaches a printed type (S21).
- The domain table's `UNDECLARED` fallback (`domains.rs` ~104) is not one of K1's sentinels: a
  body or const evaluation (through link) reaches it when a domain statement never ran, as in a
  recovery mutant. It goes once a unit naming such a domain is refused before lower and link
  (an `Unbuilt` reason, lower.md), after the lower split; until then its ends print nowhere (S21).
- Who builds `Error`: the checker through `Sink` (4.3), items with its own item diagnostics, and
  nothing else. Lower, link and ir never build it: their fallbacks become `expect`s naming the
  invariant, or `CTy::Error` (no cause; link maps at `lib.rs` ~860; `prog.rs` ~64 becomes an
  `expect`).

### 4.2 Unsolved variables

A variable carries `VarOrigin { node, kind: Param | TypeArg(ItemId, k) | Lambda | Hole | Default
| Element | Projection }` and an optional remembered failure. Variables are of three sorts: type,
set and row (decision 146's row bounds; decision 456's projections stay open as obligations,
never `Error`).

- `zonk` never maps `Var` to `Error`; before `close`, open stays open.
- Unifying `Var ~ Error(c)` succeeds and **binds nothing**: it records `c` on the variable.
  `poison` after a failed bound likewise records the bound's failure on its open arguments.
- `close`, in the check layer (5.5), runs to a fixpoint in today's order: (a) struct defaults
  (R08.2.5), then `Int` (R08.2.11) for an omitted default argument's or an unwritten lambda
  parameter's variable; (b) obligations to a fixpoint; repeat (a)–(b) while anything changes;
  (c) each still-open variable, in origin order: one with a remembered failure `c`, or whose
  origin's subtree holds `Error(c)`, becomes `Error(c)`; one reached from a local's,
  parameter's or result's type, or a result-only type argument, gets one E0806 at its origin
  and becomes `Error(Said(that))`; any other becomes `Error(Unobserved(origin))`, silent
  (`let n = len([])` checks today and still does; spec ruling pending, recorded in
  `plan/QUESTIONS.md`).

### 4.3 Who reports, and what a node keeps

- `Sink::report(node, msg, clash)` takes the failing comparison's result: `unify`/`fits` return
  `Clash::Shape` (a real mismatch) or `Clash::AtError(c)` (the comparison reached an `Error`
  leaf). It drops the message and returns `c` on `AtError`; it also drops it, returning
  `Parse`, when `node` or one of its direct children is a parser `Missing`/`Error` node.
  Otherwise it records the diagnostic and returns `Said`. Every count-based watermark goes:
  33 `errors.len()` reads at 99e6f9263 (`fields.rs` ~129-247, `missing.rs` ~399-405, `range.rs`
  ~499-656, `getter.rs` ~22, `answers.rs` ~19/40, `domain.rs` ~63, `call.rs`, `decided.rs`,
  `lib.rs`), one of which picks a message's wording by the count. A trial reads the `Clash` it
  got, or runs as a probe transaction (K5); nothing asks how many diagnostics exist.
  `check.no-error-count` counts the reads per commit and may only fall; 0 at K3b's end.
- **A node keeps what its failed input does not decide**: the callee's declared result, a written
  annotation, an operator's fixed result type. It is `Error(c)` only where its type derives from
  the failed input (S3: `add(total,` is `Int`; `let x: Int = "a"` keeps `x: Int`).
- Consumers, one behavior each:

| Site | `Var` | `Error` |
|---|---|---|
| `fits` (`unify.rs` ~633) | fits, no solving | fits; result `AtError(c)` |
| `ground` (`unify.rs` ~1512) | false | false |
| `T -> ?T` (`unify.rs` ~1098) | unify with the inner type, then wrap | no coercion |
| condition (`stmt.rs` ~480) | unify with `Bool` | silent |
| pattern (`pattern.rs` ~285) | unbuilt, as today | bind names, silent |
| member list (`members.rs` ~32/221/235), `has_impl` (`member.rs` ~171) | open / empty | empty |
| method or field on an open receiver (`var xs = []; xs.ma`) | an obligation retried when the variable is bound; still open at `close`: one E0806 at the receiver ("type not known here"), the member node `Error(Said(that))` | silent |
| static member lookup (`member.rs` ~472), `range.rs` ~561 | none, as for `Param` | none |
| `domain.rs` ~60 | rewind, unbuilt | rewind, silent |
| exhaustiveness (`variants.rs` ~441) | no count | no count |
| last solve (`oblige.rs` ~254) | stays an obligation until `close` | dropped, silent |
| items' impl matching (`impls.rs` ~536/1037/1200/1221/1227, `views.rs` ~453, `members.rs` ~31) | open | binds any head parameter and fits any head position: one candidate is taken with bounds on `Error` met silently; several give `Error(c)` silently with the candidates recorded for the editor |

- The E9999 guard becomes an assertion at `body`'s end: no variable survives `close`, every
  `Error` has a cause. The driver's filter (`cpl-driver/src/lib.rs` ~899) is deleted (K3c).

### 4.4 Statements with parse damage

A statement whose subtree holds a parser `Missing`/`Error` node publishes to later statements only
its annotation, or `Error(Parse(span))` for what it binds without one. Its inner nodes keep their
own types for hover and completion. A statement whose only damage is a `Missing` closing
delimiter publishes its inferred type (`let v = [1, 2` gives `v: List<Int>`). Ownership's
pre-link check skips a body with any `Parse` cause.

### 4.5 Coercions are a table

`coerce` (`unify.rs` ~1095-1469) tries `T -> ?T`, `@coerce` fns, `from_int`, cuts, domain
positions and views in one chain, and an arm's position decides which conversion wins. It
becomes `COERCIONS`, one row per spec rule: the rule id, the shapes it converts from and to, its
guard and the node it builds. The table's order is the spec's precedence, written once in the
spec beside the rules, and two rows that both apply to one pair of shapes is a test failure,
not a silent first match. Each row has a conformance case. The checks keyed on a name's text
(`"$list"` in `list.rs` ~152 and `unify.rs` ~664, `"checks"` in `stmt.rs` ~1372, `"memo"` in
`lib.rs` ~1224, `"until_eof"` in `lib.rs` ~1912) move to roles, syntax kinds or a synthesized
local's own flag in the same step.

## 5. Inside `body(item)`: state by lifetime

### 5.1 The structs

```rust
struct Inputs<'a, C: check::Cx> {   // read-only for one Check
    db: &'a C, item: ItemId, sig: &'a Signature, names: &'a NameFacts, build: &'a BuildFacts,
}
struct Solver { /* type/set/row variables, origins, remembered failures; undo log */ }
struct Env {   // lexical: locals by binder node, frames of nested fns, the current Mode
    locals: NodeMap<LocalTy>, frames: Vec<Frame>, mode: Mode,
}
struct Sink {  // what the answer records: types, resolutions, coercions, diagnostics; undo log
    types: NodeMap<Ty>, resolved: NodeMap<Resolution>, coercions: NodeMap<Coercion>,
    diagnostics: Vec<Diagnostic>,
}
struct Answer { /* sticky per keyed answer: lambdas and their adds, domains and rows, top-level
                   globals, constants, the copy queue, id counters, `cyclic` */ }
struct Check<'a, C> { i: Inputs<'a, C>, solver: Solver, env: Env, sink: Sink, answer: &'a mut Answer }
```

- Where today's fields go (state report groups): A -> `Inputs`; B -> `Solver` (`zonking`,
  `cyclic` as plain fields under `&mut`); C -> the check layer's `close` state inside `Check`;
  D -> `Sink`; E -> `NameFacts` (names) and `Env` (locals); F -> `Inputs` or a fresh `Check`
  (`copy`, `inst`, `made` are a copy's own query, 5.3); G -> `Answer` (lambda table) and
  `Env::frames` (`selves`, `group`, `ahead`, `recur`, `moving`); H -> `Answer` (sticky) and
  `Env` (`doms`, `owned`, `let_ranges`, `block_doms`); I -> `Mode` (5.4) or, where writer and
  reader are one call apart, a parameter; J -> `Answer`; K -> deleted in favour of items'
  queries (`impl_memo`) or `Answer` (`index_reads`, keyed by a count that grows in the body);
  L -> deleted. `Handed` becomes a return value. K5 publishes the field-by-field table here
  before it moves code; a field that fits no row stops the step.

### 5.1a The field table (K5, published at 7c373027c6)

Every field of `Infer` (56) and `Body` (62) by where it goes. A field moves with its row; a new
field names its row in the commit that adds it, and one that fits no row stops the step.

| Goes to | `Infer` fields | `Body` fields |
|---|---|---|
| `Inputs` (read-only, by key) | `items` `names` `item_errors` `facts` `bodies` `rows` `marks` `role_structs` `shapes` `methods` `doms` `tables` `syms` `program` `values` `keyed` `judge` `checks` `log` | `item` `module` `decl` `konst` `generics` `shown` |
| `Solver` | | `solver` (done: `n_sets` as `params`; `cyclic` said through the sink where it is written out) |
| check layer: `close` state | | done: `close` (`obligations` `default_int` `defaulted` `rejects` `list_doms` `recv_doms` `calls` `assumed`) |
| `Sink` (diagnostics, said-once sets, bug records) | `sink` (done: `walk_errs` held in it) | grouped as `once` (`unmet_said` `left_parts` `refused_names` `foreign` `decided`) |
| `NameFacts` | | `recorded` |
| `Env` (locals and blocks) | | done: `env` (`ret` `place` `held` `locals` `scopes` `syms` `self_local` `region` `frames` `top_depth` `made` `arrays` `loops` `fields_at` `loop_frames` `framed` `tries` `doms` `types` `owned` `let_ranges` `block_doms` `memo_clears` `input_parts`) |
| `Env::frames` (nested fns and lambdas) | | done: `nest` (`selves` `group` `ahead` `recur` `moving` `move_floor` `nested`) |
| `Mode` (5.4) | | `mode` (done: `allow_region`, `no_view`, `joining`, `kept`, `rhs_extent`, `indexed_again`, `assigning`); `filter_is` `is_only` are scoped stacks, so `Env` |
| a parameter (writer and reader one call apart) | done: `as_body`, set only while a finished body is zonked, so `close.as_body` | |
| `Answer` (sticky per keyed answer) | grouped as `sticky` (`lambdas` `ids` `made` `fn_at` `added` `domains` `fresh_eq` `dom_rows` `checks_kept` `param_adds` `global_adds` `ranges` `consts` `none_lets`) and `tops` (`top_ranges` `globals` `global_names` `top_slots` `top_filled` `top_keys` `early`) | done: `records` `adds` (`sticky.records`, `sticky.body_adds`); `index_reads` (`sticky.index_reads`: each checker checks one body, so its answer is the body's) |
| a fresh `Check`, its own query (5.3) | `b`; grouped as `copies` (`copy` `inst` `per_instance` `needs_array` `walks_only` `inst_done` `ctx_made` `ctx_pending`) | |
| items' queries | | `impl_memo` |
| deleted (the database's cycle diagnostic) | `const_busy` | |

`held` (`alphabet::Held`), which a local's declaration writes, moved to `Env` with the locals.

### 5.2 Nested frames

`env.nested(frame, |c| ..)` covers lexical frames only: lambdas, block fns, default arguments and
constructor bodies. A frame carries `module`, `item`, `generics`, `shown` (done for default
arguments and constructors: `in_decl`; done for lambdas: `Fence`).

### 5.3 Copies, instances and constants

A copy or instance of another fn (`nested`, `check_instance`) is a fresh `Check` with its own
`Solver`, `Env` and `Sink`, as its own query; the `check_fn` resets go, because each `Check`
owns its state (done: `Body::open`/`reopen` deleted, as every body already starts fresh; `nested`
is `check_copy`, run only by `finish_ret` and `finish_instance`, each a checker that checks nothing
else; `check_fn` saves no top-level counts or frames). A copy's `Sink` records no resolutions. A
library constant is `const_body(c)`, which reads global ranges from top-level facts, never the
reader's body; a cycle is the database's cycle diagnostic (done: a read asks `Keyed::konst`, the
`const_value` query; `const_busy` is gone). What swaps remain are frames, not bodies: `in_decl`
for a default argument read in its caller's solver, and a lambda's `Fence`. Until K6b deletes per-instance checking, a copy's
diagnostics are deduplicated by (node, code) against the generic check's.

### 5.3a A `fields` walk checked once (K6b, decision 756)

A walk of a type parameter's fields is checked once and unrolled by link, at the instance's
concrete type. Nothing below link sees a walk; nothing above it depends on a caller's types.

- **Type.** `Ty::Walked(of, w)` is "the field of `of` at walk `w`'s current index", for `of` a
  type parameter (or a `Walked` of one, for a walk inside a walk). A field-wise bound's
  `fields(T)` argument (`fields(Ms): FromOp<fields(T)>`) lowers to `Walked(Param(T), 0)`, read
  at the walk that meets it. A reserved `Ty::Field` index was rejected: it hides a second meaning
  in a type that already has one.
- **Check.** `for pat in fields(a, b)` over values of type parameters binds `pat` to
  `Walked(Param(i), w)` (the tuple of each value's, for several) and checks the body once.
  The members and operators of a `Walked(Param(i), w)` are the traits of `i`'s field-wise
  bounds and nothing else, so an unbounded walk can only move, lend or count its fields; any
  other use is E0606 with the fix `where fields(T): Tr`. Values walked together are of one
  type parameter, or of parameters a field-wise relation bound pairs (both have as many fields).
  `T(e for pat in fields(..))` with `T` a parameter checks `e` once, expecting
  `Walked(Param(T), w)`.
- **Typed body and IR.** `TStmt::Walk { walk, of, body }`, `TK::Walked(value, walk)` (the
  current field of a value) and `TK::WalkBuild { walk, of, each }` lower to `Stmt::Walk`,
  `Place::Walked` and `EK::WalkBuild`. Each is `T::Walk` in IR: generic IR has it, and
  linked IR's `Walk` is the empty `NoWalk`, as `Named` is `NoNamed`, so a backend matches it as
  `match *n {}` and needs no rule of its own.
- **Own.** `own.check` reads a walk's body as a loop body that runs any number of times, and a
  `Walked` place as a field that may be any of them (it overlaps each field and the whole).
- **Link.** `block` unrolls `Stmt::Walk` once per field of `of` at the instance's types, with
  `w` bound to the index: `Place::Walked(p, w)` becomes `Place::Field(p, k)`, `Ty::Walked`
  the field's type, `EK::WalkBuild` an `EK::MakeStruct` of each field's `each`. A walk of an
  enum value unrolls per variant under a tag test, as the checker's concrete walk does today.
- **Deleted.** `Copies.per_instance`, the answer's `per_instance`, the driver's `PerInstance`
  query and `walks_fields`, instance answers lowered per caller types (`Reach::Instance`'s
  walk path), link's per-instance keys, `Ty::Field` (copies' field types) and the walk's own
  growth rule: a walk that hands a boxed field to a fn that walks it again grows like any
  polymorphic recursion (R08.2.4) and is E0319 there.
- **Steps.** (1) bounds at calls (landed); (2) std's walks state their bounds (landed for
  `std/derive.cp`); (3) `Ty::Walked` and the IR forms, lowered, owned and unrolled, with no
  producer yet, under unit tests; (4) the checker makes them for a parameter's walk, std's
  `chain` and `Each` state their bounds, and the per-instance path is deleted in the same
  commit; (5) R08.2.13's cases move to the ledger by case.

### 5.4 Probes and modes

- Probes are undo logs (the design of rustc's `ena`): `Check::probe(|c| ..)` snapshots `Solver`,
  `Env` and `Sink` and rolls all three back. A probe's result type is `NoTy` (bool, enum, ids), so
  no `Ty` leaves a rolled-back probe. Writing `Answer` inside a probe is a debug assertion.
- `Check::quiet(|c| ..)` replaces `unsay`: it keeps types and resolutions and turns its
  diagnostics into causes its caller reports.
- Mode flags (`joining`, `assigning`, `allow_region`, ...) are one `Copy` struct `Mode` in `Env`,
  set only through `env.with_mode(m, |c| ..)`, which restores it.

### 5.5 Layers

`impl Check` exists only in `check/` and `body.rs`. `solve/`, `env/` and `sink/` define methods
on their own struct only, taking `&Inputs` and lower structs as arguments; an arch rule counts
`impl Check` blocks elsewhere (target 0). The `Solver` holds variables, `unify`, `occurs`,
`shallow`, `zonk`, snapshot and rollback, and never reports. Obligations, defaults, `close` and
`coerce` are check layer. `check/` is one layer with free calls inside it (expressions, statements,
patterns, calls and members are mutually recursive). `facts/` and `input/` read only
`TypedBody`.

### 5.6 Depth

Expression, pattern and type recursion goes through `Check::deeper(|c| ..)`. At a fixed cap it
fails once with a "nested too deep" diagnostic and gives the subtree `Error(Said)`; the cap is
the same natively and in wasm (recovery R6). Every stage that recurses on the tree has the same
policy.

## 6. Name facts: one owner per node

1. `resolve(item)` resolves every name token in the item's text, header included, whose meaning
   needs no types: locals, params, items, modules, library roots, labels, decorators, domains,
   context fields, and refinement labels (`T(label: R)` names `T`'s `@get` member `label`, by
   member lookup on `T`, with no std names). Items' `signature_syntax` calls the same
   `resolve_header(scope, syntax)` and records nothing. `use` lines belong to `ItemId::uses(module)`, a per-module item whose
   `resolve` records their tokens. It records
   `NameFacts: NodeMap<Resolution>` and the completion scope tree.
2. `body(item)` records only type-dependent resolutions through `Sink::resolve(node, r)`: members,
   methods, operators, record fields and named-argument labels, bare `self` fields, overload
   choices, `T.m` and `t.Pre` (they need a binding's type). A punned token (`f(x:)`, `S(x:)`)
   has its value in `NameFacts` and its label written once through `Sink::resolve_also(node, r)`,
   filling `Resolved::also`: the only second write allowed. A node in `NameFacts` cannot be inserted in `Sink`, and
   neither map accepts a second insert, in every build.
3. Unresolved uses of one spelling in one item share one diagnostic at the first use, with near
   names, the other uses as related spans; those uses get `Unresolved(Said(first))`. A token
   inside a parser `Error` node is `Unresolved(Parse)`; rename refuses while a same-spelled
   token is in one.
4. The editor index reads `NameFacts` and `TypedBody::resolved` and never re-derives a lookup;
   items' and the driver's recording sites go. `Resolution` is one enum (`resolution.md`).
5. What a lexical pass can and cannot decide (K7 scoping, 2026-12-29). The checker's order is
   binder, the fn itself, a `self` field, then by type (`variants.rs::nearer` runs before
   `expected_variant`), so a read that meets a lexical binder needs no types. One binder does
   need them: a `PascalCase` bare name in a refutable pattern is a tag test when the
   scrutinee's enum has that variant (`pattern.rs::refute_name`), else a binder; a lowercase
   one always binds (R02.7.1), so only the `PascalCase` ones are open. `resolve(item)` records such a name
   as open, and leaves it and every read whose lookup meets it to `body`, which writes them
   through `Sink::resolve`; the two maps stay disjoint. K7a builds `resolve(item)` beside today's
   recording and asserts, on every case, that each fact it records is the one `body` records;
   K7b stops `body` recording those tokens; K7c moves the editor index onto both maps. K7a step 1 (landed): the `resolve` query (`front::items::Resolve` over
   `cpl_check::resolve`) records each local read and the binder it meets; the index lists each
   read where the body names another variable (`Index::disagrees`), and the corpus editor
   property holds that list empty on every case. A name a lend hands on (R05.3.4) reads the
   block's copy but its facts name the binder's (`Env::handed_from`). A read the body records
   nothing for disagrees too: a nested fn's jagged range (`b: 0..a`) and a `t.P` value path,
   neither checked as a name expression, record theirs where they are read.
   K7b step 1: the body records no `Var` for a read scope decides (`Infer::scope_decides`,
   over the item's `cpl_syntax::scope::NameFacts`); `resolved_since` names it from its
   binder's `Binds`, so every consumer still reads one table.
   The checker reads those facts through `Bodies::names`, which the driver answers from its
   cached `Resolve` query; `Index::disagrees` checks body and query never drift.
   K7c step 1 (landed): each parameter's own name token, the receiver's too, records `Binds`
   (`Infer::bind_header`), even where the fn checks no body text, as a `= self` getter
   default; a later parameter's type that names it is a read. So every read scope decides is
   named from a fact, and the index's second scope walk (`index/scope.rs`) is gone.
   What K7 leaves to the items steps: a name that meets no lexical binder names an item (a
   fn, type, variant or const), and which one is the module tables' answer, not the text's.
   Its fact moves out of `body` when items answer per item (I4-I6), with K8.

## 7. Errors

- `diag.first-on-broken-line`: syntax before names before types before bounds (`CauseKey`).
- `Unbuilt` is a diagnostic with its own code; its failed types are `Said`. Target count zero.
- Internal invariant failures are `CompilerBug { stage: Check, item, node }`, never a user
  diagnostic and never a panic.

## 8. Migration: step p1.10 (with items), each sub-step green and measured

The K rows below and items.md's I rows are one migration step, `p1.10 checker and items`, in
`plan/next/migration.md`, run in this order: K0, K0.5, I0, I1, K1, K2, I2, I2b, K3a, K3b, K3c,
I3, K4, K5, I4, K6a, K6b, I5, K7, I6, K8, I7, K9. Each sub-step is one or more commits, and every new
check id gets a `plan/next/checks.toml` row with its step before the step closes. Every step is
gated by the status ledger, `recover.far` falling **with no stability row falling**, and no
regression in `bench.keystroke`, `incr.body-edit-local` and `incr.blank-line-local`. The lead
writes the design and reviews every commit before the next sub-step; one implementer (a child
session, as Ryan approved on 2026-12-03) implements in order and stops if the code contradicts
this doc.

| Step | What | Gate beyond the above |
|---|---|---|
| K0 (lands before the step opens: measuring sticks) | the isolated check harness: source in, printed typed body out; caret markers (`//   ^^^ Int` under a code line names the node whose span equals the carets, the outermost when desugared nodes share it; `^^^ resolves fn foo`; `^^^ E0302`), types and resolutions in fn bodies, diagnostics everywhere; milliseconds per case without lowering, every R02–R09 rule with check cases, std and accepted corpus programs with zero diagnostics and no `Error`; full mutant set nightly, sharded; a per-commit sample stratified by damage kind with a rotating seed; facts stability through the api; the S1–S21 cases; prefix family (every token prefix of 30 solutions); `perf.hostile-growth`; `recover.no-internal` counting CompilerBug and panics; metrics `recover.far`, `check.error-sites`, `check.infer-fields`, and a `metric.diag-cascade` baseline (p1.8 defines it); `tests/mutations.toml` freezes the generator (corpus files and hash, generator version, seed), the per-commit sample's seed is the commit hash; `recover.cause-local` nightly, ratcheted through `recover.far` until 0, then blocking | baselines against the intact file |
| K0.5 | the two panic classes (`imports.rs`, resolved twice); probes leaving `resolved` entries | panics 0 |
| K1 | item-relative node ids and `spans(item)` (3), facts held by node id as a new `NodeRef { item, node }` beside today's span-based `SourceId` (diagnostics move from `SourceId` to `NodeRef` in K3b, each producer touched once, and `SourceId` is deleted there), markers extended to the top level; `Ty::Hole`; sentinels (4.1); `open_holes` maps only `Hole` to a fresh `Var`, a signature's `Error` stays `Error` | `check.error-sites` falls; S21 (the std firewall gate is I5's) |
| K2 | `VarOrigin`, remembered failures, `close` (4.2), `zonk` stops mapping, `Var ~ Error` binds nothing; until K3a `close` produces cause-less `Error`, the remembered failure is a flag, and K3b fills causes | the four regression cases; S16/S17; 0 open after close |
| K3a | `Error(Cause)` with a temporary `Cause::Pending`, mechanically, in every crate | `check.error-pending` recorded |
| K3b | sites classified one or two files per commit through `Sink`, each diagnostic moving to node ids as its site is classified; 4.3's node rule; a node the checker refuses itself (e.g. `??` with `Unbuilt::Operator`, expr.rs ~110) is typed `Error(Said(..))`, so lower's L8 drops its duplicate refusal | `check.error-pending` falls; `recover.far` falls; `recover.no-internal.hidden` 0 and blocking (the `cause-*` scenarios met); `check.no-error-count` 0 |
| K3c | `Pending` and the driver's E9999 filter deleted | 0 E9999, 0 CompilerBug on all cases |
| K4 | the consumer table (4.3), items' matching included; 4.4; every comparison answers a `Clash` (`check.bool-compare` falls to 0) | S3, S5 (arguments of an unresolved callee keep types), S10, S15 |
| K4b | `COERCIONS` (4.5); the text-name checks moved to roles or kinds | `check.coercion-table`: one row per spec coercion rule, each with a case, no two rows matching one pair; 0 text-name checks |
| K5 | `Solver` with undo log; probes as transactions; `Mode`; field table published; types interned so `shallow` follows links by reference, with no clone | `check.infer-fields` falls; no cells in cpl-check (p1.9 excepts cpl-check; this closes it); an arity error in a lambda argument of an overloaded callee gives one diagnostic (gated: `scenarios/lambda-arity-overloaded.cp`) (gates met 2026-12-29: `check.infer-fields` 56+62 -> 38, no cell in cpl-check, the scenario gives one; `shallow_ref` follows links by reference at 29 sites, 197 `shallow` clones left; interning, which deletes them, is what is left; measured 2026-12-30, a release `cpl check` of `std-models/rooted.cp` (1.3 s) spends 2% in cpl-check and 2% in cpl-ty against 33% in cpl-items and 24% in cpl-syntax reading std, so interning is for the clones' code, not speed; the cold-check win is library artifacts, p1.11 and p1.12) |
| K6a | `Env`, `Answer`, nested frames; fresh `Check` per copy; `const_body` | swaps and resets gone |
| K6b | per-instance checking deleted per decision 756; R08.2.13 cases become bound errors | ledger, by case (started: `where fields(T): Tr` is a fn's `field_bounds`, met at each call field by field or by the caller's own; std/derive.cp's walks state theirs; 5.3a step 3, `Ty::Walked` and the walk's IR forms unrolled by link, is in; step 4a, a `for` walk over a parameter with field bounds checked once as a virtual parameter bound field-wise, is in; a constructor walk `T(e for _ in fields(T))` of a bounded parameter is checked once and built by link at each field (a range field keeps its ends as the trait call's `Self`); a fn's relation bound `fields(Ms): FromOp<fields(T)>` pairs the k-th fields of `Ms` and `T` (counts checked at the call), and walks of values of paired parameters, `for` and constructor, are checked once with one virtual parameter per walked parameter; an impl's `where fields(S): Tr` is met field by field where the impl is taken and binds each of its methods, so std's `each` walks once; a walk of one parameter with no field-wise bound is checked once too, its fields meeting no trait (`chain` states `fields(Ss): Seq<T>`, `Each`'s `Show` counts), and step 5's R08.2.13 cases state their bounds; the per-instance path is deleted: no `per_instance` answer, instance query, `Reach::Instance` or `Ty::Field` is left, walks of unpaired parameters in step and constructor forms with no generic build are errors, and a walk's polymorphic recursion is the ordinary growth of R08.2.10) |
| K6c | function sets as answers (3): each body lists the members it adds, `fn_set(key)` unions them | `param_adds`/`global_adds` gone (done: a body's adds are its answer's `SetAdds`, written once); `incr.body-edit-local` no worse; a body edit reruns no other `body` through a set |
| K7 | `resolve(item)`; one-insert `Sink::resolve`; 6.3; editor reads facts only; other recording sites deleted | `check.one-fact`; editor sweep floors hold; S4 |
| K8 | cpl-check reads no `Decls` (items.md I3–I6 supply the queries; the gate is reached at I6) | count of `Decls` reads in cpl-check: 0 |
| K9 | layers (5.5); depth (5.6) if not already done; file/fn caps | cpl-check overrides in `arch-allow.toml`: 0 |

K3b note, from K2's follow-up (2026-12-04): cf2062e1/e2's `dream.cp` gain E0302s that only
causes can remove. `domain V = read(..)` is refused, and the node type argument of
`t = Rooted(Graph.undirected(read<[V.count - 1](V, V)>()), ..)` remembers a failure (an E0302
the refusal hides). The impl head `Target<Int> for Int` then fixes that argument to `Int`, and
`win`'s `t.is_anc(v, l)` with `v: V` fails twice per line. Every `V` is rightly `Ty::Dom(V)`;
what is wrong is the guess. The rule "a variable that remembers a failure binds nothing
afterwards" removes the cascade, but same-ir against K2 gave 66 differences: passing programs
lowered `Int`, structs and domains as `Error` again, egoi23p4's false E0603s returned, cf2268c and
cf2159e changed verdicts. `Var ~ Ty::Error` also fires where `Error` is a placeholder rather than
a reported failure, so the flag cannot tell them apart; with causes the rule holds for
`Error(Said(..))` only. The rule, in `unify_now` before the `(Ty::Var(x), _)` arm (and
`bind_var` no longer passes its flag on):

```rust
(Ty::Var(x), t) | (t, Ty::Var(x)) if self.b.tys[*x].failed => {
    if let Ty::Var(y) = t {
        self.fail_var(*y);
    }
    true
}
```

Its case, `check/close/a-failed-variable-binds-nothing-after.cp` (K2's build types `xs` as
`List<Str>` silently; the case wants `xs[0]` to be the error):

```text
fn main():
    var xs = [nope]
//            ^^^^ E0201
    xs.push(3)
    let s: Str = xs[0]
//               ^^^^^ <error>
    print(s)
main()
```

core-08/infer-domain-from-bounds's E0806 after decls refuses its row bound is the same owner:
nothing fails there, so only `Unbuilt`'s cause can silence it.

## 9. Budgets

| What | Budget | Measured |
|---|---|---|
| `body(item)`, 50-line fn | < 2 ms | nightly counter: unifications and `solve` calls per body |
| 200-line program, std loaded | < 50 ms | `bench.check-cold` (796 ms; debt row, p1.9) |
| corpus front end | p95 < 100 ms, max < 500 ms | `bench.corpus-front` (p95 81 ms, max 866 ms) |
| a keystroke in a fn header | reruns that signature's callers only | `bench.keystroke`, `incr.*` |
| `body` reruns per edit (cpl-driver `early_cutoff`, the five `incr.*` checks, ratcheted) | body edit 1; top-level edit 0; blank line 0; signature edit: its callers only; impl added or removed: the bodies that asked; item added: 1, its own | body edit 1 → 1; top-level edit 46 → 0 since `top_read` (bodies read only the top level's ranges, domains and lambdas); signature edit 46 → 1 (I3a `decl_read`, 2026-12-30); from I0 (2026-12-04): blank line above an item 1 (the body below it), 0 since the lexer ends a block before the blank lines after it (2026-12-30), impl added 74 → 2 and removed 73 → 1, item added 47 → 1 |
| `VarOrigin` and undo logs | within 5% of the body budget | measured at K2 and K5 |
| crate size | < 15,000 lines in the layers (26.8k today) | G4 |

## 10. Rejected alternatives

| Option | Why not |
|---|---|
| Rewrite from scratch beside the old checker | 5,317 passing cases of behavior and no ledger until done; the editor needs K2–K4 now |
| A body-local `ErrId` with an import remap (rev 2) | a type crosses items in signatures, inferred results and copies; every crossing needs a remap, and a missed one indexes the wrong table |
| Keep `Ty::Error` and a side table of causes | drifts from the type it describes |
| Bind `Var` to `Error` on unification (rev 2) | facts depend on statement order (S16/S17) |
| A separate `Ty::Unknown` | `Var` already means unsolved |
| `resolve` as a first pass inside `body` | `body` would read the scope, so adding any item to a module reruns every body in it |
| Layers enforced by import rules | an inherent method calls any `pub(crate)` method without an import |
| Mode flags as parameters everywhere | rewrites hundreds of signatures in one recursive cluster |
| Whole-module inference | breaks per-item recheck and error locality (decision 131) |
