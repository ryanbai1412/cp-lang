# Phase 1: the structure the rest is built on

**Status:** written 2026-11-29 from main's code, for review by every lane.
Not yet built. Phase 1 of `migration.md`'s "Path from here". It says
what the new pipeline's layers hand each other once Phase 1 is done, the
changes that get there, and how we know it is done.

Phases 2 to 5 (conformance, the tools, the switch, the end-state
suites) build on this. Anything here that changes later changes all of
them, so this doc should be the structure we keep, not a step towards it.

## What is wrong today

The layers exist as crates, and the crate graph is clean
(`layer_violations` 0). But some facts still cross more than one layer,
or are decided twice. Each one below was read on main.

| # | Today | Where | Why it is wrong |
|---|---|---|---|
| W1 | Check finds generic instances itself, by walking the whole program from its top calls (`Walk`, `Cx::instances`, `reaching`, `explore`, `instance_of`), inside check's fixpoint loop | `cpl-next-check/src/instances.rs`, `lib.rs` fixpoint | Instances are link's fact (contract 5). The walk makes check a whole-program step, so one edit rechecks everything |
| W2 | The per-instance query `Instances::answer` keeps the whole finished check context, or a copied `Seed` of it (all globals, lambdas, set adds, ids, errors) | `instances.rs` `Instances { cx }` | An answer depends on every body checked before it, so it can't be cached by its key |
| W3 | Lower copies check's verdicts into `Generic` for link: instance lists (`Func.instances`), context copies (`ctx_impls`), the domain table, global rows, and settled set adds | `cpl-next-lower/src/lib.rs` `lower`, `whole`, `ctx_impls` | Link reads checker facts through lower. Two layers own each fact |
| W4 | Check settles function-value sets for the whole program (`param_adds`, `call_adds`, `global_adds`) | `cpl-next-check` set fixpoint | Sets are closed over instances (contract 5), which only link has |
| W5 | Ownership runs twice: `own::before` marks lends on generic IR before link, and `own::after` runs on instances | `cpl-next-own/src/lib.rs` `before`, `inst.rs` `after` | Ownership is decided once, after link (architecture rule 1). Link keys instances on marks ownership made |
| W6 | Check decides copies: three `TK::Owned` constructions that lower turns into copies | `assign.rs` (2), `index.rs` (1) | Copy, lend and move are ownership's decisions |
| W7 | Two pipeline drivers, build and constants. Constants pass ownership an empty struct map | `cpl-next/src/lib.rs` `back`, `consts.rs` | One pipeline, one set of inputs |
| W8 | Six gates ask "is this module the program or std?" and check or report differently | `collect.rs`, check `lib.rs`, `cpl-next/src/lib.rs` | Std is an ordinary library (principle "small core, no privileged stdlib") |
| W9 | Link caps instance growth at 400 (`LIMIT`) | `cpl-next-link/src/lib.rs` | A cap is a guess. Growth is a closed-list error with its chain (contract 5) |
| W10 | Operators skip blanket impls through a checker-only search (`op_struct_meets`) | `cpl-next-check/src/from_op.rs` | One impl search (R08.1.2) |
| W11 | `for i in a..b` over `Int` is a checker and lowering special case | `loops.rs` | Ranges are ordinary std (`Discrete.span`, `Range.each`) |

## The end state

```text
snapshot
  └─ syntax(file)                                   cpl-next-syntax
  └─ decls: items, scope(ModId), signature(ItemId),
            domain(DomId), global(GlobalId)         cpl-next-decls
  └─ body(BodyKey) ──────────────▶ BodyAnswer       cpl-next-check   (generic, per body)
  └─ instance(BodyKey, targs) ───▶ InstanceAnswer   cpl-next-check   (per instance, only for
                                                                      bodies that walk a type's fields)
  └─ lower(answer) ──────────────▶ Lowered          cpl-next-lower   (per answer, pure)
  └─ link(roots, demand) ────────▶ Program (raw)    cpl-next-link    (asks for instances, closes sets)
  └─ own(instance) ──────────────▶ owned IR         cpl-next-own     (once, after link)
  └─ canonical ▶ optimized ▶ engine | C++ | reference interpreter
```

Every arrow is a pure function of its key and the views it reads. None
reads another body's answer except through a named view. That makes
each one a `cpl-next-db` query with no change to what it computes:
whether a call is memoized in a map or in the database is the caller's
choice, not the function's.

