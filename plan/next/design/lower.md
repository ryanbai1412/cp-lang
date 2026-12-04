# Design: the lower crate's shape (cpl-lower)

Status: revision 2, 2026-12-04. Owner: the lead session. Implementers build exactly this; a change
to it is an edit to this doc first, reviewed like the original. Companion: `link.md` (shares
the `refactor.same-ir` tool, section 7.1 there and here).

## 0. Changes from revision 1 (8466d588d)

Three independent reviews (correctness against the code, durability/simplicity/proof, broken-code
requirements) approved the frame swap with changes:

- **The state split was wrong.** A lambda keeps `key`, `in_main`, `made`, `off`, `kept`; a test
  case keeps `remap`, `by_addr`, `ret`. Rev 2 splits by what the code does: a `Frame` that is
  always fresh, a lexical `Scope` saved by `Lw::scoped`, per-body facts in `Body`, the lift stack
  in `Lift` (5.2).
- **A real bug found:** a test case never swaps `remap`, so region variables of a case body leak
  into `main`'s names/vars/temps through a `HashMap` (hash order). New commit L0b fixes it on its
  own, with its IR difference listed, so L1 stays at 0 differences.
- **Family fns take decoded operands, not `&TExpr`**, so the checker redesign (check.md 4: a
  `TypedBody` of node maps) rewrites only `expr.rs`, `stmt.rs` and `place.rs` (5.1).
- **`same-ir` compares every lowering answer in full** (`{:#?}`), including rejected programs,
  std bodies and the recovery mutants. Rev 1's query printed only names (7.1).
- **Broken code gets real mechanisms:** every refusal gets its source place (L6), fallback
  values are typed (L7), refusals caused by a check error are dropped (L8), trap sites are
  pinned by cases (7.3).
- Smaller: `sites.rs` folded into `frame.rs`; `build.rs` renamed `structs.rs`; `dom_ops.rs`
  renamed `positions.rs`; `TStmt::Region` gets `region.rs`; helpers placed by their one user;
  29 fields, not 30; lend sites listed in full.

## 1. What this is and why now

`cpl-lower` is contract 4: typed tree -> generic IR, with no inference, no solver and no lookup
(`src/lib.rs` crate doc). The stage boundary is right. The shape is not:

- `src/lib.rs` is 1807 lines (allowance 1825); `expr` is 510 lines, `stmt` 280, `lambda` 160,
  `lower` 100 (`arch-allow.toml`).
- One `Lw<'a>` of 29 fields mixes five kinds of state (section 4).
- Entering a lambda (`lambda`, ~1569-1735) and a test case (`TStmt::Cases`, ~1472-1505) saves and
  restores state by hand, field by field, each differently; `TK::Block` (~1075-1084) and
  `cond.rs` (~21-27, 47-61) save `kept`/`off`/`guards` by hand again. A field added and forgotten
  in one place leaks inner state outward silently. The test-case `remap` leak (L0b) is that bug,
  already live.
- Refusals carry no source place (`From<Unbuilt>` gives `at: None`, rendered at 0..0), against
  ir.md 5a and recovery.md R3.

## 2. Requirements it serves

