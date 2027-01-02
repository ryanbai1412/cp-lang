# RFC 0005 at the code level

Draft for Ryan, 2027-01-01. Companion to
`handbook/rfcs/0005-ownership-decided-once.md`. It says what changes in each
crate, which types carry the decision, what gets deleted and in what order.

**Status.** Revised 2027-01-02 after reading every file of `cpl-own`
(33 files, 8,841 lines) and `cpl-check` (111 files, 36,761 lines). The
findings are in `tech-debt.md`; this file is the design they lead to. Three
things changed from the first draft: the checker's typed tree is part of
the design (section 4), the single analysis is built on the loan walk
(section 5), and removing lend marks from types is its own last step.

## 1. How much code this touches

Uses of the four IR reads this design replaces (`EK::Copy`, `Move`, `Lent`,
`Pass`), counted with `rg`:

| Crate | Lines | Uses | Role | Expected change |
|---|---:|---:|---|---|
| `cpl-ir` | 6,993 | 51 | defines the IR, verifier, census | new read forms, two verifier rules |
| `cpl-check` | 36,761 | n/a | typed tree | place or value on each expression; three argument modes; one hold helper |
| `cpl-lower` | 3,326 | 32 | syntax tree to generic IR | emit `Use` instead of `Copy` for storage reads |
| `cpl-own` | 8,841 | 160 | check, mark, lower | the centre of the work; net deletion |
| `cpl-link` | 5,238 | 28 | specialization | carry resolved reads; drop lent instance keys |
| `cpl-opt` | 7,535 | 192 | optimizer | mechanical renames first; recovery passes audited last |
| `cpl-cpp` | 5,029 | 13 | C++ emitter | one arm per read form; `cpl_clone` only for a clone call |
| `cpl-engine` | 5,627 | 9 | fast engine | same |
| `cpl-interp` | 2,048 | 4 | reference interpreter | same |
| `cpl-driver` | 26,768 | 0 | queries | one query's value type changes |

So about 490 use sites in nine crates. Most are match arms that gain or
rename a case. The design work is in `cpl-own`; the rest is mechanical and
the compiler's exhaustive matches find every site.

## 2. The IR (`cpl-ir/src/ir.rs`)

Today:

```rust
enum EK<T> {
    Copy(Place<T>),          // bits or a deep copy, depending on the type
    Move(Place<T>),          // ownership only
    Pass(Place<T>, bool, Site), // before ownership only: "decide later"
    Lent(Place<T>),          // a pointer to the caller's value
    ..
}
struct Func<T> { lent: Vec<bool>, views: Vec<bool>, drops: Vec<usize>, .. }
```

`Copy` means two different things, `Pass` means "undecided", and `Func::lent`
is one flag per local for the whole body.

Target:

```rust
enum EK<T> {
    /// Before the ownership check only: a read of a place, not yet decided.
    Use(Place<T>, Site),
    /// The bits of a plain value. The verifier rejects it at a storage type.
    Copy(Place<T>),
    /// A read lend: the reader looks at the value where it lives.
    View(Place<T>),
    /// A mut lend: the reader may write it there.
    Lend(Place<T>),
    /// The value leaves the place, which is empty until assigned.
    Move(Place<T>),
    ..
}
```

- `Use` replaces both today's pre-ownership `Copy` of a storage type and
  `Pass`. One undecided form instead of two.
- `View` replaces `Lent` and the "copy into a lent local" convention that
  `Func::lent` encodes.
- A deep copy has no node. It is a call to `Clone.clone`, which already
  exists in the IR for written clones.
- `Arg::View` and `Arg::Lend` already exist for call arguments and stay.

Per-local storage class replaces the `lent: Vec<bool>` flag:

```rust
enum Holds { Owned, Lent, Mixed }   // Mixed carries the hidden ownership flag
struct Func<T> { holds: Vec<Holds>, .. }
```

## 3. The stage contract (`cpl-ir/src/verify.rs`)

The verifier already has stages (`Generic`, `Instances`, `Raw`,
`Canonical`, `Optimized`) and a `rules!` table where each rule needs a
fixture that breaks it. Two rules are added:

| Rule | From stage | Forbids |
|---|---|---|
| `read-undecided` | after the ownership check | any `Use` |
| `copy-of-storage` | after the ownership check | `Copy` whose type holds storage |

and one later (RFC step 5): `owned-once`, every owned value moved or
released exactly once on each path.

The census (`cpl-ir/src/census`) stops needing to guess which copies are
"made": with no deep-copy node, "compiler-made copies" is by construction
the count of `copy-of-storage` violations, and the metric becomes a rule.

## 4. The checker's typed tree (`cpl-check/src/lib.rs`)

The typed tree is where 29 copy sites start (`tech-debt.md` D1, D2). Two
additions fix the cause.

**Arguments carry the declared mode.** A mutable argument must be
a place. A value argument may be a read or an ownership transfer.