### Who owns each fact

| Fact | Decided in | Read through | Never |
|---|---|---|---|
| A name's meaning, a signature, an impl, a struct's fields | decls | `Signatures`, `Scope`, `Items` views | rederived by check, link or a backend |
| A domain written in a signature or declared at the top level (`domain C`, a struct's domain parameter) | decls, `domain(DomId)` | link's domain table | copied from check |
| A domain a body makes (`fresh_doms`, a counted domain inside a fn) | the body, as `Stmt::Domain` | link, when it instantiates that body | a side table beside the fns |
| A binding's slot, name, `var`, temporary | lowered IR (`Func.locals`, `names`, `vars`, `temps`; the top-level body's for globals) | own, link, backends | `Typed.globals` copied by lower |
| A body's types and locals | check, `body(BodyKey)` | lower | read by link |
| What a body puts in a set (a lambda into a set parameter, a call passing a set on) | check, as symbolic set terms in the body's answer | lower writes them into IR; link closes them | settled by check over the program |
| Which instances exist, and each set's members | link | own, backends | check, lower |
| The checked copy of a body at concrete types | check, `instance(BodyKey, targs)` | link, which asks | found by check on its own |
| Copy, lend, move, drop | own, per instance | backends | check (`TK::Owned`), lower, before link |
| Which diagnostics a run shows | the reporter (facade), from each group's answers | the tool | check branching on "program or std" |

### The types that cross

```rust
// cpl-next-check
struct BodyKey { item: ItemId, ctx: Option<CtxCopy> }   // a fn, or one of its context copies

struct BodyAnswer {                // body(BodyKey): pure fn of the views below
    typed: TypedFn,                // tree, locals, ret
    lambdas: Vec<(LambdaId, LambdaInfo)>,   // ids are places among this body's own
    domains: Vec<(DomId, DomMade)>,         // domains this body makes
    sets: SetTerms,                // what this body adds, symbolic (below)
    reaches: Vec<Demand>,          // per-instance fns and context copies it calls
    msgs: Vec<Msg>,                // its own diagnostics
    deferred: Vec<Msg>,            // said only if an instance of it runs
}
struct InstanceAnswer { copy: Option<u32>, typed: Option<TypedFn>,
                        lambdas: Vec<(LambdaId, LambdaInfo)>, msgs: Vec<Msg> }

// What a body reads from outside itself: views and other answers, by key. Nothing else.
trait BodyInputs {
    fn signatures(&self) -> &dyn Signatures;     // decls
    fn scope(&self) -> &dyn Scope;
    fn global(&self, g: GlobalId) -> &GlobalSig; // a top-level binding's type, by its item
    fn domain(&self, d: DomId) -> &DomSig;
    fn ret(&self, f: FnId) -> Ty;                // a callee's `_` result: its body(…).typed.ret
    fn const_value(&self, c: SourceId) -> Value; // consts.md
}

// Symbolic set terms. A body says what it adds in terms of its own lambdas, its set
// parameters and its callees' result slots. No term is settled in check.
enum SetTerm { Lambda(LambdaId), Param(usize), Callee(AddedId, usize), Global(GlobalId, usize) }
struct SetTerms {
    params: Vec<(usize, Vec<SetTerm>)>,           // what flows into my k-th set parameter
    globals: Vec<((GlobalId, usize), Vec<SetTerm>)>,
    calls: Vec<(AddedId, FnRef, usize)>,          // the call each AddedAt names
}

// cpl-next-lower: per answer, no program-wide input
fn lower(item: &ItemIn, answer: &BodyAnswer | &InstanceAnswer) -> Lowered
struct Lowered { func: Func<Ty> }                  // body incl. Stmt::Domain, binding rows, set terms

// cpl-next-link: what it reads. Every field is decls, lowered IR, or a callback it drives.
struct Inputs<'a> {
    decls: &'a dyn LinkViews,                      // items, names, marks, struct layout, domain(DomId)
    generic: &'a dyn Fn(&FuncKey) -> Arc<Lowered>, // lower(body(key))
    instance: &'a mut dyn FnMut(&InstDemand) -> Option<Arc<Lowered>>, // lower(instance(..))
}
fn link(v: Inputs, roots: &Roots) -> Program

// cpl-next-own: after link only
fn own(d: &dyn Signatures, p: &mut Program) -> Owned

// cpl-next: one driver for every build, constants included
fn build(snap: &Snapshot, roots: Roots, want: Want) -> Result<Built, Diagnostics>
```