| Requirement | Mechanism | Proof |
|---|---|---|
| Programs mean what the spec says on every backend | L1–L5 behavior-preserving; L0b, L6–L8 change only what they state | `refactor.same-ir --stage generic` (7.1) per commit; CI `cases.conformance --cxx` per tip |
| Lowering runs on every program body, broken or not (`front`, said.rs:72), and never panics | `TK::Error` arm moves unchanged; no new `unwrap`, `expect` or `[]` index on checker output; every moved index site (`infos[&id]`, `locals[l]`, `rows[g]`, `var_locals[l]`, `remap[key]`) keeps the vector it reads today, and L1's body lists each | `same-ir` over the recovery mutants (7.1); `recover.no-internal` over all mutants |
| An error-typed node traps at its own span, in every frame | `site()` reads only `Frame` and `Scope` | 7.3 trap-site cases, added in L0 |
| A refusal (`Unbuilt`) has its source place (ir.md 5a, recovery.md R3) | one `Lw::refuse(u, span)` attaches `self.scope.off.at(span)` for a node of the body being lowered, and `Lw::refuse_item(u, item)` attaches the declaration span of another item (an intrinsic's declaration); nothing else pushes to `errors`. An invariant no checked program can break is `Unbuilt::Bug(what)` through the same two entry points (with a `debug_assert!`), never a bare `Msg::internal`; one a checked program can reach is an `Unbuilt` variant naming its spec reason | L6's unit test: one body per `Unbuilt` variant lower emits, each error's `at` is the node's span; recovery mutants assert no `Stage::Lower` diagnostic spans 0..0 |
| Lowering adds no internal diagnostic on broken input (recovery.md R3) | fallback paths build a value of the node's own type (`Unset` at `ty`, as the `TK::Error` arm does) | L7; `recover.no-internal` |
| One diagnostic per cause (recovery.md R4, `diag.one-per-cause`) | a refusal at a node whose subtree holds an error-typed node is dropped: the check error already explains it | L8; `recover.cause-local` over all mutants; recovery.md R1 gains a `lower` row |
| Verifier failures are compiler bugs, not user diagnostics (ir.md 5a `CompilerBug`) | out of scope here: generic-IR verifier failures stay `Msg::internal` | recorded in `plan/next/gap.md` by L0 |
| Frame state never leaks between nested fns or into main | `Frame` built fresh and swapped whole by `nested`; `Scope` saved whole by `scoped`; fields private to `frame.rs` | the compiler (privacy); unit tests: a lambda's maker inside a lambda; main's names after a case with a region (L0b); same-ir |
| Per-item lowering stays a per-item query with early cutoff (db.md) | `lower`/`lower_copy` signatures unchanged; no state outlives one call | `incr.body-edit-local` (the `early_cutoff` test) |
| No wildcard arms on IR/AST enums (ir.md 10) | moved matches keep explicit arms; `wildcard-arms` may only fall | `cargo xtask arch` |

## 3. Order against other lanes

- **Ownership lent-facts step (ownership.md 3d):** lower names no `Ty::Lent`/`FuncKey::Lent`.
  Its lend sites: `TStmt::LendOut`; `m.lent()` -> `var_locals` (~247); `Hands::of(cell,
  fd.lends..)` (~272); `lent: Vec::new()` in four `Func` literals (one after L1's `into_func`);
  `cpl_own::lent` comments (~377, ~720); the stale `globals` comment "a lent mark added" (~39:
  lowering only reads `globals`). `Func::lent` survives 3d. Lower may land before or after it;
  the second rebases those lines.
- **Link:** independent files; `same-ir` is link.md C0.
- **Checker redesign (check.md 4):** the target `TypedBody` is node maps (`types`, `resolved`,
  `coercions`), not a `TK` tree. So family fns take decoded operands (`call(callee, args, span)`,
  `bin(op, a, b, ty, span)`, `coerce(kind, v)`), and only `expr.rs`, `stmt.rs` and `place.rs`
  match on `TK`/`TStmt`. The redesign rewrites those three dispatchers.

## 4. Current state, by evidence

What each nested construct does today with each field of `Lw` (lib.rs 29-85):

| Field | lambda | Cases | Block / If branch |
|---|---|---|---|
| `locals`, `sites`, `origins` | fresh, restored | fresh, restored | kept |
| `by_addr` | fresh, restored | inherited (empty at top) | kept |
| `remap` | fresh, restored | inherited, **not restored** (the L0b bug) | kept |
| `ret` | `info.ret`, restored | inherited (Unit) | kept |
| `key` | inherited (a lambda's maker is the enclosing fn or case) | `FuncKey::Case`, restored | kept |
| `in_main`, `made` | inherited | inherited | kept |
| `off`, `kept` | inherited, not restored (a no-op: every `Checks`/`Item` sits in a Block, checker stmt.rs ~1417, ~1464) | `off` restored, `kept` not | saved and restored |
| `guards` | inherited, read deep (~1724) | inherited | `If` on a bound pushes/truncates |
| `selves` | pushed/popped | — | — |
| `group_free` | memo, grows, never cleared | — | — |
| `fn_locals`, `tnames`, `ttemps`, `mut_locals`, `var_locals` | inherited | inherited | kept |

The rest: inputs `items`, `checked`, `infos`, `rows`, `lines`, `globals` (read only); outputs
`intrinsic_values`, `lambdas`, `errors`, `case`.

## 5. Target shape

### 5.1 Modules

```text
src/lib.rs        crate doc (contract 4, module map), pub API: lower, lower_copy, ItemIn, Lowered,
                  LowerInputs, fields; start. <= 250 lines; `lower` under 80 lines via
                  Frame::into_func.
src/frame.rs      Frame, Scope, Body, Lift, Out (5.2); Lw::nested, Lw::scoped; Frame methods
                  temp, var, bind, site, line, user, take_sites, names/vars/temps(&Body, rows),
                  into_func(self, head) -> Func<Ty>; keeps (reads Scope.kept); nowhere,
                  fresh_sites.
src/expr.rs       expr: the one match over TK. Each arm decodes its operands and calls a family
                  fn, or is a one-line mk(..): literals (Int, Float, Bool, Unit, Text, Unset),
                  TK::Error, Inject/Elem/Widen/Owned, DomLen/TypeValue/DomCounted/HasBound.
src/place.rs      place, spill, effect, seq, seq_by, operand, args, writes_nothing, constant;
                  the one match over place-shaped TK arms.
src/call.rs       call, call_trait, call_value, fn_item; self_ty.
src/structs.rs    make_struct, struct_lit, pack, variant, tag; is_place.
src/ops.rs        bin (and/or lazy, arithmetic with checks), cmp, not, neg, char_of, code_of,
                  to_u64, to_i128; divided_or_0, out_of_range.
src/positions.rs  ordinal, dom_ord, dom_from, cut_ord, dom_has, dom_nth, read_int; held.
src/control.rs    if_, block (through scoped), while_, for_, break/continue, return_, yield_;
                  returned, finish.
src/stmt.rs       stmt: the one match over TStmt; let_, assign, assert, item, checks, lend_out.
src/cases.rs      TStmt::Cases on a fresh Frame through nested, with Scope.maker = FuncKey::Case.
src/region.rs     TStmt::Region (moved from lib.rs), region_local.
src/lambda.rs     lambda, itself, lambda literal, Cap, Lift; uses captures.rs.
captures.rs, cond.rs (uses scoped), doms.rs, intrinsic.rs, konst.rs, show.rs: unchanged
otherwise.
```

Every file under the default file-lines cap, every fn under the default fn-lines cap (80); any
arm over 25 lines is its own fn in its family file. Each commit runs `cargo xtask arch --fix`.

### 5.2 State

```rust
struct Lw<'a> {
    // inputs, fixed for the call
    items: &'a dyn Signatures, checked: &'a dyn Fn(FnId) -> bool,
    infos: &'a HashMap<LambdaId, LambdaInfo>, rows: &'a [Local], lines: &'a dyn Lines,
    globals: &'a [Ty],
    out: Out,      // intrinsic_values, lambdas, errors (only through refuse, from L6), case
    body: Body,    // fn_locals, tnames, ttemps, mut_locals, var_locals, in_main, made
    f: Frame,      // locals, remap, by_addr, ret, sites, origins: always built fresh
    scope: Scope,  // maker (was key), kept, off, guards: lexical
    lift: Lift,    // selves, group_free
}

impl Lw<'_> {
    /// Lowers on `inner`, then puts the outer frame back; returns the inner frame, finished.
    fn nested<T>(&mut self, inner: Frame, f: impl FnOnce(&mut Self) -> T) -> (T, Frame) {
        let outer = std::mem::replace(&mut self.f, inner);
        let t = f(self);
        (t, std::mem::replace(&mut self.f, outer))
    }
    /// Runs `f` and puts the scope back whole: Block, an If branch, a bound test, Cases.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T;
}
```

- `Frame::new(ret)` copies nothing from the outer frame. The lambda builds `inner =
  Frame::new(info.ret.clone())`, its captures and params as `inner.temp(..)` before entering,
  then `nested`; afterwards `self.out.lambdas.push(done.into_func(&self.body, self.rows,
  head))`. Names/vars/temps are read from the returned `Frame`, never from `self.f`, so reading
  the wrong frame does not compile.
- `Cases`: `scoped(|lw| { lw.scope.maker = FuncKey::Case; lw.nested(Frame::new(Ty::Unit), ..) })`.
  At top level `by_addr` is empty and `ret` is Unit, so a fresh `Frame` equals today for those;
  `remap` differs, which L0b fixes first.
- `in_main` and `made` are per-body facts written only by `start` and `lower_copy`; nesting
  never changes them.
- `guards` stays state (a parameter would thread through every expr/stmt fn); `Lw::guarded(g,
  f)` replaces the two push/truncate pairs and runs inside `scoped`.

## 6. Commits, in order, each green on its own

| # | Subject | What |
|---|---|---|
| L0 | `codegen(lower): pin trap sites and inherited state with cases` | 7.3's cases and unit tests, green on today's code; the `CompilerBug` gap row; needs link.md C0 (`same-ir`) on main |
| L0b | `codegen(lower): give a test case its own remap` | Cases swaps `remap`; regression case (multitest, region in the case body); body lists the IR difference |
| L1 | `codegen(lower): hold a fn's frame in one value, swapped whole` | `Frame`, `Scope`, `Body`, `Lift`, `Out`, `nested`, `scoped`, `guarded`, `into_func`; lambda, Cases, Block, cond use them; `frame.rs`; body lists the moved index sites |
| L2 | `codegen(lower): lower places and struct values apart` | `place.rs`, `structs.rs` |
| L3 | `codegen(lower): lower each expression family in its own module` | `expr.rs` dispatcher, `call.rs`, `ops.rs`, `positions.rs` |
| L4 | `codegen(lower): lower statements, control flow and regions apart` | `stmt.rs`, `control.rs`, `cases.rs`, `region.rs` |
| L5 | `codegen(lower): lift lambdas in lambda.rs` | `lambda.rs`; lib.rs at its final shape; allowance rows gone |
| L6 | `codegen(lower): give every refusal its source place` | `Lw::refuse`; the only commit that changes `errors`' places; same-ir lists the diff |
| L7 | `codegen(lower): type every fallback value as its node` | `divided_or_0`'s `EK::Unit`, `Itself`'s empty closure and "lowers to no value" become `Unset` at the node's type |
| L8 | `codegen(lower): drop refusals a check error already explains` | a refusal at a node whose subtree holds an error-typed node is not reported; recovery.md R1 `lower` row |
| L9 | `codegen(lower): sequence operands through slots` | 9.1 |
| L10 | `codegen(lower): match our own enums exhaustively` | 9.2 |
| L11 | `codegen(lower): keep lower's maps ordered` | 9.3 |


## 7. Proof

### 7.1 Same IR, generic stage

`same-ir --stage generic` (built in link.md C0): per case, `{:#?}` of every `lowered`,
`lowered_instance`, `lowered_const`, `lowered_top` and `lowered_copy` answer the build computed
(`Func` derives `Debug`, so sites, origins, maker, guards, temps, vars, line and region are all
compared), sorted by key, with `Msg.origin` masked; including programs that check or ownership
rejects; plus `lowered` for every std fn body. Inputs: every conformance case, driver program
and corpus problem, and every damaged file `recovery_mutants` makes with `CPL_RECOVER_ALL=1`
(broken bodies are where a frame split goes wrong unseen: the clean corpus has no error-typed
node, refusal or partial lambda info). Each commit body records both counts and
`D differences`, D = 0 for L1–L5.

### 7.2 Gates per commit

`cargo fmt --all`, `cargo xtask arch`, `cargo xtask check`, `cargo nextest run -p cpl-lower -p
cpl-driver`, `cargo xtask cases core std traits ownership diagnostics` (quick local gate),
`cargo nextest run -p cpl-cases-bin -E 'test(slow_no_damage_breaks_an_editor_answer)'`. In the
background: `same-ir --stage generic` and `CPL_RECOVER_ALL=1` recovery. No status row moves
except as stated; no `arch-allow.toml` count rises. L5's body lists, per `forms.toml` ir row, the
lower files before and after (the column is `of = "ir"`; a syntax-level lower column waits for
check.md 4).

### 7.3 Pinned before L1 (L0)

- Trap sites: driver cases with one error-typed node in each of a fn body, a lambda, a lambda in
  a lambda, a `TStmt::Cases` block, code after `TStmt::Checks` and after `TStmt::Item`; each
  asserts `ir::untyped_sites` names that node's span; the library-build case (libraries.rs ~140)
  reports it.
- Inherited state, as conformance cases: a lambda in a multitest case (maker = Case); a lambda
  inside a lambda (maker = enclosing fn); a lambda in an `if T: Bound` branch (guards); `checks`
  in a block followed by code (`kept` restored).
- Unit test: main's names after a case with a region (fails until L0b).

## 8. Rejected alternatives

- **A table of per-form lowering functions:** the typed tree is a closed enum; a `match` is
  checked for exhaustiveness and a table is not.
- **Desugaring in syntax:** rejected by syntax.md.
- **Splitting by line count:** files that still share every field; the leaks stay.
- **One `Frame` holding every per-fn field (rev 1):** a lambda keeps half of them, so either the
  frame copies fields from the outer one (the same manual list) or it resets ones it must keep.
- **`guards` as a parameter:** threads through every expr/stmt fn for one deep reader.
- **Family modules matching on `TK`:** the checker redesign replaces `TK`; decoded operands keep
  the families.

## 9. Follow-up: L9-L11 (revision 3.1, after 2 reviews)

L0-L8 left three faults that the split could not fix. Each one is a promise the types do not
state, so a reader has to take it on trust. Each commit below keeps 7.1's proof (same-ir over
the generic stage, `--mutants`, 0 differences) and 7.2's gates. No status row moves.

Two things in check.md shape these commits:
- K3b moves every diagnostic producer from `SourceId` to `NodeRef`. So every new or changed
  refusal here goes through `refuse_node(u, e)` (L8), never through `refuse(u, span)`. That
  leaves fewer span call sites for K3b to move.
- check.md's coming `TK::Unreachable` (check.md ~148) is meant to be a compile error in lower
  once L10's matches are exhaustive. Lower then has to choose its lowering on purpose.

### 9.1 L9: operands sequenced through slots, so one value per operand is a type fact

**Today.** `seq_by(&[&TExpr]) -> Vec<Expr>` returns one value per operand, but only its body
guarantees that. Three callers rely on it without the type saying so:
- `args` drops a missing value with `continue`.
- `call_value` has a `Bug` refusal for "a called function value lowers to no value" (L7 kept it).
- `divided_or_0` refuses with `Operator` when `(vs.next(), vs.next())` is short.

`structs.rs` zips `held` against `rest.next()` and has an arm for the impossible pair.

**Target.** All of this lives in `place.rs`, so check.md 4's `TypedBody` rewrite still touches
only `expr.rs`, `stmt.rs` and `place.rs`.

```rust
pub(super) struct Seq { id: u32, done: Vec<Option<Expr<Ty>>>, fixed: Vec<bool> }
pub(super) struct Slot { seq: u32, i: usize }   // not Clone/Copy; fields private to place.rs
pub(super) struct Sequenced { id: u32, done: Vec<Option<Expr<Ty>>> }

impl Lw<'_> {
    pub(super) fn seq_start(&mut self) -> Seq;                 // fresh id from a Lw counter
    pub(super) fn push(&mut self, s: &mut Seq, e: &TExpr, out: &mut Vec<Stmt<Ty>>,
                       lower: impl Fn(&mut Self, &TExpr, &mut Vec<Stmt<Ty>>) -> Expr<Ty>) -> Slot;
    /// Fixed arity: a wrapper over seq_start/push/finish/take, so ops never sees `Seq`.
    pub(super) fn seq<const N: usize>(&mut self, es: [&TExpr; N], out: &mut Vec<Stmt<Ty>>) -> [Expr<Ty>; N];
}
impl Seq { pub(super) fn finish(self) -> Sequenced; }
impl Sequenced { pub(super) fn take(&mut self, s: Slot) -> Expr<Ty>; }
```

- `push` holds today's `seq_by` loop body unchanged: lower into `tail`, spill, save earlier
  non-fixed operands when `tail` can write, then extend `out`. It returns the slot of the value it
  stored. Today's dead `before` (place.rs ~41, ~70) is dropped.
- **The invariant is a module invariant, not a type fact.** A `Slot` is consumed by `take`, so
  it's taken at most once. Mixing two `Seq`s, or taking before `finish`, is still expressible.
  `take` therefore `debug_assert!`s `slot.seq == self.id`, and its `expect` names the invariant.
  It is the one allowed exception to 9.2's "no panic in an arm" rule: it guards a module-private
  index, not a match over user-shaped input.
  `Slot`s never leave `place.rs` and its direct callers within one fn. If they ever must,
  branding (an invariant lifetime) replaces the id.
- `seq_by` is deleted. Callers:
  - **ops (`bin`, `cmp`, `divided_or_0`):** `let [a, b] = self.seq([l, r], out);`.
    `divided_or_0` loses its refusal: the short case can't happen.
  - **operand lowering is unchanged per caller.** `seq` lowers with `Self::expr`, as `seq` does
    today. `args_into` lowers with `Self::operand`, as `args` does today, and `operand` can give
    `EK::Pass(p, true, _)`.
  - **args:** items become `enum Pending<'e> { Value(Slot), Lend(&'e TExpr) }` (the place of a
    `TArg::Mut`), in source order. After `finish`, `Value(s) => Arg::Value(done.take(s))` and
    `Lend(p) => Arg::Lend(self.place(p, out))`. The match is exhaustive and has no `continue`.
    Lends still lower after every value, as today.
  - **call_value:** pushes the callee into the same `Seq` before the args, through
    `args_into(&mut Seq, ..) -> Vec<Pending>`. The callee is `done.take(callee)`. The `Bug`
    refusal and its `Unset` fallback are deleted. The callee is pushed with `Self::operand`, so
    evaluation order and its lowering stay as they are: today the callee is the first operand of
    `args(Some(&f), ..)`.
  - **structs:** a field is `Held(..)` or `Value(Slot)`, with no zip against an iterator.
- Considered: a shape-preserving `seq_items(Vec<Either<&TExpr, T>>) -> Vec<Either<Expr, T>>`.
  It is total for args, structs and `call_value` with no index. It can't give `bin`/`cmp` a fixed
  arity, though, so it would still need the const wrapper, and that is built on slots anyway.
  One mechanism beats two.
- Rejected: `debug_assert_eq!(vals.len(), es.len())` leaves the promise unwritten at every caller.

### 9.2 L10: every match over our own enums is exhaustive

There are 13 `wildcard-arms` allowances: place 4, positions 3, structs 3, ops 2, control 1. The
lint counts only lines starting with `_ =>`, but this rule covers every wildcard over our enums:
`_ =>`, `matches!`, `if let .. else` and `let .. else`.
- **Remove impossible arms by restructuring first.** For example, `bin`'s
  `And | Or => return self.lazy(..)` early return moves into the match, so the `_` arm that
  "can't be And/Or" no longer exists.
- **An arm that restructuring can't remove** becomes `Unbuilt::Bug` through `refuse_node`, never
  `unreachable!`, never silence.
- **An arm the user can reach** keeps its spec-named `Unbuilt` variant, not `Bug`. One is
  `BinOp::Coalesce`, which the checker emits after its own error (cpl-check expr.rs ~110), so it
  keeps `Unbuilt::Operator`. Today both the checker (expr.rs ~110) and lower report it, because the
  checker types the node `want`, not `Error`. Once K3b types it `Error(Said(..))`, L8 drops lower's copy. `ops.rs` ~94's `_ => Intr::Ge` names
  `Ge`, and sends `In | NotIn` (rewritten by the checker, expr.rs ~373) to `Bug`.
- **A real default** may keep its `_` only when the arm is the general case, right for any future
  variant. Predicates (`writes_nothing`, `pure`, `constant`, `is_place`) qualify only when they
  give the conservative answer: "may write", "not pure", "not constant". Lowering defaults
  qualify too: control ~93 and place ~216 over `EK`; place ~108, structs ~17/43/79 over `TK`;
  place ~222 over `Stmt`; positions ~232 over `Ty`. Writing out 46 `TK` variants there would
  hide the default, not state it. Each commit body lists, per site, why its `_` is the general
  case. A `_` that silently drops or mislowers a variant is restructured instead. Example:
  place ~185 is only `Call` because of the outer pattern at ~179, so it binds `Call` there.
- **A `_` over a foreign enum or a non-enum scrutinee** stays and is listed, e.g. positions ~36
  and ~52 over `Option`.
- `cargo xtask arch --fix` lowers the counts to the listed sites. The impossible arms in `bin`
  and `cmp`, and place ~185, go.

Why: an exhaustive arm makes adding a `TK`/`EK` variant a compile error in lower, rather than a
silent fallthrough. That's the property the lower split exists for.

### 9.3 L11: no hash-order state in lower's own maps

There are 4 `hash-order` allowances: lib.rs 3, frame.rs 1.
- **`funcs`** becomes a plain `Vec<Func>`. Its keys are unique by construction (main, case,
  deduped intrinsics, lambdas). It is sorted once with `cpl_ir::order`'s `cmp_in`, the order the
  IR uses today, not the derived `Ord`, so same-ir stays at 0. Two adjacent equal keys after
  the sort are a lower bug, refused as `Unbuilt::Bug`: through `refuse_item` when
  `FuncKey::decl()` names a fn (`Decl`, `Ctx`, `Lent`), otherwise at `nowhere()` (`Main`, `Case`,
  `Lambda`, `Const`). A `HashMap` would
  hide such a bug by overwriting.
- **`lambdas`/`infos`** are not lower's to change. `ItemIn.lambdas` is pub, built in
  `cpl-driver/linked/lowered.rs` and read by `cpl_check::group_free`, and check.md moves the
  lambda table into `Answer`. Lower only does key lookups on it, so no order leaks. Its type
  changes where check.md's `Answer` produces it. The frame.rs row and the lib.rs rows that name
  it stay until then, with that reason in the commit body.
- The commit body gives lower's measured stage time (`cpl-dev perf FILE --by stage`, summed over a
  fixed file set it names) before and after. A slowdown over
  2% gets reported before landing, not absorbed.

### 9.4 Not done, with reasons

- **frame.rs (528 lines)** is under the 800-line cap and has one concern: a fn's frame. It
  splits when it nears the cap or gains a second concern.
- **L8's rule drops nothing in any input today.** It stays pinned by its unit test. K3b produces
  the first real case, and then a conformance case replaces the unit-only pin.