```rust
enum TArg {
    Value(ByValue, TExpr),
    Mut(TExpr),
}
enum ByValue { Read, Own }
```

The checker finishes arguments together in parameter order, once the
receiver, defaults and any substitutions are known. Written calls and
generated calls (marked functions, trait dispatch, memo wrappers and
derived methods) share this step. Generic IR keeps the mode with the
operand. A viewable place can still be given to an owning parameter.
Link consumes the expression after the ownership check.

**A hold evaluates an expression once.** A storage query can identify
the root without proving it safe to evaluate a projection twice.

```rust
/// Binds `e` to a temporary so it is evaluated once, and returns a read
/// of it. The temporary owns `e` when `e` is a fresh value and lends it
/// when `e` is a place; ownership decides, not the caller.
fn hold(&mut self, role: &str, e: TExpr, out: &mut Vec<TStmt>) -> TExpr
```

The checker stops deciding. `TStmt::Let(tmp, place)` means what `let x =
place` means in `bindings.md`: a read lend, which ownership may turn into
a move when the source is finished. `TK::Owned` is deleted; the stores
that use it (`a[i] = b[j]`, swaps) become a hold followed by a store, and
the hold is a move or a lend by the same rule.

The checker shares projection and storage-root queries for diagnostics
and mutable arguments. A read of an indexed item gets its loan from
the indexing operation. See `steps/P2.md` for the query boundaries.

Lowering then has one rule: a `Let` of a place, a `Read` argument, and a
projection of a held temporary all lower to `Use`.

The receiver is checked once. `member.rs` finds the member from the
receiver's type, then builds the receiver argument in the member's mode.
The trial that checks it as a read and again as a lend goes, and with it
the mode flags compared by source position.

## 5. `cpl-own`: one pass that decides

Today `check::body` runs three analyses and returns messages:

```rust
pub(crate) fn body(b: &Bodies, i: usize) -> Vec<Msg> {
    let mut w = moves::Moves::new(b, i);  w.run();   // use after move
    let mut k = keep::Keep::new(b, i);    k.run();   // loans and writes
    w.errors + k.errors + conflicts(b, i)
}
```

`Moves` and `Keep` each walk the body with their own flow state and their
own idea of which locals are lent (`Moves::lent`, `Func::is_lent`,
`Keep::relent`). They must agree and nothing makes them.

Target:

```rust
pub struct Checked {
    pub errors: Vec<Msg>,
    pub body: Func<Ty>,        // every Use resolved; holds filled in
}
pub(crate) fn body(b: &Bodies, i: usize) -> Checked
```

Inside, one module owns the state both analyses read:

| New module | Replaces | Content |
|---|---|---|
| `check/kinds.rs` | `Moves::lent`, `Keep::relent`, `lend/bindings.rs` (prototype), `lent_place`, `lends_value` | For each variable at each point: `Plain`, `Owned`, `Lent { access, sources }`, joined at branches, iterated to a fixpoint at loops. Implements the R05.3.6 table and the "owner finished" rule. |
| `check/resolve.rs` | `pointers.rs` view inference, `lower.rs::mark_moves`, the prototype's `Transfers` | Rewrites each `Use` to `View`, `Lend`, `Move` or `Copy` from the kinds, in the same walk that computed them. |
| `check/moves.rs`, `check/keep.rs` | themselves, smaller | Keep only their error checks (E0608; E0602, E0403, R8), reading kinds. |

Confirmed by the read: the loan walk (`keep.rs`) has the complete model
(`Src`, `Loan { sources, places }`, `Life`, and writes checked lazily at
the next use of the lend). `kinds` is that `Flow` with one change: the
separate `relent` set and `Moves::lent` become one kind per variable,
`Owned | Lent(Loan) | Mixed`, and the move walk's moved-paths and its
branch and loop joins are folded in. There is then one walker and one
join, where today there are three walks with three join disciplines.

Two things the first draft missed:

- **Moves out of a part.** `Move(Place::Field(..))` and
  `Move(Place::Payload(..))` are needed for every take-apart site in the
  checker. The moved state is a set of paths (the move walk has this), and
  release placement frees the remaining parts.
- **Liveness on the generic body.** "A lend whose owner is finished
  becomes the owner" needs last-use facts per path. `ir::Last` is
  stage-generic and is extended to field paths. It replaces four separate
  last-use derivations (`lend.rs move_in`, the move walk, `mark_moves`,
  `move_exchange`).

A shared IR visitor comes first. The crate has about 20 hand-written
walks, and every step here would otherwise edit each of them.

What `lower_one` keeps, per instance:

- dropping ownership operations at types that turned out plain;
- pointer slots for views stored in structs (layout);
- placing releases from the moved-state the check recorded;
- the ownership flag for `Mixed` locals and results. For a result, each
  return supplies its own decision. Compile-time guards can leave only
  one kind. If both remain, the caller must receive the discriminator
  and propagate it on forwarding (research/R1.md).

