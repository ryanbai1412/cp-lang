# Phase 1: the structure the rest is built on

**Status:** third draft, 2026-11-29. The first draft was
reviewed by all ten lanes against main's code; their findings are folded
in, the four open questions are decided, and the second review's four
findings are folded (see "Decided in review").
Not yet built. Phase 1 of `migration.md`'s "Path from here".

This doc says what the new pipeline's layers hand each other once Phase 1
is done, the changes that get there, and how we know it is done. Phases
2 to 5 (conformance, the tools, the switch, the end-state suites) build
on it. Anything here that changes later changes all of them, so this is
meant to be the structure we keep, not a step towards it.

## What is wrong today

The layers exist as crates, and the crate graph is clean
(`layer_violations` 0). But some facts still cross more than one layer,
are decided twice, or are keyed by something that is not stable. Each
row was read on main.

| # | Today | Where | Why it is wrong |
|---|---|---|---|
| W1 | Check finds generic instances itself, walking the whole program from its top calls (`Walk`, `Cx::instances`, `reaching`, `explore`, `instance_of`) inside its fixpoint loop | check `instances.rs`, `lib.rs` | Instances are link's fact (contract 5). One edit rechecks everything |
| W2 | `Instances::answer` keeps the finished check context, or a copied `Seed` of it. Fixed: link's bodies, context copies and instances are each answered by a fresh checker (`body`, `instance`) | `instances.rs` | An answer depends on every body checked before it |
| W3 | Lower and the driver relay check's verdicts to link: `Func.instances`, `ctx_impls`, the domain table, `dom_rows`, global rows, struct field types (`Generic.structs`), settled set adds | lower `lib.rs`; `cpl-next/src/lib.rs:441-450` (`rows: &f.t.dom_rows` goes straight from check to link) | Two layers own each fact |
| W4 | Check settles function-value sets for the program (`param_adds`, `call_adds`, `global_adds`, keyed by `FnId`) | check set fixpoint, `lib.rs:473-478` | Sets are closed over instances, which only link has |
| W5 | Ownership runs twice: `own::before` on generic IR, `own::after` on instances | own `lib.rs:300-336`, `inst.rs` | Ownership decides once, after link |
| W6 | Check decides three copies (`TK::Owned`) | `assign.rs:319,388`, `index.rs:927`; arms in `free.rs:61`, `lib.rs:109`, `zonk.rs:84`, lower `lib.rs:1015` | Copy, lend and move are ownership's |
| W7 | Two pipeline drivers, build and constants; constants pass ownership an empty struct map, and `Evaluator` holds all of `Decls`, `main` and a batch | `cpl-next/src/lib.rs` `back`, `consts.rs` | One pipeline, one set of inputs |
| W8 | About 38 sites across 9 files ask "is this the program or std": `of_program`, `in_program`, `ours`, `quiet`, `is_program`, `== d.program`, `Kind::Std`, the `ModId(usize::MAX)` sentinel; `next_library_gates` counts 6 of them | collect, check, lower, link `events.rs:20`, engine `peep.rs`, the facade | Std is an ordinary library |
| W9 | Link caps instance growth at 400 (`LIMIT`) | link `lib.rs:82` | A cap is a guess. Growth is an error with its chain |
| W10 | Operators reach blanket impls through a checker-only search (`op_struct_meets`, check's `has_impl`) and a second channel, the `@from_op` decorator | check `from_op.rs`, `decls.rs:547`, `views.rs:91` | One impl search (R08.1.2) |
| W11 | `for i in a..b` over `Int` is a checker special case | check `loops.rs:358` | Ranges are ordinary std |
| W12 | Ids inside answers are program counters: `LambdaId`/`AddedId` owned by `FnId`, `copy` from `ids.next_copy()`, `FnRef.decl: FnId`, `ret(FnId)` | ir `ty.rs:23-27,58-62,338`; check `instances.rs:398` | An answer computed alone can't equal the build's except by luck |
| W13 | Cross-body facts settled over the whole program after the check: inherited requirements (`inherited_rejects`, a loop bounded by `calls.len()`), return cycles (`ret_cycles`), item errors said once (`reported`, `unmet_said`), held bodies woken by record names (`hold_names`) | check `call.rs:172-215`, `lib.rs:1583-1589,1861-1920` | Each is a whole-program pass with no owner in the layer model |
| W14 | The impl search reads check state: `Impls { rows: &self.dom_rows, memo: &self.b.impl_memo }`, and `index.rs:335` keys a cache on `dom_rows.len()` | check `lib.rs:1720-1726` | Whether an impl holds depends on which bodies ran first |

## The end state

```text
snapshot
  └─ syntax(file)                                       cpl-next-syntax
  └─ decls: scope, signature, impls, fields(StructId),
            domain(DomId), roles, entry(ModId)          cpl-next-decls
  └─ body(BodyKey) ───────────────▶ BodyAnswer           cpl-next-check  generic, per body
  └─ instance(BodyKey, targs) ────▶ InstanceAnswer       cpl-next-check  per instance, only for
                                                                         bodies that walk a type's fields
  └─ lower(answer) ───────────────▶ Lowered              cpl-next-lower  per answer
  └─ link(roots) ─────────────────▶ Program (raw)        cpl-next-link   asks for instances, closes sets
  └─ own(program) ────────────────▶ Owned                cpl-next-own    once, after link
  └─ canonical ▶ optimized ▶ engine | C++ | reference interpreter
```

Every arrow is a `cpl-next-db` query: a pure function of its key and the
queries it reads. There is no second cache shape (a memo map in a
driver); `Instances.answers` becomes the `instance` query. The driver
(`cpl-next`) owns no fact: it names the roots and wires queries together.

### Who owns each fact

| Fact | Decided in | Read through | Never |
|---|---|---|---|
| A name's meaning, a signature, an impl head, a struct's field types (constant ends via `const_value`) | decls | `Signatures`, `Scope`, `Items`, `fields(StructId)` | rederived by check, lower, link, own or a backend |
| Whether an impl holds for a type | decls, `Impls` view; a body-made domain's rows come from its `DomId` (`domain_rows`) | check, link | a check-wide row list or memo |
| What a std item means to the compiler (a role) | decls binds roles | a `Roles` view, by role | found by name (`syms.get("cut")`) |
| A domain written in a signature, at the top level, a struct's domain parameter, a `domain C` result, a `_` hole | decls, `domain(DomId)`; its size and start are decl-owned statics, written by the code at the declaration site | link's domain table | copied from check, seeded by the facade |
| A domain a body makes | that body, as `Stmt::Domain` over two of its locals | link, when it instantiates the body | a side table |
| A binding's slot, name, `var`, kind (user, temporary, hoist) | lowered IR (`Func.locals`, `names`, `vars`, `kinds`) | own, link, backends | `Typed.globals` copied by lower; one `temps` flag serving two rules |
| A global's type | decls when written; the top level's one answer, `top(root, build)`, when inferred, since a later statement can fix it (`var v = []` then `v.push(3)`, Ryan 11-29) | `global(TopValueId)` | each `let`'s initializer alone; a body's check |
| A body's types and locals | check, `body(BodyKey)` | lower | read by link |
| What a body puts in a set | check, as set flows in the body's own terms | lower writes them on the `Func`; link closes them | settled by check |
| Which params and captures a body holds by address (its lend facts) | the body: check answers them, lower writes `Func.holds` | link keys instances on them | inferred by own before link |
| Whether a fn needs a checked copy per instance | check, in the body's answer | `Func.needs_instance` | a check-side list |
| A callee's checked copy at concrete types | check, `instance(BodyKey, targs)` | check (a caller's open types) and link (the program) | found by check walking the program |
| Which instances the program has, each set's members, growth errors with their chain, inherited requirements at concrete types | link | own, backends | check, lower |
| Copy, move, drop, and the list of copies made | own, per instance (`Owned.copies`) | backends; `explain` | check, lower, a backend on its own, a second deriver in ir |
| A program-wide backend choice (C++ stack size, noinline under the address budget) | the backend's shared join (`opt::Shared`, `host::Shared`) | each instance's emission | hidden in a per-instance key |
| Item errors (a fn's, a struct's, a module's) | decls, per item | the reporter | a body answer, deduplicated by "first to reach it" |
| Which diagnostics a run shows | the reporter (facade), from each group's answers and link's reached instances | the tool | a layer branching on "program or std" |
| Which module is the entry | decls, `entry(ModId)`: the only legal predicate, used only by entry rules (R11.3.1 prelude, Rtrace.2) | collect, link events | `of_program`, `ours`, `quiet`, sentinels |

### Keys and ids

Every id an answer holds is a place inside something keyed by value.
Nothing load-ordered (`ModId`, a top-level value's index, a program
counter) appears in an answer. `Ty` is in every key and answer, so `Ty`
names items by value: `ItemNo` is the hash of its `ItemKey` alone
(ids.rs, the idea of rustc's `DefPathHash`), and two keys with one number
are an internal error, so `FnId`, `StructId` and `TraitId` in `Ty::Struct`,
`Ty::RangeTo`, `LambdaId` and `FnRef` are by value, and `TopValueId` in
`End::Global` is its item's hash. `next_fnid_in_answers` counts what is
still numbered by order: the `Global` slots.

```rust
// cpl-next-check
struct BodyKey { of: BodyOf, frames: Vec<CtxSetting>, at_impl: Option<SourceId> }
enum BodyOf {
    Fn(ItemKey),        // ItemKey: an item and the fn's place among the fns it writes
    Init(GlobalKey),    // a top-level binding's initializer
    Top(ModKey),        // a module's top-level statements
    Synth(SynthKey),    // a derived body (synth.rs)
}
struct CtxSetting { item: ItemKey, field: Sym, value: Sym }   // interned, not text
struct AnswerKey { body: BodyKey, targs: Option<Vec<Ty>> }    // None: the generic body

struct LambdaId { maker: AnswerKey, n: u32 }   // the n-th lambda its maker writes
struct CallId   { maker: AnswerKey, n: u32 }   // the n-th call that passes a set on (was AddedId)
struct MadeDom  { maker: AnswerKey, n: u32 }   // the n-th domain its maker makes
struct MadeStruct { maker: AnswerKey, n: u32 } // a local struct over its maker's domains, values or generics
```

The interned form of these is the database's. An instance's identity is
its `AnswerKey`; there is no copy number.

### The types that cross

```rust
struct BodyAnswer {
    key: BodyKey,
    typed: TypedFn,
    lambdas: Vec<LambdaInfo>,          // by n
    domains: Vec<DomMade>,             // by n
    structs: Vec<StructMade>,          // by n: each MadeStruct's fields
    flows: SetFlows,                   // what this body puts in sets (below)
    holds: Holds,                      // params and captures it keeps by address
    requires: Vec<Requirement>,        // its own; link inherits them per instance
    needs_instance: bool,
    records: Vec<RecordName>,          // record names this body makes
    msgs: Vec<Msg>,                    // body diagnostics only, each placed
}
struct InstanceAnswer { key: AnswerKey, typed: TypedFn, lambdas: Vec<LambdaInfo>,
                        domains: Vec<DomMade>, structs: Vec<StructMade>, flows: SetFlows,
                        holds: Holds, msgs: Vec<Msg> }

// What a body reads from outside itself. Each is a query; nothing else is readable.
trait BodyInputs {
    fn build(&self) -> &BuildSettings;                       // checks, judge: a db input
    fn signatures(&self) -> &dyn Signatures;
    fn scope(&self) -> &dyn Scope;
    fn impls(&self) -> &dyn Impls;
    fn roles(&self) -> &dyn Roles;
    fn global(&self, g: GlobalKey) -> Arc<GlobalSig>;
    fn domain(&self, d: DomId) -> Arc<DomSig>;               // decls' domains and made ones
    fn ret(&self, k: &BodyKey) -> Arc<RetSig>;               // a `_` result: type, the domains it makes, its lend marks
    fn instance(&self, k: &BodyKey, targs: &[Ty]) -> Arc<InstanceAnswer>; // what an instance fixes
    fn holds(&self, k: &AnswerKey) -> Arc<ResultHolds>;      // which of a callee's results are lent (R05.6.1)
    fn expansive(&self, k: &BodyKey) -> Option<Arc<Chain>>;  // its generic call cycle grows: E0319
    fn lambda(&self, l: &LambdaId) -> Arc<LambdaSig>;        // a closure from another body
    fn record(&self, r: &RecordName) -> Arc<RecordSig>;      // decls says which body makes it
    fn const_value(&self, c: &ConstKey) -> Result<Value, ConstError>;
}
```

`ret`, `holds`, `instance` and `const_value` can form cycles. The
database finds the whole cycle (every active key between the two
entries) and answers each member from that set, whichever key a caller
demanded first: `ret` gives the declared result; `holds` is a fixpoint
over the cycle from no marks, which ends because marks only grow; a
constant gives `ConstError::Cycle`. The error is said in the answer of
the member with the least key, so it is said once and the same way each
run and in the editor. `db.rs:218-227` recovers at the re-entered key
today; change 1 replaces that, tested with two demand orders giving the
same messages.

`instance` reads can't recurse without end. Whether a body's instances
grow is decided from generic facts alone. `generic_calls(k)` lists each call
of k's body with its callee and type arguments, resolved without reading
`instance`. A call inside a fields walk over a parameter `T` has the
arguments `FieldOf(T)`, read from the walk's syntax, since the walk's body
is not checked generically. `expansive(k)` reads `generic_calls` over k's
generic call-graph cycle and builds its graph over (body, type
parameter). An edge grows when a callee's type argument wraps the
caller's parameter, or names a `MadeDom` or `MadeStruct` of the caller,
which is new in each instance. A `FieldOf(T)` edge grows when decls'
`expansive_struct` finds an expanding cycle in the field types of the
structs reachable from `T` (the same test over (struct, parameter)). A
cycle through a growing edge is E0319 with that chain (the
finite-expansion rule, ECMA-335 II.9.2). Only after `expansive` does a
body read `instance` for the callees that fix its open types, so body,
`instance` and `expansive` form no query cycle. With no growing cycle,
the reachable instance keys are finite and every remaining cycle is an
equal key, which recovery answers. Link uses the same query, so no test
needs a demand stack or a cap. Tests: a polymorphically recursive fn, a
fn calling itself at a domain it makes, and a fields walk over
`struct Nest<T> { next: Option<Nest<List<T>>> }` each give E0319; a plain
recursive generic fn and walk give none; each is demanded body first and
link first.
Held bodies and their wake-up (`Cx.named`, `held`, `hold_names`) go: a
body that needs a record reads it.

```rust
// Set flows: "this goes into that", in the body's own terms.
enum SetPlace {
    Param(u32, SetPath),        // a set slot inside the k-th parameter's type
    Ret(SetPath),               // inside the result's type
    Yield(SetPath),             // inside a yielded value's type
    Global(GlobalKey, SetPath),
    Call(CallId, ArgOrRet, SetPath), // at a call: an argument's or its result's slot
}
struct SetPath(Vec<u32>);       // through struct set arguments and fn-value sets
enum SetSource { Lambda(LambdaId), Place(SetPlace) }
struct SetFlows {
    flows: Vec<(SetSource, SetPlace)>,
    calls: Vec<(CallId, Callee)>,   // Callee: a BodyKey, or a trait member link resolves per instance
}

// cpl-next-lower: one answer in, its fns out
fn lower(item: &ItemIn, answer: &BodyAnswer | &InstanceAnswer) -> Lowered
struct Lowered { key: AnswerKey, funcs: Vec<Func<Ty>> }   // its fn, its lambdas, the value-intrinsic fns it names
// Func gains: sets: SetFlows, holds: Holds, needs_instance, kinds: Vec<LocalKind>

// cpl-next-link
struct Inputs<'a> {
    decls: &'a dyn LinkViews,                       // items, names, fields, domain(DomId), impls
    lowered: &'a dyn Fn(&AnswerKey) -> Arc<Lowered>, // lower(body(..)) or lower(instance(..))
}
fn link(v: Inputs, roots: &Roots) -> Program

// cpl-next-own
fn own(d: &dyn Signatures, p: &mut Program) -> Owned   // Owned.copies: each copy, its rule, its site

// cpl-next: one driver
fn build(snap: &Snapshot, roots: Roots, want: Want) -> Result<Built, BuildError>
enum BuildError { Diagnostics(Diagnostics), Cycle(Vec<ConstKey>) }
```

The names are the intent. A change that needs a field not listed here
says why in its commit.

## Invariants

"Tested" means a test or a ratchet fails when it breaks. "Judged" means
a reviewer decides from the code and this doc. Every counter named here
is NO_RAISE from the start of the phase: no signed row raises it.

| # | Invariant | Checked |
|---|---|---|
| S1 | A body's answer depends only on its key and `BodyInputs`. Answered alone in a fresh database, it equals the build's, ids included | Tested: `a_body_answered_alone_is_what_the_build_has`, every body of std and the corpus subset; `next_fnid_in_answers` 0 |
| S2 | The same for `instance(BodyKey, targs)`. No struct in check holds a whole-program table past one body, by value, by reference or behind `&dyn BodyInputs` | Tested: the instance form of S1; `next_retained_check_state` 0, counted by that definition |
| S3 | Lower is a pure fn of one answer and its `ItemIn`, which holds only what that body names | Tested: each-answer-alone == `lower()`; `next_whole_program_inputs` 0, counted by structure (a slice, map or closure over a whole table), outside the database's own loops |
| S4 | Link reads nothing check decided except through lowered IR | Tested: `link_reads_check` 0; `next_lower_relay_fields` 0, counted at every construction of link's `Inputs`, the driver's included |
| S5 | Link alone decides which instances exist, closes every set and finds growth, with no round count | Tested: `next_iteration_caps` 0, `next_check_set_facts` 0, `next_per_instance_checks` 0; growth cases give E0319 with their chain |
| S6 | Ownership runs once, on instances, makes no instance, and decides every copy; every copy a backend emits is in `Owned.copies` | Tested: `next_own_before_sites` 0, `next_check_owned_decisions` 0, `next_ownership_outside_own` 0, `next_hidden_generic_copies` 0, `next_copy_mismatches` 0 (explain's list equals what each backend emits) |
| S7 | One driver builds everything that runs, constants included | Tested: `next_const_evaluators` 1; a constant and a program from one source get the same struct layout |
| S8 | No layer asks whether a module is the program or std. Groups are checked whole; the reporter picks what to show; entry rules use `entry(ModId)` only | Tested: `next_library_gates` 0, counting every form W8 lists in every crate; a library checked alone equals it under each importer, byte for byte |
| S9 | Every case's verdict is the same or better on the engine, C++ and the reference interpreter (where it finishes), and runs are deterministic | Tested: a fresh full run against the phase's start; `determinism`, the same build twenty times, byte-equal; `next_hash_order_reads` 0 |
| S10 | A reader can say from this doc which layer owns each fact, and finds no fact owned twice in the code | Judged: the blind audit, asked directly |
| S11 | Each "Delete" below is gone with no renamed stand-in | Tested: `next_phase1_leftovers` 0, counting the qualified definitions (`struct Walk`, `fn reaching`, `const LIMIT`, `pub fn before`, `TK::Owned`, the fields `ctx_impls`, `dom_rows`, `param_adds`, `call_adds`, `global_adds`, `op_struct_meets`, `range_of`, `range_literal`, …); judged for renames |

## The changes

Each is one landing or a short series with its own compare, and deletes
what it replaces in the same landing (`building.md` rule 12).

### 0. Counters that can see the violation

Before any code moves: make the S-counters NO_RAISE; redefine
`next_retained_check_state` to S2's wording and `next_lower_relay_fields`
to every `Inputs` construction; widen `next_library_gates` to every W8
form and classify each site as gate or entry rule; add
`next_fnid_in_answers`, `next_copy_mismatches` (new side),
`next_hash_order_reads`, `next_phase1_leftovers`, `next_roles` and
`next_role_members` (shrink-only, from its count after J's ranges commit); build the determinism test and run
the three runners on every case. Each definition change carries its
measurement-change row.

### 1. Keys, ids and answers from inputs (W2, W12, W13, W14)

1a. Keys and ids by value: `BodyKey`, `AnswerKey`, `LambdaId`, `CallId`,
`MadeDom` as above; `CtxSetting` interned. Delete `ids.next_copy` (done:
a copy is the hash of its body's key and type arguments) and `ret(FnId)`;
name a top-level value by its item, not its index, and a global's set slot
by that value.

1b. `BodyInputs` as database queries over Arc-owned views. `answer`
builds a fresh `Cx` for one key and reads only these. What the seed
copies today becomes a read:

| Seed or `Cx` field today | Becomes |
|---|---|
| globals, named-global ids, top slots | `global(GlobalKey)` |
| domains, `dom_rows`, `impl_memo` | `domain(DomId)`, `impls()` (rows from the id; memo per query; `index.rs:335` keyed by type alone) |
| `found_ret`, done fns, `ret_cycles` | `ret(&BodyKey)`, cycle recovery |
| `demand_open`, `inst_done` | `instance(&BodyKey, &targs)`, after `expansive` |
| `inst_stack`, `grows` | `expansive(&BodyKey)` |
| own's `decl_func` rewriting callees' results, `marked` | `holds(&AnswerKey)`, recovered as a fixpoint |
| other bodies' `lambdas` | `lambda(&LambdaId)` |
| consts | `const_value(&ConstKey)` |
| `param_adds`, `call_adds`, `global_adds` | not read: the body answers `SetFlows` (change 4) |
| `reported`, `unmet_said` | item errors move to decls; the reporter says each once |
| `named`, `held`, `hold_names` | `record(&RecordName)` |
| `inherited_rejects` | the body's own `requires`; link inherits them (change 2) |

```rust
fn instance(db: &Db, k: &BodyKey, targs: &[Ty]) -> Arc<InstanceAnswer> {   // a db query
    let mut cx = Cx::for_body(db.body_inputs(), k);    // fresh; nothing carried over
    Arc::new(cx.check_instance(k, targs))
}
```

Delete: `Seed`, `Instances`, `Cx`'s whole-check fields, `inherited_rejects`,
`ret_cycles`, `reported`, `unmet_said`, `hold_names`. Test: S1, S2.

From a from-scratch review (2026-11-29), five choices above kept today's
shape; 1b takes the from-scratch one instead:

- **Values by id, slots by link.** A top-level value, a library const
  and a lambda are named by a stable id in every answer
  (`VarRef::Top(TopValueId)`, `VarRef::Const(ItemNo)`, a `LambdaId` of
  its body and index). Only link turns ids into global slots and
  instances. `global` answers a type, never a slot number.
- **A const is an item with a body.** Its initializer is checked as its
  own body, lowered once as `FuncKey::Const`, and link sets its global
  before main, after the consts it reads (R01.6.1). The compile-time
  evaluator (change 6) reads the same answer.
- **Inputs and inference are two types.** `Cx` splits into `Inputs`
  (borrowed views and the keyed queries above, read-only) and `Infer`
  (one body's variables, locals and errors). `Cx::for_body` is a new
  `Infer` over shared `Inputs`, so no field is whole-program by accident.
- **Signatures per item.** `signature(ItemId)` replaces reading one
  `decls(root)`, so a signature edit reaches only the bodies that name it.
- **Bodies hold no positions.** Typed trees and IR carry body-local node
  numbers; positions live in the body's source map (`incremental.md`,
  "Identity"), so a comment or reformat inside a fn stops at that map.
- **No whole-program bundles.** `Typed` (every body, globals, domains,
  lambdas) and `Generic` (every fn, `whole`, `adds`, `ctx_impls`) are
  deleted, not slimmed: each layer reads per-item answers from the
  database. Both are gone: the top level's check answer is a `BodyAnswer`
  like any body's (`main` its body, the globals its locals), and its
  lowered answer a `Lowered` (with the globals). Link reads the top level
  as the body `Main`, and takes what every root body gives sets and the
  domains it declares before it reads any set. `next_bundle_fields` stays
  at 0.

### 2. Link asks for instances; the old walk goes (W1, W9 in part)

```rust
// cpl-next-link: one worklist for instances and sets (change 4 adds the sets)
let mut queue: VecDeque<InstKey> = roots.into();
while let Some(key) = queue.pop_front() {
    if !self.intern(&key) { continue; }
    if let Some(chain) = v.expansive(&key.body) { self.error(E0319, chain); continue; } // generic answers
    let l = (v.lowered)(&self.answer_key(&key));      // generic, or instance(..) if needs_instance
    let inst = self.instantiate(&l, &key);            // pushes each callee's InstKey
    self.inherit(&inst);                              // its callees' requirements at concrete types
    self.insts.push(inst);
}
```

Context copies are instances: a call of a trait fn under a context
demands that copy's `BodyKey`, and each copy has its own sets. Delete:
`Cx::instances`, `Walk`, `reaching`, `explore`, `instance_of`,
`top_calls`, `edges`, `ids.insts`, `Func.instances`, `ctx_pending`,
`ctx_made`, `ctx_fns`, `Typed.ctx_fns`, `Generic.ctx_impls`, check's
growth test. Test: the 170-case context/uses/fields compare, E0319
chain cases, the full compare.

### 3. Domains, bindings and fields from their owners (W3)

- A domain decls declares (signature, top level, struct parameter,
  `domain C`, `_`) is `domain(DomId)`. Its size and start are
  decl-owned statics, a `GlobalKey` space of their own, written by the
  code at the declaration site.
- A domain a body makes is `Stmt::Domain { id: MadeDom, len: Local, lo: Local, counted }`,
  after the statements binding `len` and `lo`. A callee's `_` result
  that is a domain it makes comes back in `RetSig.made`; link makes it
  per instance. A method copy for a made domain is an instance whose
  captures are that domain's `len` and `lo`.
- A top-level binding's row is a local of its module's `Top` body.
- Struct field types are decls' `fields(StructId)`, including a local
  struct whose fields name only decls' things (`Scope::local_struct(item,
  at)`). A local struct over its body's made domains, values or generics
  is a `MadeStruct`, its fields in the body's answer, made by link per
  instance like a `MadeDom` (core-01/local-items.cp).

Delete: `TStmt::Domain` collection in lower, `Whole`, `Generic.domains`,
`Generic.globals[..].row`, `Generic.structs`, `Typed` field types,
`t.dom_rows` in link's inputs, the facade's `fresh_doms` seeding
(`cpl-next/src/lib.rs:378-381`), own's field rebuild (`lent.rs:86`).
Struct-field verification moves from own to decls. Test: each domain
kind on three runners, top `var` and cell rows.

### 4. Sets are closed by link, in the instance worklist (W4)

Instance keys carry sets (`InstKey.sets`, `CTy::Struct`/`CTy::Fn` set
arguments), so sets and instances are one fixed point, not two passes:

```rust
// slots: (InstId, SetPlace). Members: lambda instances. Slots are visited in InstId order.
while let Some(work) = self.next() {                  // instances first, then stale slots
    match work {
        Work::Inst(key) => self.instantiate_and_flow(key),   // adds its flows, marks slots stale
        Work::Slot(s) => {
            let now = self.eval(s);                   // union of its sources; only grows
            if now != self.members[&s] {
                self.members.insert(s, now);
                self.stale_readers(s);
                self.rekey_demands_through(s);        // a callee whose key names s gets the new key
            }
        }
    }
}
let program = self.reachable_from(roots);             // instances superseded by a grown key drop out
```

It ends: members are lambda instances link made, slots only grow, and a
key that would contain itself is E0319 when first met, in InstId order.
A trait member in `SetFlows.calls` is resolved per instance (R08.2.10).
Delete: check's set fixpoint, `param_adds`, `call_adds`, `global_adds`,
`SetAdds`, the per-body settled `Adds`, the `live` pass,
`Generic.adds`, `Summaries`. This is the riskiest change; it starts with
a prototype over the core-04, core-09, std-segtree and path-fold cases.
Test: those, a set reaching itself, sets in struct fields and results,
the full compare.

### 5. Ownership once, after link (W5, W6)

Lend facts are per-body: which params and captures a body keeps by
address, from its signature (`lends`, `var`) and its own code (a struct
literal storing a held param, packs, captures by address, R05.10.1).
Check answers them and lower writes `Func.holds`. Link keys instances
and closure layout on them. Own then runs once, per instance, and makes
no instance:

```rust
let prog = link(inputs, &roots);
let owned = own(&d, &mut prog);
//  - scalar read: copied
//  - heap read: lent if it doesn't escape; moved at its last read; otherwise E0602, asking
//    for `.clone()`, said once per decl (R2)
//  - an argument to a `var` or lent param is a place: a fresh one is spilled to a temporary;
//    it is never moved into a param the callee keeps
//  - a call that also writes a place it reads gets a visible copy (R4), listed in Owned.copies
//  - @cache, R05.6.3, lender checks per instance, each said once at the decl's site
```

Step 5a (landed): the marks are made per body. `own::lend_marks` marks one body
group (a body and the lambdas it makes) against what each fn it calls lends, read from that
fn's `lends` answer; a recursive cycle settles as the database's least fixpoint, and the
globals come from `marked_globals`, the top level marked. `own::before`, `Holds`, the `Pull`
bridge and the hand-kept fixpoint are deleted. What is left: the marks are still made by own
before link, as types, because `next_lent_outside_own` keeps every `Ty::Lent` in own; link
keying on per-body lend facts (above) needs that rule restated first.

A binding's kind is `LocalKind { User, Temp, Hoist }`: the checker's
three copy decisions become `Hoist` locals read plainly, and R07.5.10
reads `Temp`. Generic-IR verification moves into lower's verify.
Delete: `own::before`, `Before`, `lent::mark`, `TK::Owned` and its arms,
`Func.temps`, the R05.2.2 hidden generic copies, ir's `copies.rs`
re-derivation. Fix first: an element read out of a fresh temporary
moves out; a range or slice read stays a view (R07.5.10). Test:
core-07/view-of-a-temporary-in-a-var, ownership/fn-temp-let and -var
stay rejected; one message per decl with two instances; a `var` param
never gets a moved rvalue; the std.poly cases; `Tally(..).count` and the
dsu bench build under g++.

### 6. One driver (W7)

```rust
pub(crate) fn build(snap: &Snapshot, roots: Roots, want: Want) -> Result<Built, BuildError> {
    let prog = link(snap.link_inputs(), &roots);
    let owned = own(snap.decls(), &mut prog);
    canonical_and_optimized(prog, owned, want)
}
// a program:  build(snap, Roots::entry(main), want)
// a constant: const_value(c) = build(snap, Roots::value(c), Want::value())   // a db query
```

Delete: `back`'s and `consts.rs`'s sequences, `Evaluator`'s whole-program
state, `Ran::Open`. Test: S7, a constant cycle, a constant in a
signature.

### 7. Groups, not program-or-std (W8)

```rust
struct GroupKey { root: Option<FileId>, members: Vec<ModName> }  // std: root None; members sorted
fn group_keys(db) -> Arc<Vec<GroupKey>>;                         // from StdComponents and the roots
fn group_bodies(db, k: &GroupKey) -> Arc<GroupAnswer>;           // every body of the group
fn group_decls(db, k: &GroupKey) -> Arc<GroupDecls>;             // module places by name
// build of P:        report(P's group) + report(each group P reaches, for the bodies P reaches)
// check <lib>/editor: report(the whole group)
```

Build settings are the `build()` input, not part of the key. Every
`Msg` is placed (unknown types at the innermost type, a missed `use` at
its line); `Msg.module` goes. There is no `deferred`: a body's messages
are fixed by its group, and whether a run shows them is the reporter's
choice from link's reached instances. Delete: every W8 site that is a
gate, `Names::of_program`, `in_program`, `ours`, `quiet`, the
`ModId(usize::MAX)` sentinel, `load_std`'s empty program module,
`std_unchecked_in`, `std_group_unchecked`, `whole_module_errors`. Test:
S8, std alone vs whole, a build reaching an untyped library body.

### 8. One impl search, ordinary ranges, no cap (W9 to W11)

- Operators search impls the one way: a written head outranks a
  blanket impl (R08.1.2); two at one rank are E0202. Delete
  `op_struct_meets`, check's `has_impl` (`from_op.rs:80`), and the
  `@from_op` decorator (`Decls.from_op`, `marked_from_op`,
  `op_struct_fn`): a struct's op is found by its `FromOp` impl.
- `for i in a..b` is `Discrete.span` and `Range.each`, stepping with
  `wrapping_add`; ordinal pieces use `Domain.piece`. That the step never
  wraps is the constructor's documented invariant, judged until the
  prover can check it. Delete `range_of`, `range_literal`, the `Int`
  loop. The C++ hot loop stays within the old loop's interleaved spread,
  or 3%. Roles don't rise.
- Growth through a trait call follows the call to the impl it picks
  (R08.2.10). Then `LIMIT` goes.

### 9. Types that forbid the wrong state

- **IR typed by stage.** Places and calls get one type per stage:
  generic (`Place::Const`, calls by `FuncKey`), instance (only globals
  link numbered, only instances) and canonical. A backend can't be
  handed a place link has not numbered, so the backends' `unreachable!`
  arms and the verifiers' checks for such places go; verifiers keep
  checking what a type can't. Types too: the checker infers in its own
  type, with variables; answers and IR carry a closed `Ty` with no
  `Var`, and the fields-walk's `Field(ty, k)` exists only in instance
  types.
- **Deterministic by construction.** A map whose iteration reaches an
  answer, IR or output is ordered (`BTreeMap`, or insertion order of a
  deterministic walk). A lint rejects iterating a `HashMap` in
  `cpl-next*`; `next_hash_order_reads` reaches 0 and the lint replaces it.

## Order

```text
0 counters ─▶ 1a keys, ids ─▶ 1b answers from inputs ─▶ 2 link asks ─▶ 3 domains, fields ─▶ 4 sets ─▶ 8c no cap
                                                                   └─▶ 5 own once ─▶ 6 one driver
7 groups, 8a impls, 8b ranges, 9b ordered maps: after 0, independent of 1 to 6
9a IR typed by stage: after 2, since link owns numbering
```

1a comes before S1's test, since S1 compares ids. 2 needs answers with
no carried state; 4 needs link to make every instance; 5 needs lend
facts from bodies, which 1b answers.

## Done when

| Criterion | Target | How |
|---|---|---|
| Counters | Every counter in S1 to S11 at its target, each NO_RAISE | Tested, `scripts/debt-ratchet.py` |
| Answers stand alone | S1, S2, S3 over std and the corpus subset | Tested |
| Behaviour | No case worse on any runner than at the phase's start; determinism passes | Tested, fresh full run |
| Deleted | S11 | Tested, then judged for renames |
| Docs | Contracts 3, 4, 5 and 8, `incremental.md` (including `host::Shared`) say what this doc says; "What is wrong today" is empty and this doc is folded into the contracts | Judged |
| Lasts | The blind audit finds no fact owned by two layers, no whole-program state behind a per-item name, and no load-ordered id in an answer | Judged |

## What would make us change this later

- **Incremental reuse after link.** `owned`, `optimized`, `bytecode` and
  `cpp_fn` are cached per instance. Instance identity is link's and own
  makes none, so those keys hold. C++ also reads `host::Shared`, a
  program-wide join, as an explicit input.
- **Parallel checking.** S1 makes bodies independent, so the database
  can check them on many threads.
- **The playground and the editor** read the same queries through the
  facade; nothing needs a whole build.
- **Events and the debugger** are placed on instance IR by link
  (contract 8) and need nothing from check.

Phase 2, from the same from-scratch review:

- **Users see only the checker's diagnostics.** An internal error any
  program reaches (today bare `fn h() -> _` gets an optimized-IR
  `E9999`) is a checker bug. A fuzz test over mutated corpus programs
  fails on any internal error.
- **Layering by types and crates.** Each counter that can become a crate
  dependency or a type does; a grep counter stays only where nothing
  else sees the violation, since names can be gamed.
- **Fields-walk without re-checking.** Study whether checking a generic
  body once and expanding the walk in lower or link replaces
  per-instance checks. It may need language decisions.
- **One pipeline.** The old compiler goes at the switch; until then
  every gate that compares against it is a cost.

## Decided in review

All ten lanes reviewed the first draft (verdicts 0.45 to 0.6). Their
findings are folded in above. The four open questions:

1. **Database query or memo map:** a database query in Phase 1 (seven
   lanes). A memo map is a second cache shape and would need its own
   exemption from S3. It needs `BodyInputs` Arc-owned first, which 1b
   does.
2. **Set terms:** the first draft's `SetTerm` missed sets inside struct
   and fn types, results and yields, and keyed callees by `FnId`.
   `SetFlows` above replaces it. Sets and instances are one worklist
   because instance keys carry sets.
3. **Lend modes:** link keys on lend facts, which are per-body and
   answered with the body; own never splits an instance. Six lanes
   preferred own splitting, on the ground that keying link on lend modes
   needs ownership before link. It doesn't: what link needs is which
   params and captures a body keeps by address, a fact of one body like
   its types, while every copy, move and drop decision stays in own,
   once. Own splitting would make a second layer create instances and
   change the per-instance cache keys after link.
4. **Facts owned by the wrong layer:** impl rows and memo (now decls),
   roles (decls, by view), struct field types (decls), decl-made domain
   slots (decls), lambda and copy ids (by value), growth and inherited
   requirements (link), item errors (decls), the copy list (own),
   program-wide backend choices (the backend's shared join).

The second draft's review (verdicts 0.65 to 0.7; B, D, G, A, E, F no
objection) found four more, folded in above:

5. **Instance checks recursing (C):** `instance` read by check had no end
   on a growing chain. Growth is now `expansive`, a query over generic
   answers.
6. **Load-ordered ids inside `Ty` (I):** an item's number in `Ty` is a
   stable hash of its `ItemKey`, the same in any load; cycle recovery
   finds the whole cycle and says its error at the least key.
7. **Lend facts across bodies (H, F):** a callee's lent results are
   `holds(AnswerKey)` and `RetSig`'s marks, a fixpoint over a recursive
   cycle, so `Func.holds` is a function of its key.
8. **Local structs over a body's domains (J):** `MadeStruct`, owned by
   the body's answer and made per instance by link.

The third draft's review (D, I, C) found the growth rule incomplete,
folded in above:

9. **Growth the call graph can't see (C, D, I):** `expansive` reads
   `generic_calls`, not body answers, so it forms no cycle with
   `instance`. A fields walk's calls are `FieldOf(T)` edges, judged by
   decls' `expansive_struct`, and an argument naming a body-made domain or
   struct grows.
