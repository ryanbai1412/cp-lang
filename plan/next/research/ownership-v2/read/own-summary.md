# cpl-own: what the full read found (8,841 lines, 30 files, all read 2027-01-01)

## Pipeline as it is
Generic (pre-link, Ty):
1. lend.rs `mark_group` (+lend/{group,shape,storage,yields}) — rewrites bodies and TYPES: Ty::Lent marks, hidden struct layout args, FnRef.lent, FuncKey::Lent body copies, LendSig fixpoint; own last-use (`move_in`), can un-move (`constructor`), whole-body revisit loop.
2. check: cache_calls, escape::lenders_lend, then per body Moves -> Keep -> Conflicts; escape_item. Returns only Msgs.
Post-link (per instance, CTy), lower_one: pointers::keep -> Settle -> steer::hand_places -> views -> lent::mark -> move_exchange -> drops::place -> mark_moves. "Never rejects."

## Who answers which question
| Question | Answered by (independently) |
|---|---|
| Is this binding lent? | Keep.loans (sources); Keep.relent; Moves.lent; lend.rs Ty::Lent marks; pointers::views (post-link shape); drops::lent_vars; Func::views; lent.rs unions the last four into Func::lent |
| Is this read the last use / a move? | lend.rs move_in; Moves (take/take_path, logged only); Keep.moved_out (moves_whole + no loans); lower.rs mark_moves via ir::Last; lower.rs move_exchange (swap shape) |
| How is a call argument passed? | lower-stage Pass(view) flag; lend.rs move_in/constructor; Settle; drops Placer::args (can turn View back into Copy); mark_moves |
| Does a fn return a lend? | signature `lends` + Keep.ret; LentResult facts for lambdas; pointers::returns_lent whole-program fixpoint post-link |
| When is a local released? | drops::place, static per local (owned[l]); cannot express owned-on-one-path |

## The inversion
Decision 767: default is lend/move, a deep copy exists only where `.clone()` is written.
Code: Settle turns every undecided `EK::Pass` into `EK::Copy` (deep copy of a heap place at run time); views and moves are then recovered by shape (pointers::views: set once, same block, param-rooted; mark_moves: whole local only; move_exchange: the swap idiom). Also manufactured copies: pointers At (`Move` of a view => Copy), Placer::args (View to a non-viewing param => Copy), drops item() temps, Settle generator entry spill.

## The checker gap (root of the biggest copy bucket)
holds.rs `lent_place`: a part of any binding is a lent place => `relent` (can't write through). keep.rs `value()`: `Copy(p)` is a lend with sources only if rooted at a caller-lent param; for an owned local it borrows nothing. So `let s = t.name` is "lent" for R05.3.8 and "owned" for R05.7 in the same walk; writes to `t` are not tracked; lowering must copy to stay sound.

## Structural debt
- ~20 hand-written IR walkers (exhaustive matches in check/, wildcard `_ => {}` ones in pointers.rs/drops.rs/last.rs). No shared visitor/fold. 160 EK::{Copy,Move,Lent,Pass} sites.
- Three check walkers, three join disciplines (Moves clone+merge fixpoint; Keep Flow join fixpoint; Conflicts no join), two path models (conflicts::Pl vs moves field_path).
- Decisions logged with ev! (move, move path, lend.born, lend.dead, wrote, relend) but not returned.
- Expr.site is not a node id (0 for synthesized) => side tables keyed by site cannot carry decisions; decisions must be written into nodes.
- Types carry ownership (Ty::Lent, layout args, CTy::Lent) contrary to decision 766; link instance identity depends on it; Keep and region.rs read `lend::has_marks` => check depends on marking having run.
- Post-link lowering of A reads facts inferred from linked bodies of callees (Callee{lends, views}) => cross-instance coupling and a whole-program fixpoint, where signatures would do.
- Compile-time hot spots (unmeasured): Conflicts rebuilt per call/binding (bound_touch/call_touch clone maps); Keep.scoped recounts occurrences per loop; pointers uses()/window() clone blocks per statement; returns_lent clones the body; Last clones statements.
- Shape/role special cases: lend/yields.rs index-view generators, steer.rs, holds.rs Role::Entry/Option, live.rs through() index_view, move_exchange.
- Misplaced: closure-call expansion (expand_calls*) in drops.rs; debug purity lint in conflicts/.
- Tests: 3 unit tests in the whole crate (drops Placer); everything else is conformance. No test asserts Moves and Keep agree.

## What is sound and should be kept
- Keep's model (Src/Srcs, Loan{sources, places}, Life by block depth, lazy pending writes = NLL-style lends) is the most complete encoding of R05.7 and composes through signatures only.
- Moves' join/fixpoint/Exits skeleton.
- conflicts::Pl/Touch and Reach facts (per-body effect summaries read by callers) — the template for ownership facts.
- ir::Last (stage-generic liveness).
- drops Placer's release ordering rules.

## Implications for rfc-0005-code.md (revise)
1. Base the single analysis on Keep's Flow; fold Moves' Moved into it; one Kind per var: Owned | Lent(Loan) | Mixed. relent and Moves.lent disappear.
2. Add explicit liveness (Last, extended to field paths) on the generic body; "a lend whose owner is finished becomes the owner" needs it; replaces move_in, mark_moves, move_exchange.
3. Output = rewritten body (Use -> Copy/View/Lend/Move) + per-local Holds; the classification points already exist (value(), args(), moved_out(), take()).
4. New workstream, larger than first drafted: remove type marking (lend.rs family ~1,600 lines + FuncKey::Lent + FnRef.lent + link keys). Open design point: how an aggregate that stores lent elements (List of borrowed rows, struct with a lent field, R05.7.2) is represented without marks. Read decision 766 + handbook/design/ownership.md before proposing.
5. Post-link lowering shrinks to: layout (CTy::Lent from decided nodes), drops (with Mixed flag), hand_places. pointers.rs, Settle, lent.rs, views(), Callee.lends fixpoint go.
6. First commit should be a shared IR visitor (no behaviour change), since every later step touches the walkers.
7. Shadow step: assert Moves' and Keep's move predicates agree on the corpus before merging them.
