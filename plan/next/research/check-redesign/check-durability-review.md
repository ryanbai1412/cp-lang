**(1) Verdict: approve the direction, but not as written.** Rejecting a rewrite is right. A failed type that carries its cause, `Var` staying open until `close`, state split by lifetime and one place that resolves names are all choices that will last a year.

As written, the plan has three defects. Fix them before K1:
- `ErrId` is body-local, but `Ty::Error` is also built outside bodies (objection 1).
- K2 is a big bang, and its gate cannot pass before K3 (objection 2).
- The incremental claims are not backed by the query graph that db.md and items.md define (objection 3).

Sizes (S < 2 h, M ≈ ½ day, L ≥ 1 day):

| Step | Size as written | Problem |
|---|---|---|
| K0 | M–L (§10 also puts the check harness here) | none |
| K1 | M (`Hole` needs a new arm in every exhaustive `Ty` match, in about 10 crates) | none |
| K2 | XL, big bang | split it, see 2 |
| K3, K4 | M each | K2's gate depends on them |
| K5 | M–L | overlaps p1.9 (see 5) |
| K6 | L (consts as their own query changes the driver and db) | none |
| K7 | L+ (28 flags threaded through an 824-fn recursive cluster) | see 9 |
| K8 | L | none |
| K9 | XL, and it is not a checker step | see 12 |
| K10 | M | none |

**(2) Objections**

1. **Blocker: `ErrId` cannot be body-local while `Ty::Error` crosses item boundaries.**
   - Evidence: items builds `Ty::Error` itself: `tyconv.rs` 34 sites, `impls.rs` 13, 58 in all. Signatures and `result_type(scc)` carry types into other bodies, and `cpl-ir/src/prog.rs:64` turns `CTy::Error` back into `Ty::Error`. So "an `ErrId` comes only from `Sink::fail`" is false. An id read from a signature would index the wrong body's `causes`.
   - Text change, §4.1. Add: "`ErrId::OPAQUE` is the only id outside a body. Items, signatures, `result_type` and `CTy` carry it. Every type that enters a body from items goes through `Inputs::import(ty, item)`, which rewrites `Error(OPAQUE)` to `Error(sink.fail(Cause::Item(item)))`. Unifying `Error(a)` with `Error(b)` succeeds and binds nothing. `is_error()` replaces every `== Ty::Error` (123 compare/match sites)."
   - Also replace the false sentence "published types carry `Error(ErrId)` unchanged" with "link and IR use `CTy::Error`, which has no id (`cpl-link/src/lib.rs:860`)".

2. **High: K2 is a big bang, and its gate is out of order.**
   - Evidence: adding a payload to `Ty::Error` touches about 230 references in 11 crates, all at once. E9999 also comes from `zonk` turning `Var` into `Error` (`unify.rs:226`), which only K3 removes. So "0 E9999 on all cases" cannot pass at K2.
   - Text change: replace the K2 row with three rows.
     - K2a: "`Error(ErrId)` with a temporary `ErrId::PENDING`; mechanical, every crate; metric `check.error-pending` (S–M)."
     - K2b: "classify sites one file at a time through `Sink::fail`/`report`; `check.error-pending` falls; `recover.far` falls (one M commit per 2–3 files)."
     - K2c, after K4: "delete `PENDING` and the driver's E9999 filter (`cpl-driver/src/lib.rs` ~899); 0 E9999."

3. **High: the incremental claims don't match db.md or items.md.**
   - (a) §3 lists `scope(module)` among `body`'s inputs, so adding any item to a module reruns every body in it. Text: "Only `resolve(item)` reads `scope`; `body` reads `NameFacts` and `signature` of the items it names."
   - (b) items.md defines `lookup_member` and `solve` as plain functions over `impls_of(trait)`. A body that uses `+` therefore depends on every `Add` impl, so "a signature edit reruns only its callers" is false for impl methods. Text, items.md §2 and check.md §3: "`members(head, name)` and `impls_for(trait, head)` are memoized queries with early cutoff; `lookup_member` and `solve` read only those."
   - (c) `TypedBody` is "keyed by syntax node" and holds diagnostics with spans. db.md §2a and §10 require item-relative positions and a separate `spans(item)` query. A comment inside a body shifts every span after it, so "a comment reruns 0 bodies" holds only between items. Text, §3: "Node keys are item-relative preorder ids over the tree without trivia (comments, spacing). Diagnostics hold node ids and spans come from `spans(item)`. The item's syntax input is cut off by a hash that leaves trivia out."
   - (d) `result_type(scc)` is computed from bodies, and `body(i)` reads it, which is a query cycle the doc does not resolve. Text: "`result_type(scc)` checks the SCC's bodies once and stores them. For `i` in an inferred SCC, `body(i)` returns `scc_bodies(scc)[i]`. `incr.edit-work` counts the SCC."
   - (e) Use the existing ids `incr.body-edit-local` and `incr.blank-line-local` (step p2.1) and db.md §8's O7 counter. Don't add a parallel `incr.edit-work` unless it gets a checks.toml row.