The names are the intent. The exact field lists come from the code, and
a change that needs a field not listed here says why in its commit.

## Invariants

Each says how it is checked. "Tested" means a test or a ratchet fails
when it breaks. "Judged" means a reviewer decides, from the code and
this doc, the way the audits do.

| # | Invariant | Checked |
|---|---|---|
| S1 | A body's answer depends only on its key and `BodyInputs`. Answered alone in a fresh database, it equals its answer from a whole build | Tested: `a_body_answered_alone_is_what_the_build_has`, over every body of the corpus subset and std |
| S2 | The same holds for `instance(BodyKey, targs)`: no `Instances` holds a finished program, a `Seed` or a copy of another body's state | Tested: the instance version of S1; `next_retained_check_state` 0 (counts structs in check holding a whole-program table past a body) |
| S3 | Lower is a pure fn of one answer and its `ItemIn`. `ItemIn` holds only what that body names (its globals by id, its own lambdas) | Tested: each-copy-alone == `lower()`; `next_whole_program_inputs` counted by structure (a slice, map or closure over a whole table), not type names |
| S4 | Link reads nothing check decided except through lowered IR: no checker type, no `Msg`, no settled set, no instance list | Tested: `link_reads_check` 0 (type graph from `Inputs`); `next_lower_relay_fields` 0 (source flow into link's inputs) |
| S5 | Link alone decides which instances exist and closes every set, with no round count | Tested: `next_iteration_caps` 0, `next_check_set_facts` 0; a growth case is E0319 with its chain |
| S6 | Ownership runs once, on instances, and decides every copy | Tested: `next_own_before_sites` 0, `next_check_owned_decisions` 0, `next_ownership_outside_own` 0 |
| S7 | One driver builds everything that runs, constants included | Tested: `next_const_evaluators` 1 (the driver), and a test that a constant and a program built from the same source get the same struct layout |
| S8 | No layer asks whether a module is the program or std. Groups are checked whole; the reporter picks what to show | Tested: `next_library_gates` 0; a library checked alone equals it checked under each importer, byte for byte |
| S9 | Every case's verdict is the same or better, on all three runners, and deterministic | Tested: a fresh full run against the start of the phase; the 20-run determinism test |
| S10 | A reader of this doc can say which layer owns each fact, and finds no fact owned twice in the code | Judged: the blind audit, asked this question directly |

## The changes

Each is one landing or a short series, each with its own compare. A
change deletes what it replaces in the same landing (`building.md` rule
12). The order is fixed by what each reads.

### 1. Answers from inputs, not from a finished program (W2)

`answer` builds a fresh `Cx` from `BodyInputs` for one key. What the
seed copies today becomes a keyed read:

| Seed field today | Becomes |
|---|---|
| globals, named-global ids, top slots | `global(GlobalId)`, from the top-level item's answer |
| domains, dom_rows | `domain(DomId)` |
| found_ret, done fns | `ret(FnId)` (a cycle reads the declared result) |
| consts | `const_value(SourceId)` |
| param_adds | not read: sets are symbolic terms (change 4) |
| lambdas, ids, errors, reported | the answer's own, by place among this body's |

```rust
impl Instances<'_> {
    fn answer(&mut self, k: &BodyKey, targs: &[Ty], by: Option<&InstId>, at: SourceId) -> &InstanceAnswer {
        let id = (k.clone(), targs.to_vec());
        if !self.answers.contains_key(&id) {
            if let Some(chain) = self.growth(&id, by) { return self.store(id, InstanceAnswer::grew(chain, at)); } // E0319
            let mut cx = Cx::for_body(self.inputs, k);        // fresh, nothing carried over
            self.store(id.clone(), cx.check_instance(k, targs, at));
        }
        &self.answers[&id]
    }
}
```

Delete: `Seed`, `Instances.cx`, `Cx`'s fields that only a whole check
fills. Test: S1 and S2.

### 2. Link asks for instances; the old walk goes (W1)

```rust
// cpl-next-link
let mut queue: VecDeque<InstKey> = roots.into();
while let Some(key) = queue.pop_front() {
    if !self.interned(&key) { continue; }
    let body = match self.needs_instance(&key) {            // the fn walks a type's fields
        false => (v.generic)(&key.func),
        true => match (v.instance)(&InstDemand { key: &key, by: self.demander(&key), at: self.site(&key) }) {
            Some(l) => l,
            None => continue,                                // its error is in the answer
        },
    };
    let inst = self.instantiate(&body, &key);                 // pushes each callee's InstKey
    self.insts.push(inst);
}
```

Context copies are instances too: a call of a trait fn's `k`-th context
copy demands `(k, impl fn)` through the same callback, so `ctx_impls`
goes. Delete: `Cx::instances`, `Walk`, `reaching`, `explore`,
`instance_of`, `top_calls`, `edges`, `ids.insts`, `Func.instances`,
`Generic.ctx_impls`, the fixpoint loop's call. Test: the 170-case
context/uses/fields compare, an E0319 chain case, and the full compare.

### 3. Domains and bindings are IR (W3)

A domain written in a signature or at the top level is a declaration:
link reads `domain(DomId)` from decls. A domain a body makes is a
statement in that body:

```rust
enum Stmt<T> { …, Domain { id: DomId, len: Expr<T>, lo: Expr<T>, counted: bool } }
```

Its size and start are ordinary locals of that body, or bindings of the
top-level body for a top domain, set by the statements before it. Link
builds its table from the declarations its instances name and the
`Stmt::Domain`s of the bodies it instantiates. A top-level binding's
row is the top-level body's local, as a fn's local is:
`names`/`temps`/`vars`. Delete: `TStmt::Domain` collection in lower,
`Generic.domains`, `Generic.globals[..].row` from `Typed.globals`,
`t.dom_rows` in link's inputs. Test: program-local domains, a struct's
domain parameter, `domain C` results, counted domains, top `var` and
cell rows, each on three runners.

### 4. Sets are closed by link (W4)

Check types each body's sets alone and answers `SetTerms`. Lower writes
them on the `Func` (`Func.sets`), in the body's own terms. Link solves
them over the instances it made:

```rust
// slots: (InstId, set slot) and (GlobalId, k). Members: lambda instances.
let mut members: HashMap<Slot, BTreeSet<LambdaInst>> = HashMap::new();
let mut readers: HashMap<Slot, Vec<Slot>> = HashMap::new();
let mut stale: VecDeque<Slot> = every_slot_with_terms(&insts);
while let Some(s) = stale.pop_front() {
    let now = eval(&terms[&s], &members);       // Lambda -> itself at s's instance; Param/Callee -> read
    if now != members[&s] {                     // only grows
        members.insert(s, now);
        stale.extend(readers[&s].iter().cloned());
    }
}
```

It ends because every member is a lambda instance link already made, of
which there are finitely many, and a slot only grows. A set that would
hold a closure keyed by itself is the closed-list error when first met
(contract 5). Delete: check's set fixpoint, `param_adds`, `call_adds`,
`global_adds`, the `live` pass, `Generic.adds`, `Summaries` in link's
inputs. Test: the set cases of core-04 and core-09, a set reaching
itself, and the full compare.

### 5. Ownership once, after link (W5, W6)

```rust
let prog = link(inputs, &roots);   // instances keyed on unmarked types
let owned = own(&d, &mut prog);    // per instance:
//  - an instance used under two lend modes is split by mode (own never makes a type instance)
//  - @cache and R05.6.3 checked per instance, each said once at the decl's site
//  - every read: scalar copied; heap lent or moved at its last read;
//    copied (and listed by explain) only if a later write in the same statement changes its place
```

Generic-IR verification moves into lower's verify. The checker's three
copy decisions become plain reads into a compiler-made local
(`Func.temps`, which already marks them; no `$filled` name). Delete:
`own::before`, `Before`, `lent::mark` on generic IR, `TK::Owned` and
lower's arm for it. Fix first: a part read out of a fresh temporary
moves out, while a range or slice of one stays a view (R07.5.10). Test:
a generic fn at two lend modes, one diagnostic per decl, a `var`
parameter never gets a moved rvalue, the std.poly cases, and the dsu
bench's C++ builds.

### 6. One driver (W7)

```rust
pub(crate) fn build(units: &Units, roots: Roots, want: Want) -> Result<Built, Diagnostics> {
    let prog = link(units.link_inputs(), &roots);
    let owned = own(units.decls(), &mut prog);
    canonical_and_optimized(prog, owned, want)
}
// a program:  build(&units, Roots::entry(main), want)
// a constant: build(&units, Roots::value(c), Want::value())
```

Delete: `back`'s and `consts.rs`'s own sequences. Test: S7.

### 7. Groups, not program-or-std (W8)

```rust
struct GroupKey { root: Option<FileId>, c: CrateId }       // std: root None
fn group_bodies(db, k: GroupKey) -> Arc<GroupAnswer>;      // every body of the group, cached
fn group_decls(db, k: GroupKey) -> Arc<GroupDecls>;        // built once per group; module places stable across loads
// build of P:       report(group of P) + report(each group P reaches, bodies P reaches)
// check <lib>/editor: report(the whole group)
```

The prelude rule (R11.3.1) is an entry rule, counted in
`next_entry_rules`, not a gate. A diagnostic the old filter dropped
because it had no module gets its item's span. Delete: `of_program` in
collect, check and the facade, `in_program`, `ours`, `quiet`. Test: S8,
std alone vs whole, a build reaching an untyped library body.

### 8. One impl search, ordinary ranges, no cap (W9 to W11)

- Operators search impls the one way. A written head outranks a blanket
  impl (R08.1.2); two at the same rank are E0202. Delete
  `op_struct_meets` and the checker's `has_impl`.
- `for i in a..b` is `Discrete.span` and `Range.each` in std, stepping
  with `wrapping_add` under the constructor's reachability assertion.
  Delete `range_of`, `range_literal` and the `Int` loop. The C++ hot
  loop stays within 5% of before.
- Growth through a trait call follows the call to the impl it picks
  (R08.2.10), so a chain that grows through a trait is E0319 like any
  other. Then `LIMIT` goes.

## Order

```text
1 answers from inputs ─▶ 2 link asks ─▶ 3 domains, bindings ─▶ 4 sets in link ─▶ 8c no cap
                                     └─▶ 5 own once ─▶ 6 one driver
7 groups, 8a impls, 8b ranges: independent of 1 to 6
```

Changes 1, 2 and 4 touch `cpl-next-check`'s core. They go in this order
because 2 needs answers with no carried state, and 4 needs link to know
every instance.

## Done when

| Criterion | Target | How |
|---|---|---|
| Counters | `next_per_instance_checks`, `next_retained_check_state`, `next_lower_relay_fields`, `next_link_typed_fields`, `next_check_relay_sites`, `next_check_set_facts`, `next_own_before_sites`, `next_check_owned_decisions`, `next_library_gates`, `next_iteration_caps` all 0; `next_whole_program_inputs` (structural) 0 outside the facade's and the database's own loops | Tested, `scripts/debt-ratchet.py` |
| Answers stand alone | S1, S2, S3 hold over std and the corpus subset | Tested |
| Behaviour | No case worse on any runner than at the start of the phase; determinism test passes | Tested, fresh full run |
| Deleted | Every "Delete" line above is gone, by grep, with no renamed stand-in | Judged in review, with the grep in the commit body |
| Docs | Contracts 3, 4 and 5 and `incremental.md` say what this doc says; this doc's "What is wrong today" is empty and deleted | Judged |
| Lasts | The blind audit finds no fact owned by two layers and no whole-program state behind a per-item name | Judged |

## What would make us change this later

These are the risks to a year-long structure. Each has an answer here or
is an open question below.

- **Incremental reuse after link.** `owned`, `optimized`, `bytecode` and
  `cpp_fn` are cached per instance (`incremental.md`, "After link").
  This doc keeps instance identity link's, so those keys don't change.
- **Parallel checking.** S1 makes every body independent, so the
  database can check them on many threads with no change here.
- **The playground and the editor.** They read the same answers through
  the facade. Nothing here depends on a whole build existing.
- **Events and the debugger.** Events are placed on instance IR by link
  (contract 8), after this structure, and need nothing from check.

## Open, for review

1. Should `instance(BodyKey, targs)` be a database query in Phase 1, or
   a memo map in link's driver until the facade's build reads the
   database? The function is the same either way. The question is
   whether a second cache shape is debt.
2. `SetTerm` as written covers params, globals and calls. Does any set
   case need a term this misses (a set inside a struct field, a set
   passed through a context)?
3. Own splitting an instance by lend mode: should link key instances on
   lend mode instead, so own never splits? That needs lend modes before
   ownership, which W5 deletes.
4. Is any fact in "Who owns each fact" owned by the wrong layer?
