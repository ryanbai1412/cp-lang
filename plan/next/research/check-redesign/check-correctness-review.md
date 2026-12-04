**Verdict: approve with changes.** The direction is right, but there are 6 blocking text fixes to make before K1/K2. I checked against HEAD; cpl-check, cpl-ty, cpl-items and the driver are unchanged since 9422d3021, so the research line numbers hold.

**Section 0 facts.** These are correct: about 285 sites (92+52+19+122), 57/67 fields, 718 `self.b` uses (539 reads + 179 writes), 2 swaps plus the 14-field `Outer`, 53/28 pairs, `zonk` at unify.rs:226, the mutant numbers (a partial run) and the guard sites. I did not verify the 824-fn cluster or the incrementality numbers. Wrong or overstated:
- "Fifteen consumers": the failure report's §2a has 14 rows covering about 20 sites.
- "25 sites" of `unwrap_or(Ty::Error)`: §1f lists 22.
- "probe/rewind does not roll back solver solutions": the report marks this as inference. The fact is that `Mark` (probe.rs:7-15) has no `tys`/`sets`.

**1. [blocking] `ErrId` has no meaning outside one body, but `Ty::Error` is built and shared outside bodies.** §4.1 says it indexes `TypedBody::causes` and comes only from `Sink::fail`. Code that builds `Error` with no body or Sink:
- cpl-items: tyconv.rs has 34 sites (e.g. :494 a `-> _` result slot), plus decls.rs:1450, structs.rs:139, trait_impl.rs:199 and impls.rs:900.
- cpl-ty: `Subst::ty` at ty.rs:436.
- cpl-check: `zonk` of a constant it cannot evaluate (unify.rs:213, `&self`, no Sink).
- cpl-lower: lib.rs:1548, :1638-1651 and region.rs:16-21.
- cpl-ir: prog.rs:64 maps `CTy::Error` back to `Ty::Error`.

Types also cross bodies inside cpl-check:
- Signature types enter a body at unify.rs:34 and through `open_holes`.
- `inst: Option<Vec<Ty>>` (lib.rs:604) carries a caller's types into `nested` (unify.rs:41), so a caller's id would index the callee's causes.

Link is safe: lib.rs:860 maps `Ty::Error` to `CTy::Error`, which has no payload.

Text: replace the last bullet of 4.1 with:
> "`ErrId` is local to one `TypedBody`. Outside cpl-check the only failed type is `Ty::Error(ErrId::OUTSIDE)`; items reports its diagnostic at the item. Every type a body reads from outside (signatures, impl arguments, `inst`, constants) goes through `Cx::import`, which rewrites each `Error` to a fresh local id with `Cause::Item(item)`, or `Cause::From` for a caller's type. Lower, link and ir never build `Error`: their fallbacks become `expect`s naming the invariant, or `CTy::Error`."

Also, `Ty` derives `PartialEq, Eq, Hash` (ty.rs:146). With a payload, `unmet_said: HashSet<(SourceId, Ty, TraitId)>` stops deduplicating (one diagnostic per id), and the `impl_memo`/`index_reads` caches keyed by `Ty` miss. Add:
> "`Eq`/`Hash` on `Ty` ignore the `ErrId`; `TypedBody` equality compares `causes` separately."

**2. [blocking] §4.2 rule 3 rejects a program that is accepted today.**
- `let n = len([])` then `print(n)` checks and runs today (prints 0; ran with `target/debug/cpl`). The element variable is open, `zonk` turns it into `Error`, and no local holds it, so there is no E9999.
- Rule 3 would turn this into E0806.
- Today E0806 fires only for type arguments that appear only in the result (zonk.rs:58, :83; call.rs:146-167).
- `let xs = []` alone gives E9999 today; E0806 there is an improvement.

Also, close must run to a fixpoint. Today it is: solve, then struct defaults (`defaulted`, R08.2.5, lib.rs:1653), then `default_int` at the top of `solve(true)`, then the obligation loop (oblige.rs:52-110). Defaulting one variable can fix another, which a single pass in origin order misses.

