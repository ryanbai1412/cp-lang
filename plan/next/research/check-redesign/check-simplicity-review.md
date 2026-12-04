**(1) Verdict:** Approve with changes. The four-struct cut is right, but rev 2 doesn't yet say what makes it simpler.
- The layers can't be enforced as written.
- The bottom layer (`solve`) calls up into the top today.
- A body-local `ErrId` inside the shared `Ty` adds a causes table and a remap step, which an id that names its own cause makes unnecessary.
- `resolve(item)` adds a third name-fact owner and a second map. That works against "one fact per token".

**(2) Objections**

**O1 (high): layers enforced by imports won't hold.**
- Evidence: §5 has `Check { cx, solver, env, sink }`, with layers as "module dirs with arch rules forbidding upward imports". Today everything is an inherent method on `Infer`. An inherent method in `solve/` can call any `pub(super)`/`pub(crate)` method defined in `expr/` without a `use` line, so an import rule never fires.
- Change: in §5 Layers, replace "(module directories with arch rules forbidding upward imports)" with: "Only the check layer has `impl Check`. `solve/`, `env/` and `sink/` define methods on their own struct only (`impl Solver`, `impl Env`, `impl Sink`), taking `&Cx` and the lower structs as arguments. An arch rule counts `impl Check` blocks outside `check/` and `body.rs` (target 0)."

**O2 (high): the layer order is false for today's `solve`; it needs two calls upward.**
- Evidence 1: `unify.rs:38 nested` calls `check_fn` (instance copies, `-> _`). So the bottom layer calls the top.
- Evidence 2: `coerce` lives in `unify.rs` (`unify.rs:1085`). It inserts coercions (Sink) and calls `domain_fn_of`/`range_end` (expr level).
- Evidence 3: the obligation loop `oblige.rs::solve` reports about 8 diagnostics (`err_help_at` at :142–:502, `poison`, `ambiguous`). §4.2 also has `Solver::close` emit E0806 and build `Said`, but §4.1 says an `ErrId` comes only from `Sink::fail`. So solve needs sink, and sink (`report` must look through bound `Var`s) needs solve: a cycle.
- Change, §5 `Solver`: "`Solver` holds only `tys`, `origins`, `sets`, and `unify`/`occurs`/`shallow`/`zonk`/`snapshot`/`rollback`. It never reports. `close()` returns the still-open variables with their origins, and `body.rs` applies 4.2's rules 1–3 through `Sink`. `obligations` and `defaults` are deferred checks owned by the check layer (`check/close.rs`), which calls items' `solve` and reports. `coerce` is check layer. Instance and `-> _` re-checks are queries (O6), never called from `solve/`."
- Change, §4.2: replace "`Solver::close` handles each still-open variable" with "`body.rs` handles each variable `Solver::close` returns".
- Also: `expr/`, `stmt/`, `pattern/`, `call/` and `member/` are one recursive group (evidence §4: expr→call→args→expr, expr→lambda→block→stmt→expr, member→call_of). Say "one layer `check/`, with free calls inside it" instead of listing five siblings that look layered.

**O3 (high): `ErrId` as a body-local index in `cpl-ty::Ty` is the wrong boundary; delete the table and `From`.**
- Evidence 1: `Ty` crosses items. `signature`, `result_type(scc)` and generic IR are read by other bodies and crates (18 files outside check/items match `Ty::Error`). Another body's `ErrId` is meaningless in the reader, so §4.1 needs `Cause::Item` plus a remap on every read.
- Evidence 2: `Ty` derives `Eq`/`Hash` and is used as a map key (`Body.index_reads: HashMap<(Ty, usize), _>`). `Error(e1) != Error(e2)` silently changes those sites.
- Evidence 3: `probe.rs:42 unsay` keeps facts and drops errors, so kept types would hold `Said(idx)` for a dropped diagnostic. That breaks §4.3's close assertion.
- Evidence 4: `From(ErrId)` only chains back to a root. No consumer in §4 or §7 reads the chain (`CauseKey` needs only the root).
- Change, §4.1: replace the `ErrId` struct and the `Cause` enum with:

```rust
pub enum Ty { /* … */ Error(Cause) }
#[derive(Copy)] pub enum Cause {
    Said { item: ItemId, diag: u32 }, // a diagnostic, in this item or another (items', unbuilt's)
    Parse(SourceId),                  // the parser's error or missing node
}
// Ty's Eq/Hash ignore the Cause: two errors are the same type; the cause is provenance.
```

