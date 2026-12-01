# 05. Middle end: lower, link, own, opt

## 5.1 Lower (`cpl-next-lower`)

A pure translation of one answer into generic IR.

```rust
pub trait LowerInputs {
    fn signature(&self, i: &ItemId) -> Arc<Signature>;
    fn answer(&self, k: &AnswerKey) -> Arc<BodyAnswer>;
}
pub struct Lowered { key: AnswerKey, funcs: Vec<Func<Generic>> }  // the unit's fn + its lambdas, sorted by FuncKey
pub fn lower(i: &dyn LowerInputs, k: &AnswerKey) -> Lowered;
```

Rules: no diagnostics (a case lowering cannot handle is the checker's
`Unbuilt`, decided there); no name lookup; no type inference (every type is
copied from `TExpr::ty`); no reading of other answers except the unit's own
(a lambda's body is in its owner's answer). `Lowered` contains only IR: no
checker types cross into link (W3/W4 relay fields are deleted).

## 5.2 Link (`cpl-next-link`)

Owns: which instances exist, what every fn-value set holds, global
initialization order, and the generic-growth error.

```rust
pub trait LinkInputs {
    fn lowered(&self, k: &AnswerKey) -> Arc<Lowered>;
    fn per_instance(&self, i: &ItemId) -> bool;
    fn impl_choice(&self, tr: TraitId, tys: &[CTy]) -> Result<ImplRef, NoImpl>;
    fn method_item(&self, imp: &ImplRef, method: Sym) -> ItemId;
    fn layout_of(&self, t: &CTy) -> Shape;                 // structural info about concrete types
}
pub struct Roots { entry: FuncKey, also: Vec<FuncKey> }   // from Entry + roles(test/alt/check/interactor)
pub struct Linked {
    insts: Vec<Inst>,                 // sorted by InstKey; InstId = index in this vec
    sets: Vec<FnSet>,                 // closed fn-value sets, each a sorted Vec<InstId>
    globals: Vec<GlobalInit>,         // consts/statics in dependency order
    layouts: Layouts,
    errors: Vec<Msg>,                 // only GrowthChain and NoImpl-at-instance (which the checker proves impossible for bounded generics)
}
pub struct Inst { key: InstKey, func: Func<Concrete> }
pub fn link(i: &dyn LinkInputs, roots: &Roots) -> Linked;
```

Algorithm (fixed so it is the same in every implementation):

1. Worklist of `InstKey`s, seeded with roots. Popping a key: fetch its
   generic `Func` (`lowered(Body(item))` or, for `per_instance` items,
   `lowered(Instance(item, targs))`), substitute targs, resolve each
   `Target::Func` with generic args to a concrete `InstKey` (trait methods
   through `impl_choice`), push new keys.
2. Fn-value sets: each `SetRef::Open(site)` gets the set of `InstKey`s
   whose fn values flow to the site; flows are computed by a monotone
   fixpoint over the linked instances (union only), so the result does not
   depend on order.
3. Growth: if a key's targs contain a type strictly larger than a type in
   an ancestor key of the same item along the discovery chain (polymorphic
   recursion), stop and report `GrowthChain(Vec<InstKey>)`. There is no
   numeric cap.
4. Sort instances by `InstKey` and renumber. Output does not depend on the
   worklist order.

Link never rejects a program the checker accepted except for `GrowthChain`.

## 5.3 Own (`cpl-next-own`)

Runs once, after link, over concrete IR (S6). Decides every `Mode` and
inserts every `Drop`.

```rust
pub trait OwnInputs { fn lends(&self, i: &ItemId) -> Arc<LendSummary>; }
pub struct Owned { program: Linked /* with modes + drops */, msgs: Vec<Msg>, bounds: Vec<Bound> }
pub fn own(i: &dyn OwnInputs, p: Linked) -> Owned;
```

Ownership diagnostics (use after move, lend outlives owner) are user errors
and are reported here with `SourceId`s; the driver attaches them to the
file's diagnostics on the program path (not the typing path). Rule: a
program own rejects is one the spec says is ill-formed; `own` never
"fixes" by inserting copies the spec doesn't define.

## 5.4 Opt (`cpl-next-opt`)

```rust
pub struct Canonical { program: Owned, events: EventTable }  // required rewrites done
pub struct Optimized { program: Canonical, facts: Facts, removed: Vec<Removed>, shared: Vec<Shared> }
pub fn canonical(o: Owned, b: &BuildSettings) -> Canonical;
pub fn optimize(c: Canonical, b: &BuildSettings) -> Optimized;
pub struct Pass { name: &'static str, stage: Required | Optional, run: fn(&mut Program, &PassCx) }
pub static PASSES: &[Pass] = &[...];      // the one ordered list; tests can run any prefix
```

- **Required (canonical):** region inlining/fusion, fn-value calls as
  switches over closed sets, check placement for the build's check level,
  width selection, event points when `build.events`.
- **Optional (optimized):** fact propagation (`facts.rs`), check removal
  only with `Proved` facts (each removal recorded in `Removed { check, by }`),
  inlining, identical-instance merging, layout sharing.
- Same meaning: for every input, raw/canonical/optimized give the same
  output bytes, the same events and the same first failing check
  (`engine-agreement` suite).

### Facts for `explain` (J8)

```rust
pub struct Fact { at: SourceId, what: FactKind, strength: Proved | Estimated | Unknown, from: Vec<FactId> }
pub enum FactKind { LoopBound(Expr), MaxLen(Expr), Width(u8), Copies(u64), Allocation, CheckRemoved(CheckKind) }
```

`explain` (07) reads `Optimized::facts`. A heuristic is never `Proved`.

## 5.5 Constants and builds: one driver (S7)

There is one build path: `BuildKey -> linked -> owned -> canonical ->
optimized`. A const is a build whose entry is `Entry::Const(ItemId)`; the
driver's `const_value` query runs `interp::run(&canonical(key))` and
decodes the result. Program-vs-library is never consulted: the entry's
roots decide what runs (S8).