Text: replace rules 1-3 with:
> "`Solver::close`: (a) take struct defaults (R08.2.5), then `Int` (R08.2.11) for an omitted default argument's or an unwritten lambda parameter's variable; (b) solve obligations to a fixpoint; (c) for each still-open variable, in origin order: one whose origin subtree holds `Error(e)` becomes `Error(From(e))`; one reached from a local's, parameter's or result's type, or a result-only type argument, gets one E0806; any other becomes `Error(Unobserved(origin))`, silent (today's behavior; spec decision pending)."

Add `Unobserved(Origin)` to `Cause`.

Drop "a literal" from rule 1: only call.rs:1251 and lambda.rs:200 push to `default_int`, so literals are not variables today.

**3. [blocking] items also uses `Error` as "not bound", and K4's "`Error` matches nothing" breaks it.** §4.1 lists only oblige.rs ~269 and ~630, and `ProbeFn`. Also:
- `impl_args` returns `Error` for impl parameters the head does not fix (impls.rs:900). oblige.rs:557-562 reads that (`l != Ty::Error`), and `take_impl` turns each `Error` into a fresh variable (oblige.rs:581-582). That mapping is exactly the f0e86fb65 bug site.
- `impl_args_for(o, &Ty::Error, ..)` uses `Error` as a wildcard self type to count blanket impls (impls.rs:788).
- impls.rs:1221 does not bind a parameter to `Error`.

Text: add to the 4.1 sentinel bullet:
> "`Impls::impl_args` returns `Vec<Option<Ty>>` (impls.rs:900); `take_impl` takes `Option<Ty>`; the blanket count at impls.rs:788 uses `ProbeAny`; `Subst::ty` expects every parameter. All of this is in K1, before K4 changes what `Error` means in items."

**4. [blocking] The consumers have no defined behavior.** "Defer" has no mechanism at most of them:
- A coercion is decided when the node is elaborated (unify.rs:1098).
- A condition should unify `Var` with `Bool`, not wait (stmt.rs:480).
- pattern.rs:281-285 already gives `Var` a third outcome: an Unbuilt diagnostic, plus binding names only.

Replace the second bullet of 4.3 with a table:

| site | `Var` | `Error` |
|---|---|---|
| `fits` unify.rs:633 | fits (no solving) | fits, reports the leaf's `ErrId` |
| `ground` unify.rs:1512 | false | false |
| `T→?T` unify.rs:1098 | unify with the inner type, then wrap | no coercion |
| condition stmt.rs:480 | unify with `Bool` | silent |
| pattern.rs:285 | Unbuilt, as today | bind names, silent |
| members.rs:32/221/235, member.rs:171 | `Open` / empty | empty |
| member.rs:472, range.rs:561 | `None` (as `Param`) | `None` |
| domain.rs:60 | rewind, unbuilt | rewind, silent |
| variants.rs:441 | no exhaustiveness count | same |
| oblige.rs:254 | stays an obligation until close | dropped |
| items impls.rs:536/1037/1200/1221/1227, views.rs:453, members.rs:31 | open | matches nothing |

This also answers open question 3: pattern-on-`Var` is the one third state today.

**5. [blocking] `env.nested` does not replace three of the four whole-state swaps.**
- `nested` (unify.rs:38) checks another fn's copy or instance through `check_fn`, with a fresh `Body`. It needs its own Solver: `Body::open` (nest.rs:88-121) exists to renumber variables (`Vars::after`/`close`) and to keep each body's deferred work (`obligations`, `default_int`, `unsolved`, `defaulted`, `rejects`, …). That is per fn body, not lexical.
- `default_arg` (defaults.rs:18-44) and `construct` (variants.rs:211-235) swap `module`, `item`, `generics` and `shown`. So `Cx.item` is not read-only for the whole check.
- `library_const` as a query: today it reads the reader's global `let_ranges` and merges them back (top.rs:105-112, :144). A query that reads the top level, read from the top level, is a cycle. Today's `const_busy` → DEFINITION_CYCLE becomes the database's cycle handling, and its errors leave the reader's answer.