What it loses: every decision about whether a read is a view or a move.
Its signature drops the `lends: bool` parameter and the callee lookups that
exist to re-derive those.

## 6. `cpl-lower`, `cpl-link`, driver queries

- **`cpl-lower`** emits `Use(place, site)` wherever it emits `Copy` of a
  type that may hold storage (a type parameter counts), and for what is now
  `Pass`. Plain reads stay `Copy`.
- **Driver.** `OwnGroup` (per item) returns `Checked` bodies as well as
  errors. Link reads bodies from it instead of from lowering directly. Errors
  and bodies stay separate queries, so an edit that changes only an error
  message still reruns no reader (decision 808's property).
- **`cpl-link`** specializes resolved bodies. Where a type argument makes a
  read plain, `View`, `Move` and a clone call become `Copy`. Link keys some instances by lent shape (`FuncKey::Lent`, `FnRef.lent`,
  hidden struct layout arguments), about 1,600 lines in `lend.rs` and its
  submodules. During the migration link keeps that key and carries resolved
  reads through it. At P7 the representation moves beside the semantic
  type and the new summaries replace marking (research/R2.md).

## 7. Backends

Each backend maps the read forms one to one:

| IR | C++ | Engine / interpreter |
|---|---|---|
| `Copy` | the expression | copy the cell |
| `View` | a handle to the place (no ownership) | peek |
| `Lend` | a reference to the place | peek, writable |
| `Move` | `cpl_take` | peek (storage is shared) |
| clone call | `cpl_clone` | deep copy |

In `cpl-cpp/src/lib.rs` the arm `EK::Copy(p) if self.stores(&e.ty) =>
cpl_clone(..)` is deleted. That arm is the reason a missed decision becomes
a silent deep copy today. After this, a missed decision is a verifier
failure.

## 8. Steps, in order

Each step is one or a few commits, each green on its own. The order and
the gates are those of `tech-debt.md`.

| Step | Crates | Change | Behaviour | Gate |
|---|---|---|---|---|
| P0 | `cpl-ir` census | each compiler-made copy names the checker site or lowering rule that produced it | none | attribution table for the corpus |
| P1 | `cpl-own`, `cpl-check` | shared IR visitor; mutable typed-tree visitor | none | byte-identical C++ on the 224 workloads |
| P2 | checker through generic IR and ownership | three argument modes, shared holds and storage queries | none | byte-identical C++ |
| P3 | `cpl-check`, `cpl-own` | a hold of a place lends; `x?`, tag reads and `match a[i]` use the place; part reads of locals lend (R05.3.5) | stricter errors, fewer copies | 0 new corpus rejects; hoist sites at 0 |
| P4 | `cpl-own` | `kinds` replaces the three walks' own state; no shadow run in the compiler | none | builds before and after give the same diagnostics and the same ownership decision log on 869 ports and the conformance cases |
| P5 | `cpl-ir`, `cpl-own`, `cpl-link`, backends | `Use`, `View`, `Lend`, `Holds`, moves of parts; the check returns resolved bodies | fewer copies | rebuild sites at 0; sanitizers; three backends agree |
| P6 | `cpl-own`, `cpl-cpp` | lowering consumes decisions; `Mixed` flag; recovery code and the `cpl_clone` arm deleted; verifier rules blocking | a hidden copy fails CI | compiler-made copies = 0 |
| P7 | `cpl-own`, `cpl-link`, `cpl-ty` | lend marks leave types and link keys | none | instance count and compile time not higher |
| P8 | `cpl-opt` | delete recovery passes that no longer fire | none | each pass at 0 hits before deletion |

The language changes from `bindings.md` (payload lend, move when the
owner is finished, `match mut`) land with P5, with their conformance
cases, since P5 is the first point where a payload can move.

P4 is the safety net: the new analysis must reproduce today's answers
before anything trusts it. The comparison is between two builds, so main
never holds two checkers. P1 and P2 are the other one: the wide
mechanical changes are proven to change no output.

## 9. Risks at the code level

| Risk | How it shows | Response |
|---|---|---|
| `kinds` cannot reproduce the three walks | P4's before-and-after diff is not empty | each mismatch is a bug in one walk (fix, add a case) or a rule the walks disagree on (decide, record) |
| A checker hold that lends outlives its source | sanitizer failure, or a new E0602 on generated code | the hold's extent is the statement; ownership checks generated lets like written ones, so it is an error, not a miscompile |
| The three-mode `TArg` changes lowering output | C++ differs in P2 | the byte-identical gate catches it before landing |
| Lent instance keys are hard to remove from link | P7 stalls | nothing before P7 depends on it; copies are already at 0 |
| A generic decision is wrong for some instance | verifier or sanitizer failure after link | the construct's rule is unsound; stop and redesign that construct |
| Compile time grows from the extra analysis | bench-check regression | one walk replaces three; measure at P4 and P6 |