- Poison copies the same `Cause` (no `From` entries). `Unbuilt` is `Said` (§7 already gives it its own code). `Item(ItemId)` is `Said { item }`. `TypedBody::causes` is deleted.
- Add to §5 Probes: "`unsay` is deleted. A probe whose facts are kept is not rolled back; it runs with `Sink::quiet()`, so its failures become `Said` of the one diagnostic its caller then reports."
- Change the §2 row "`ErrId` comes only from `Sink::fail`" to "a `Cause::Said` is built only by `Sink::fail`/`report`".

**O4 (medium): `resolve(item)` as its own query gives two maps and three owners. Fold it into `body` as a first pass and delete the scope stack.**
- Evidence 1: resolution.md §1 has two owners by node (items for declarations and signatures, body for expressions). Rev 2 adds a third and cuts body's nodes by "needs types". That cut is not clean:
  - `f(x:)`: the label is the callee's param (type- and overload-dependent), the value is lexical. One token then gets facts from two maps, which breaks R1/`also`.
  - `t.Pre` is listed under "type paths" but needs `t`'s binding type.
  - A bare self field needs `lookup_member` on `self`.
- Evidence 2: `body(item)` and `resolve(item)` have identical inputs (syntax + scopes), so a separate query buys no incrementality. Every branch of `name.rs::name` (:45–115) is lexical or declaration-based, so a pass before types is feasible.
- Change, §6 first two bullets: "`body(item)` first walks the item's syntax with items' scopes and resolves every name that needs no types into `Sink::resolved`. Then type checking adds the type-dependent ones into the same map, which rejects a second insert. Expressions read the first pass's answer, so `Env` has no scope stack: `Env { locals: NodeMap<Local> /* by binder node, so a probe's re-bind is idempotent */, frames }`. The completion scope tree (today `recorded.scopes`) is the first pass's output."
- Delete `names: &NameFacts` from `Cx` and `resolve(item)` from §3. Answer §12 Q1 with "neither: a phase of `body`".

**O5 (medium): K7 before K8 does the work twice.**
- K7 routes about 60 recording sites through `Sink::resolve`. K8 then deletes the lexical ones.
- Change in §8: merge K7 and K8 into one step: "first-pass name resolution (O4); one-insert `Sink::resolve` for the type-dependent sites left; editor index reads facts only; items' and the driver's recording sites deleted." Mode flags move to K6.

**O6 (medium): copies are left out, and they are the biggest piece to delete.**
- Evidence: instance copies (`per_instance`, R08.2.13), context copies (`copy: u64`, `copy != 0` gates) and `-> _` all re-enter through `nested` (whole-`Body` swap) and need `recording()` gates. The rev 2 map gives J → `Cx` and stops there.
- Change, §5 second bullet: "A copy is a fresh `Check` whose `Cx` carries `Copy { ctx: u64, targs: Vec<Ty> }`. A copy's `Sink` has no `resolved` map (it records nothing by construction). `Copy::None` is the generic check. Copies are queries (`copy_body(fn, Copy)`) the caller's body reads, like `result_type`. `nested`, `copy`, `recorded.on` and the `recording()` gate are deleted."

**O7 (low): 28 mode flags as separate parameters will widen every signature in the recursive group.**
- Change, §5: "Mode flags become one `Mode` value (`Copy` struct, builder methods) passed down by value, not one parameter per flag."

**O8 (low): name clash.**
- §4.2's new `Origin` collides with today's `Origin` (obligation reason, `lib.rs:95`).
- Change: rename the new one to `VarOrigin`, or rename today's to `BoundWhy`.

**Can be deleted rather than moved:**
- `TypedBody::causes`, `ErrId`, `Cause::{From, Unbuilt, Item}` (O3)
- the `resolve(item)` query and `NameFacts` (O4)
- `Env::scopes` (O4)
- `unsay` (O3)
- `nested`, `copy`, `recorded.on`, `recording()` (O6)
- obligations and defaults leave `Solver` rather than move into it (O2)

**Kept as is:** the four-struct cut, probes as transactions, open/broken split in §4.3, and the migration order K0–K4.