4. **High: the K steps aren't wired into the process.**
   - Evidence: migration.md has no K steps. Seven ids the doc introduces have no checks.toml row: `recover.far`, `recover.panics`, `check.error-sites`, `check.infer-fields`, `incr.edit-work`, `check.total`, `check.one-fact`. `req.linked` and `design_grid.py` will fail on them. p1.9 has been open since 2026-12-03, and only one step may be open at a time. `recover.no-internal` and `recover.cause-local` are assigned step p2.2, which is wrong if K2 builds them.
   - Text: add migration.md rows "p1.10a–k checker (check.md §8)", ordered after p1.9 and before p2.1. Register the ids with `step` set, and move the two `recover.*` rows to the K step that builds them.

5. **Medium-high: K5–K7 collide with p1.9.**
   - Evidence: p1.9's exit says "no `Rc`/`RefCell` in layer crates". cpl-check still has `RefCell`/`Cell` fields in `Infer` (`zonking`, `cyclic`, `early`, `as_body`, `foreign_reads`, `index_reads`, lib.rs:583–801) and `Handed = Rc<RefCell<..>>` (place.rs:217). check.md assigns none of them.
   - Text, §5: "`zonking` and `cyclic` become `Solver` fields under `&mut`. The `index_reads` and `impl_memo` caches are deleted in favour of the 3(b) queries. `Handed` becomes a return value. p1.9 does not touch cpl-check; K5 closes p1.9's exit for this crate."

6. **Medium: per-instance checks are missing.**
   - Evidence: the code still checks instances (`finish_instance`, `finish_copy`, `per_instance`, `fields_at`, `Ty::Field`). handbook traits-and-generics says generic bodies are checked once, walks included (`where fields(P): Eq`, decision 756). check.md has only `body(item)`, and its group J goes to `Cx`.
   - Text: "Per-instance checking is deleted per decision 756 in step K6; R08.2.13 cases move to bound errors." Or, if that isn't ready, define an `instance(item, targs)` query.

7. **Medium: whole-transaction probes break current recovery and leave dangling ids.**
   - Evidence: `unsay` (probe.rs:42, 4 uses) and `check_refused_*` keep facts and drop errors. A `Ty` returned out of a rolled-back probe can hold an `ErrId` that was truncated away. Cloning the whole state also breaks §9's no-clone budget.
   - Text, §5: "Snapshots are undo logs, ported from `ena`'s design (rustc). A probe's result type implements `NoTy` (bool, enum, ids), so no `Ty` leaves a rolled-back probe. `Check::quiet(|c| ..)` keeps types and resolutions and turns its diagnostics into `Cause::From` (the `unsay` use)."

8. **Medium: two owners of name lookup after K8.**
   - Evidence: `Env { scopes, locals }` still does lexical lookup while `resolve` does it too.
   - Text: "From K8, `Env` holds `locals: NodeMap<LocalTy>` keyed by binder node. It has no names and no scope lookup. K8's exit includes 0 name lookups in cpl-check."

9. **Medium: mode flags as parameters are the wrong tool.**
   - Evidence: `allow_region` is set in 5 fns and read in 6, deep in the recursive cluster (call_fn, bound_call, member, member_on, form_of). Threading each flag as a parameter rewrites hundreds of signatures.
   - Text: "Mode flags form a `Copy` struct `Mode` in `Env`, set only through `env.with_mode(m, |c| ..)`, which restores it on exit. They are parameters only where writer and reader are one call apart."

10. **Low-medium, language durability.** Row bounds (decision 146, a trial: `..R without (u, v)`) need row variables. Associated types (decision 456) need projections that stay open until `T` is solved.
    - Text, §4.2 and §5: "`Solver` variables are type, set and row, each with an `Origin`. A projection on an open variable is an obligation, never `Error`."
    - Open question 3: no third state is needed; `Unbuilt` is a cause of a broken type.

11. **Low.**
    - `struct Cx<'a>` clashes with the existing `check::Cx` trait (lib.rs:903, db.md §2a). Rename it `Inputs<'a, C: check::Cx>`.
    - §1 says "Names … live in items" but §6 puts `resolve` in the checker. Change §1 to "module-level names and scopes". This also answers open question 1: keep `resolve` in check.
    - "One checker child implements" contradicts Ryan's rule of no child sessions for migration and core design work; change it to "the lead implements".

12. **Medium: K9 is items' migration, not a checker step.**
    - Evidence: `Decls` has 40 accessors and 158 hash-order exceptions. It also holds facts computed from bodies (`domain_params` and record shapes, decls-research §6c), so it needs its own staged plan.
    - Text: "K9: cpl-check reads no `Decls`; the metric is the count of `Decls` reads in cpl-check, falling to 0. Replacing `Decls` is items.md's own step list, with `incr.*` targets gated there."