Text: replace the "No whole-state swaps" bullet with:
> "A copy or instance of another fn (`nested`, `check_instance`) is a fresh `Check` with its own `Solver`/`Env`/`Sink` (or its own query); `Body::open`/`reopen` and the `check_fn` resets go because each `Check` owns its state. `env.nested(frame)` covers lexical frames only: lambdas, block fns, default arguments and constructor bodies, and a frame carries `module`, `item`, `generics`, `shown`. A library constant is `const_body(c)`, which reads global ranges from top-level facts, never the reader's body; cycles are the database's cycle diagnostic."

**6. [blocking] The A–L map in §5 puts per-answer state in the wrong buckets.** These fields are "check, sticky": written across bodies and published, neither lexical nor read-only:
- G: `lambdas`, `param_adds`, `global_adds`, `added` (merged by `settle_records`, read by `finish_instance`).
- H: `domains` (domain.rs:909 `since` is the answer's share), `dom_rows`, `ranges`, `top_ranges`, `view_keys`, `none_lets`, `consts`.
- E: `globals`, `global_names`, `top_slots`, `top_filled`.
- J: `per_instance` and `needs_array` are written (fields.rs:65, view.rs:157), so they are not `Cx`.
- F: `copy`, `inst`, `made`, `fn_at`, `ids`, `ctx_made`, `ctx_pending` are swapped or queued.
- B: `cyclic`, `fresh_eq`.
- K: `index_reads` is keyed by the domain-row count, which grows inside the body (domain.rs:187), so it is not an items query.
- I: `loop_frames` is mutated output (labels.rs `hits`), not an argument.

Text: add
> "`struct Answer` (one keyed answer: lambdas and their adds, domains and rows, top-level globals, constants, instance queue, id counters, `cyclic`), owned by the query, outlives each `Check`."

Fix the map to: "G → `Answer` (lambda table) + `Env::frames` (`selves`, `group`, `ahead`, `recur`, `moving`); H → `Answer` (check-sticky) + `Env` (`doms`, `owned`, `let_ranges`, `block_doms`); J → `Answer`; K → `Answer` caches."

**7. [should] Probe snapshots miss state.** `Mark` today also covers `refused_names`, `default_int`, `assigning` and `recorded.scopes`. Probes run `expr` (e.g. resolved.rs:340), which binds locals and adds lambdas and domains, and none of those are rolled back today (report §3a). Text:
> "`Check::probe` snapshots `Solver`, `Env` and `Sink`; `Answer` writes inside a probe are a debug assertion."

**8. [should] `report` silences more than today.** `fits` treats `Error` as a wildcard leaf, so `List<<error>>` vs `Int` is reported today as a shape clash. "Any input holds an `Error`" drops it. Text:
> "`report` drops a message iff the failing comparison reached an `Error` leaf (`unify`/`fits` return `Clash::AtError(e)` or `Clash::Shape`)."

**9. [should] K2's gate cannot pass.** Deleting the driver's E9999 filter while `zonk` still maps `Var` to `Error` (until K3) exposes the guard on damaged code. Move the filter deletion and the "0 E9999" gate to K3.

**10. [should] The `poison` text is wrong.** oblige.rs:150 poisons silently when the bound's type mentions an error; there is no bound diagnostic. Text:
> "`poison` binds open arguments to `Error(From(e))`, `e` being the error the bound's type held."

**11. [should] `TK::Error` is not covered.** variants.rs:518-531 builds `TK::Error` with a real type for an arm that is never reached, and lowering traps on any `TK::Error` (cpl-lower lib.rs:770). Add:
> "`TK::Error(ErrId)` goes with `Ty::Error`; the unreachable arm becomes `TK::Unreachable`."

**12. [nit] "`tyconv.rs` encodes `_` as `Error`" is only partly true.** Only a result's `_` with `ret_slots` does (:494); elsewhere `Type::Infer` is unbuilt (:495). Also, `open_holes` (unify.rs:50-58) turns every `Error` in a declared result into a fresh variable, including one from a broken signature. After K1 such a body goes silent instead, which is fine but should be stated.