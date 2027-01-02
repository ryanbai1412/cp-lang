# cpl-own reading notes (full read, file by file)

## lib.rs (113 lines) — READ
- Entry points: `facts` (ItemFacts per item, from item bodies alone), `lent_result` (lambda returns lent?), `check` (errors only: Vec<(pass u8, FuncKey, Msg)>), `in_order`.
- check = 4 passes: 0 cache::cache_calls (@cache R05.10.12), 1 escape::lenders_lend (R05.6.3), 2 check::body per func (lends+moves), 3 escape::escape_item (R05.10).
- Re-exports: drops::{expand_calls, expand_calls_by, Member}; lower::{lends, lower, lower_one, views, Callee, Types}; lend::{lent_copy, mark_group, mark_top, signature, LendSig, LendSigs}.
- Module doc itself states the split: check before link; `mark_group` marks which values a body lends "since link keys an instance by those marks"; lower after link "rejects nothing".
- DEBT: check() returns only messages. Three separate public surfaces decide lent-ness: check (errors), lend::mark_group (marks for link), lower (views/moves/drops).

## inputs.rs (73) — READ
- `trait Cx`: ~30 by-id questions answered by the driver (lends(f), modes(f), copy_params, reads_key, index_view, steers, generator, declares_lends, fields, payloads, cached, role_struct/role_fn, impl_shape ...).
- Clean boundary (own holds no decl table). Note special-purpose hooks that encode std shapes by role: reads_key, index_view, indexed, list_literal, steers -> each is a special case the checker knows by role; candidates to audit for "pattern knowledge" leaking into ownership.

## facts.rs (111) — READ
- BodyFacts {name, reach, captures, moving, takes_fn, yields_refs, walks, names, walked}; ItemFacts = map FuncKey -> Arc<BodyFacts>; `trait Facts` {body, lent_result, added_set, global_set}; `Alone` = no other bodies.
- These facts are about closures/effects/globals ONLY. Nothing about binding kinds, moves or call modes. design/ownership.md's OwnFacts (kinds, last_uses, call_modes, CopySite) was never added here.
- Good property to keep: facts computed from item's bodies alone (decision 808) -> early cutoff.

## generic.rs (350) — READ
- `Bodies`: one item's generic bodies + by-key index, globals' types and rows, `copy` (type params plain in the body being walked, set by `enter(i)` via RefCell), ext facts + cache.
- Fn-value set resolution: members/members_at/collect over SetTy (Closed, Global, AddedAt, Param...) with SetArgs frames. Closure machinery, unrelated to copies.
- `holds(t) -> Holds {Nothing, Address, Storage}` is THE generic-type classifier: Param => Storage unless in copy set; Ref/Lent/Var/Error/Hole => Address; Clo by captures+moving. `plain`, `stores`, `parts` derive from it.
- DEBT: (a) `copy` is ambient mutable state (RefCell set by enter()) -> every caller must remember to enter(i) first; a Body-scoped value would be safer. (b) `Ty::Lent` is a type here (Holds::Address) -> lent-in-types, which decision 766 wants gone. (c) a second classifier exists post-link: cpl_ir::prog::stores over CTy (used by lower_one). Two "does this hold storage" functions over two type languages.

## cache.rs (97) — READ
- @cache rule R05.10.12: method holding a lend into a @cache field of self calls no fn value. Walks Stmt::Region args (Arg::Lend/View or EK::Pass) -> fn-value calls inside. Self-contained, fine.
- Note: it must match EK::Pass as "a place passed" -> another reader of the undecided form.

## calls.rs (171) — READ
- Two nearly identical full-IR walkers: `calls_in` (target + fn value) and `each_call` (target + args). Exhaustive EK/Stmt matches duplicated twice.
- DEBT: hand-written IR traversals duplicated (here x2; cache.rs::holding; steer.rs::block; more to come). cpl-ir has no shared visitor for generic IR that these use. Every new EK/Stmt variant touches each walker -> the 160 uses in cpl-own. A single `walk` helper in cpl-ir (pre-order over Stmt/Expr/Arg/Place) would remove most.

## steer.rs (60) — READ
- Post-link (CTy). Steered generator: each Yield -> LendOut(Place::Local); yields a whole owned local directly else lets into fresh local. Uses f.is_lent(l), CTy::Lent/Ref.
- Matches `EK::Copy(Place::Local(l))` as "a local yielded whole" -> shape match on Copy.

## lent.rs (23) — READ
- Post-link: sets Func::lent = is_lent from generic marking (lend::mark, carried by link) OR type is CTy::Lent OR viewed param (Func::views) OR drops::lent_vars (lent items of walks).
- DEBT: FOUR sources union into one per-local bool: (1) generic lend::mark, (2) CTy::Lent in the type, (3) pointers' views, (4) drops::lent_vars. This is the concrete "several answers to 'is this local lent'" list. Whole-body flag, not flow-sensitive => a var lent on one path and owned on another cannot be represented => deep copy.

## show.rs (26) — READ. LendSig display only.

## escape.rs (310) — READ
- lenders_lend (R05.6.3: every path through a `lends mut` fn ends in LendOut; `gap` = small path analysis). escape_item (R05.10: closures capturing a var by ref escaping via return / mut param; generator yielding fn values kept). yields_refs, walked_fns feed BodyFacts.
- All syntactic "find first expr matching" scans (site_of) + 4 more hand-written Stmt recursions (yields_fn, kept_item::binds/stores, walked, site_of). Closure escape is separate from lends — a value "holding an address" is not modelled as a loan; it is its own rule set. Acceptable but it is a parallel mechanism to keep::Keep loans.
- DEBT: kept_item/holds/stores are shape matches ("assign to a local not bound inside the loop whose expr syntactically holds var v"). Conservative pattern, not flow analysis.

## lend.rs (781) — READ (lines 1-330 and 520-781 so far; 330-520 next)
- THIS IS A THIRD ANALYSIS ("marking"), separate from check::Moves and check::Keep. Runs on generic bodies and MUTATES them: rewrites types with `Ty::Lent` marks (locals, globals, call results, struct type args, closure captures), rewrites EK::Copy -> EK::Lent in struct literals/captures, rewrites Place::Deref -> Place::Through for lent captures, flips EK::Pass(view=true) -> false (`move_in`: "R05.5.3 move a held local into the result at its last read"), appends backing locals (`keep_result`), sets f.lent, f.ret, f.region item type. Output: LendSig per fn {params, modes, ret, yields} with marks; link keys instances by these (FuncKey::Lent, f.lent shapes).
- It has its own: Last (last-use), fixpoint (`while fr.storage_changed { revisit }`), held-params set (Cx::lends), packs, items, moved_in. So last-use/move decisions exist in FOUR places: lend.rs::move_in (generic, Pass->value), check/moves.rs (errors), lower.rs::mark_moves (post-link), drops.rs.
- "A recursive cycle of fns settles as the answers' least fixpoint" -> LendSigs query has cycle semantics.
- Flow-INsensitive: a local's type gets the union of marks of every value assigned (storage_changed => revisit whole body). So "var owned on one path, lent on another" becomes lent-typed everywhere or forces representation change. This is where mixed variables are decided today, by type.
- DEBT (major): lent-ness is encoded in TYPES (Ty::Lent inside struct type args = "lent parts"), so (a) instances multiply by lent shape, (b) every later stage must strip/compare marks (strip_lent, unlent, mark_lent, has_marks, independent_slot, bind_field, field_ty on Cx), (c) decisions are per-type not per-use. Decision 766 says keep lends out of types; code does the opposite. This is the biggest structural debt seen so far and RFC 0005 code doc must treat "remove Ty::Lent marking" as a prerequisite workstream, not a footnote.
- Cx methods used here not in inputs.rs trait listing: strip_lent, independent_slot, bind_field, field_ty -> check where defined (maybe a second trait).
- lend.rs 330-545 (now fully READ): region_item (walk item takes callee's yields marks), target() for Trait calls rebinds self_ty/tr_args/targs with marks (so TRAIT IMPL SELECTION is keyed by lent marks: trait_storage, impl_shape), lent_targs: per call, for each arg computes `lent_shape(decl, argty, owned)` into FnRef.lent[i] (callee instance keyed by the lent shape of each read arg!) and `rebind(param, argty, &mut targs)` (type args gain marks); a held Param arg placed in a place makes targ = Ty::Lent(T).
  => Every call site's callee identity (FnRef.lent, targs) depends on lend marking. That is why link has FuncKey::Lent / lent_copy. Removing lent-from-types touches: FnRef.lent, Target::Trait self_ty, LendSig, LendSigs query + cycle fixpoint, Cx::{lent_shape, rebind, strip_lent, independent_slot, bind_field, field_ty}.

## lend/group.rs (91) — READ
- mark_group / mark_top / signature / lent_copy. `lent_copy` clones a fn body under key FuncKey::Lent(id, lent_id(shapes)) with param locals retyped to lent shapes => a fn body is DUPLICATED per lent shape of its read params (pre-link). signature(): re-marks the whole group to get a LendSig (skips when ret/yield has no struct slots, to avoid query cycles).
- DEBT: per-lent-shape body copies (extra instances, extra compile work, and each copy is re-marked). Exists only because lent-ness lives in types.

## lend/shape.rs (209) — READ
- mark_lent, combine, lent_shape/lent_marks, strip_lent, field_ty, independent_slot, bind_field, merge_marks, rebind, has_marks, field_layout. Struct types carry EXTRA type args past declared arity = per-field "layouts" with lent marks ("After ownership, a struct type can carry one layout per field after its declared arguments").
- DEBT: 209 lines of type surgery whose only purpose is tracking which nested slot of a struct is a borrowed pointer vs owned. Struct types with hidden trailing args are a representation hack: every consumer must know to take(struct_arity). Impl selection must strip. This is the "lent parts" mechanism (ownership.md 3b.1/3d).

## lend/yields.rs (117) — READ
- borrow_views: special case — generator whose item is an index-view struct over a Param source, every yield is "let tmp = call(Pass(param,...), ints..); yield tmp" => flip Pass view=true and Hands::Owned -> Hands::Lent. Pure SHAPE MATCH keyed on Cx::index_view (a std role). Comment admits "retaining it still copies the backing storage".
- DEBT: pattern-specific recovery inside ownership, for one std shape.

## lend/bindings.rs (85) — READ (prototype file, uncommitted on main? -> it is part of my working tree; check git status)
- binding_field (Copy of Field/Variant chain rooted at non-temp local/global) + Bindings {candidates, owned, relays, indexed}: flow-insensitive "local is lent iff EVERY definition borrows", relays via `let y = x` copy. Sets f.lent[l].
- This is the fifth derivation of lent-ness, by shape; to be replaced by kinds.

## lend/storage.rs (284) — READ
- keep_result: on revisit, a `let l = call()` whose slot type gained lent marks but whose value is owned gets a hidden owner local + MakeStruct view built field by field (EK::Lent for borrowed fields, EK::Move for the rest). record_view. trait_storage (impl equations), inputs, mutated, stored_at (propagate marks from a write back to the owning binding's type through fields; sets storage_changed), initializer, value (push marks backwards into constructors/struct literals/local sources), constructor (flips moved_in Pass back to view=true "keep that source in place for the lifetime of the slot").
- This is BACKWARD TYPE INFERENCE OF LAYOUT: a later write of a borrowed element into a container changes the container's type, which is propagated back to its initializer, which may turn an earlier move back into a view and add a hidden owner. Done by whole-body re-walk until no change.
- DEBT (major): (1) decision made, then undone (move_in then constructor un-moves) inside one pass; (2) representation (which slots are pointers) is chosen per VARIABLE TYPE by dataflow over the body, so a container is "a list of borrowed rows" or "a list of owned rows" as a type; mixed use forces the borrowed layout + owners; (3) the record_view MakeStruct rebuild field by field is the "struct rebuilt from parts" copy producer class I measured (~20% of made copies) — confirm by census later.
- Interaction with RFC 0005: if a container element can be either owned or lent, the per-type layout approach is the existing answer to "mixed", at container granularity. RFC must say what replaces it: containers of lent elements stay a TYPE-level fact (a List<lent Row>) — that IS legitimately a type property (the element slot is a pointer). So "remove lent from types" cannot be total: lent ELEMENT/FIELD slots in aggregates need a representation. What can go: marks on locals/params (Ty::Lent at top level), FnRef.lent shapes for read params (a read param is a view regardless), and body copies per shape. NEED TO RE-READ decision 766 + ownership.md 3d precisely before claiming.

## check/mod.rs (224) — READ
- body(): Moves then Keep then conflicts (my prototype passes w.transfers to Keep — not on main). returns_lent() runs Keep AGAIN for lambdas (second full run of the loan walk per lambda). Helpers: Var {Local, Global}, root, modes, intr_modes, read_sites, named, parts, is_compound, moves_whole, whole.
- moves_whole: `Copy|Move|Pass(_, false, _)` of a whole variable = "this moves" — the move rule is: a by-value read of a whole owned variable.
- 3 more exhaustive EK matches (read_sites, named, parts).

## check/moves.rs (HEAD version, ~634 lines; working tree has +92 prototype lines: Transfers) — READ (HEAD)
- `Moves`: forward dataflow over structured IR. State `Moved = Map<Var, Taken{Whole(site) | Fields(path->site)}>`; branches() clone+merge; lp() loop fixpoint with report off then one reporting walk; Exits for break/continue; `dead`.
- `lent: BTreeSet<usize>` = params not Mode::Own + captures + lent walk items (inserted at Region). NO knowledge of lent LOCAL bindings (let row = rows[i]) -> that is why `let x = arg; let y = x` gives false E0608 and why moves of lent locals are "moves".
- movable(v): non-temp, not in lent, stores. take/take_whole (whole owned var read by value into binding/field/return/Own arg => moved), take_path (field path moved into a struct field), refills (assign to field restores), read() => E0608 use after move. alias: temps standing for copied variables.
- Also carries closure machinery: fx (Conflicts), caps, pending => E0607 moved while captured.
- Events: ev!(Own, Debug, "move"/"move path") — the decisions ARE computed here with site ids; they are only logged, never returned. => The transfer record RFC wants is literally these two ev! sites.
- DEBT: (1) result discarded (only errors). (2) lent set is its own notion, disagrees with Keep and lend.rs. (3) site-keyed: moves are identified by Expr.site (u32 source site), and site==0 falls back to `near` — sites are NOT unique per IR node (synthesized exprs have site 0) so site is not a usable key for "which node moved" -> confirms RFC: decision must live in the node (rewrite EK) not in a table.
- Structure is sound and small; a good base for the unified walk (it already has join/fixpoint/exits).

## check/unequal.rs (51) — READ. `if i != j` proves two locals unequal (for cell disjointness). Shape match on Intr with two Copy/Pass locals. Fine, small.

## check/conflicts.rs (794) — READ
- `Conflicts`: THIRD walk inside check (after Moves, Keep). Closure/call access conflicts R05.10.3/4/14, R10: a call = one access to everything it touches incl. closure captures; E0601/E0604 family (USED_WHILE_LENT, LENT_TWICE, USED_BEFORE_SET).
- Has its own place model `Pl {var, path: [Field(i)|Key(i64)]}` + overlaps(), pl_open/pl/base; `Touch {reads, writes}`; vals: what each variable's closures touch; held/lent region stacks; cells (lender cells), ne (unequal pairs), pending (globals not yet initialized -> USED_BEFORE_SET).
- NOT flow-sensitive like Moves: If/Switch just walk both arms with same state; Loop "forgets" assigned vars. Different join discipline from Moves (clone+merge) and Keep (Flow).
- `Pl` is reused by Keep (pub(super)) => this is the closest thing to a shared Place/Path abstraction. moves.rs has a separate `field_path` (Var, Vec<usize>) with its own prefix logic. Two path models in one crate.
- Moves embeds a Conflicts (fx) for reach; bound_touch/call_touch construct a fresh Conflicts per query (clone of vals each time) => quadratic-ish allocation pattern in the checker itself (compile-time cost; measure later).
- 3 more exhaustive IR walkers (uses_in, uses_of, expr).
- DEBT summary for check/: three walkers (Moves, Keep, Conflicts) x three state/join disciplines x two path models. None returns facts.

## check/conflicts/debug.rs (70) — READ. debug(x) must change nothing (Rtrace.4). `hoisted` map follows temps back to calls. Keyed on Role::Debug. Not ownership proper — a purity lint living in the ownership crate because it needs Touch. Fine; could move next to effects later.

## check/conflicts/reach.rs (132) — READ. `Reach {globals: Touch, caps, calls, callbacks}` = body effect summary (what running a body reads/writes outside it) — a per-body FACT (in BodyFacts). body_touch resolves transitively through facts with a Visited set keyed by (FuncKey, member sets). This is the existing, working model of "per-body facts read by callers" (decision 808) — the template for ownership facts.
- Note: effects summary is recomputed by walking facts at every call (no memo across calls within a body) -> compile-time cost candidate.

## check/conflicts/cells.rs (199) — READ. R05.8.2 two cells of one container: Cell {of: Pl, key: Lit|At(var)|Unknown, writes}; lend_cell (E0601 family unless keys proven apart by `ne`), twice_in_call (R05.8.1), assigned(). Index disjointness proof is only: literal keys or `if i != j` on two plain variables. Simple and predictable. Another reader of EK::Pass as "heap place passed = read for the call".

## check/keep.rs (HEAD, 796; working tree +33 prototype) — PARTIAL: read non-blank lines 1-330 of HEAD version; CONTINUE from non-blank line 330 (`git show HEAD:crates/cpl-own/src/check/keep.rs | rg -v '^\s*$' | sed -n 330,760p`)
- `Keep`: the loan walk (R05.7). Src {Caller(param), Local, Global, Temp, Static, Caps(Var)}; Srcs = set. Life {depth} = block depth (decision 760: storage dies with its block; no destructor order).
- State (20+ fields): life, loans: Map<Var, Loan> ("what each variable's value borrows from; absent when it borrows nothing") <- THIS IS the binding-kind map (owned = absent, lent = sources); relent: Set<Var> (bindings holding a lent value, cannot write through, R05.3.8); pending writes (write to a source not yet followed by a use of the lent value => E0602 when used); walks; fn_vals (Touch per var, duplicates Conflicts.vals); read_at; cells; via; moves: Set<u32> sites whose write is a move out; seen (occurrence counts); loops: Exits<Flow>; gone.
- Flow-sensitive: paths() clones Flow, joins; turns() for loops; Flow::join in live.rs.
- store(): checks a lent value is stored only where every source outlives the storage (Life depth compare) -> E0603-family via kept(); set() logs ev!("lend.born", var, srcs, whole) — again the decision is logged, not returned.
- So Keep.loans + Keep.relent already ARE "kinds" (flow-sensitive, with sources). Moves.lent is the poorer duplicate. Confirms code-doc plan: grow Keep's Flow into the shared kinds state; Moves reads it.
- keep.rs HEAD non-blank 330-520 READ: set() logs lend.born/lend.dead; whole assign replaces loan, partial write merges. ret(): return-source rules (E0603: Caller needs `lends`; Local/Temp dies; lambda returns_lent). kept(): store-outlives messages. expr(): Inject/Widen -> owned_slot; Call -> args(ms, ret), cell_writes, owned_args. given(x): Pass of non-plain => held(p) else value(x). args(): for Mode::Own args: moved_out(x), srcs = given(x); a borrowing value given to an owning param must be stored into a Lend arg or the result, else error "this parameter takes ownership, but the value borrows ..; pass a .clone()".
  CONTINUE keep.rs at HEAD non-blank line 520 (sed -n 520,760p).
- keep.rs HEAD non-blank 520-640 READ: held(p) = loans of root var (Static for a global seen from a fn); view(p) = held(p) or else the place's own Src (Temp / Caller(param) / Local / Global / Static). **value(e) -> Srcs is THE R05.3.6 TABLE in code**: plain => plain_lends; `Copy(p) if lent_root(p)` => view(p) (heap read of a caller-lent param is a lend); EK::Lent(Field) reads `crate::lend::has_marks(&f.locals[l])` (so Keep depends on lend.rs TYPE MARKS already applied to the body => ordering dependency: marking runs before check); Copy/Move/Lent => held(p); Pass(p,false) if copy_of(p) => copied(p); Pass local not lent_root => held (whole binding passed on moves or re-lends); Pass/AddrOf => view(p); MakeStruct = union of fields; MakeClosure = captured + lent_globals; Call: generator => lent_by(all args), declares_lends => lent_by(lends(f)), else called().
  On main, `Copy(p)` of a LOCAL's field falls to held(p) = what the local borrows (nothing if owned) => field read of an owned local is treated as an owned copy. That single arm is the checker gap behind the biggest copy bucket (my prototype changes it via binding_field).
  CONTINUE keep.rs at HEAD non-blank line 640 (sed -n 640,760p), then keep/live.rs (HEAD), keep/{cache,region,caps,holds,fn_lends}.rs, lower.rs, pointers.rs, drops.rs.
- keep.rs HEAD 640-760 READ => keep.rs (HEAD) FULLY READ. lent_by (result borrows named args; a fresh heap arg => Src::Temp), yields_lent, walk/walk_body (live::Walk {at, cell, bound, writes}), names.
  Prototype diff vs HEAD in keep.rs (+33): transfers field, binding flag in loan(), binding_field use, moved_fn. Not final.

## check/keep/live.rs (HEAD 737; tree +42 prototype) — PARTIAL: HEAD non-blank 1-150 read; CONTINUE at 150
- `Loan {sources: Srcs, places: Vec<Pl>}` (a lent value's lifetime sources + the places it freezes; merge = union). `Walk {at, cell, bound, writes}`. `Wrote {site, src, at: Pl}` = a write to a source awaiting the lent value's next use (E0602 fires at that use => NLL-style "lend lasts to last use", R05.7.6).
- `Flow {loans, fn_vals, pending, relent, via, gone}` = the per-path state with join() (union everything) and end_turn(scoped). THIS is the flow-sensitive kinds state; join = union of loans means "lent on either path => lent" (Mixed = loans nonempty on some path but not all is NOT distinguished: after join you cannot tell owned-on-one-path; Holds::Mixed needs join to record 'maybe owned').
- occurrences(): counts names per var (binds + uses) — another walker.
- live.rs HEAD 150-260 READ: cell() shape match for lender cell p[k]; flow()/set_flow() move 5 maps in/out of Keep by mem::take (Flow is a detached copy of Keep's fields, not a field itself => awkward); turns(): loop fixpoint (head.join(back) until stable; breaks joined at exit; end_turn drops loop-scoped vars) — same algorithm as Moves::lp, written separately; assigned(): order = live_uses, moved_out, rebind/bind_fns or used+through, wrote(pl), relends.
  CONTINUE live.rs at HEAD non-blank 260.
- live.rs HEAD 260-400 READ: live(s) collects the statement's own uses (Use::Read/Write/Call/CallValue via conflicts::uses_*) then live_uses: used(v) for every named root, then wrote()/read()/call_effects(). call_effects builds a fresh Conflicts per call (call_touch) => transitive callee writes become wrote(place) with via_fn. bind_fns likewise builds a Conflicts per Let/Assign (bound_touch clones fn_vals).
  **moved_out(e)**: `moves_whole(b, e)` (shared helper in check/mod.rs) filtered by "v has no loans" => records site in Keep.moves and treats the move as a write of the whole var. So Keep RE-DERIVES "is this a move" with a different predicate than Moves::movable (Moves: non-temp, not in its lent set, stores; Keep: moves_whole shape + not in loans). Two predicates, must agree, nothing asserts it. (My prototype's Transfers was the patch for exactly this.)
  CONTINUE live.rs at HEAD non-blank 400.
- live.rs HEAD 400-550 READ: cut_cell; views_of (which Pl a loan freezes: the named places rooted at each source var, or through an existing loan's places, else whole var); loan(e, uses) = Loan{sources: value(e), places: views_of(..)} (+cut_cell for reads_key fns); scoped() = vars whose every occurrence is inside the loop body (compares occurrence counts!, recomputed per loop => O(body) per loop, nested loops quadratic); walked(); used(h): fires E0602 for first pending write ("moved"/"written" chosen by Keep.moves.contains(site)), label from read_at; place_name; reads().
  CONTINUE live.rs at HEAD non-blank 550 to end (~700).
- live.rs HEAD 550-end READ => keep/live.rs (HEAD) FULLY READ. through(v): write through a relent binding => E0403 (MUT_OF_IMMUTABLE) — and a special case keyed on `d.index_view(struct id)` for spilled range views (lowering artifact leaking into the check). wrote(at): error inside a walk/cell of it; else queue Wrote on every holder whose loan places overlap (filters: temps, closures, via_fn+holds_fns) — O(#loans) per write. relends(): via map. read(): R05.7.7.
  Model summary: lends are NLL-like (live until last use) implemented lazily: writes queue `pending`, a later use of the holder raises E0602. No explicit liveness computation => "last use" is implicit here, explicit in lend.rs move_in and lower.rs mark_moves (different algorithms).
  Prototype diff in live.rs (+42): transfer-aware moved_out. Not final.

## check/keep/region.rs (117) — READ. cell_writes (R05.2.4: generic value copied into a cell through a mut arg carries its views; gated on `lend::has_marks(targs)` — checker reading type marks again); lender() (cell sources = Lend args named by `lends`; owners if type has marks or fns); region(): item var born at depth+1; plain item borrows nothing (R05.9.2); lent item => relent + loan; Temp src mapped to the item var; walk_body.

## check/keep/holds.rs (140) — READ. **Key file for binding kinds.**
- plain_lends: plain "entry" hits (Role::Entry/Option) still keep source lent (R07.9.11) — role-specific.
- lent_root(p): root is a non-Own parameter. mut_root. copy_of(p). copied(p).
- rebind(v, e): `relent` += v when e is heap and lends_value(e). lends_value: Copy/Pass(p) => lent_place(p); or Call of reads_key / declares_lends returning index_view.
- lent_place(p): root in relent; Local => lent param (not mut); Global => not main; **any Field/Variant/Slot/.. of a non-temp binding => true**.
- => INCONSISTENCY (root of the checker gap): `relent` (R05.3.8 "owns nothing, can't write through") says `let s = t.name` IS a lent binding, but `value()`/loans (R05.7 sources, what a write must wait for) says it borrows nothing when t is an owned local. Two sets answer "is this binding lent" inside the same walk and disagree. Lowering then sees neither and copies. The unified Kind must be one value: Lent{sources, places} => derives both "can't write through" and "freezes sources".

## check/keep/cache.rs (95) — READ. returned(e); R05.10.9: a `-> lends` method may not lend a @cache field of its receiver (BAD_PROJECTION). field_of place walk. Narrow, fine. (Sibling of top-level cache.rs R05.10.12: two @cache rules in two files/walkers.)

## check/keep/caps.rs (140) — READ. capture(p) => Src::Caps(var) (closure uses captured var in place, decisions 768/784); called() = what a call result with no `lends` borrows = moved_in (what Own args bring) + fn_caps; uncaptured(); param_of; makes_closure (walker); captured().
- Note Srcs flow THROUGH calls by signature only: Own args' sources flow to result; `lends` names args. No callee body inspection => per-body, signature-driven, compositional. Good property to keep.

## check/keep/fn_lends.rs (147) — READ (tail globals_named not shown; small). lends_fn(t) (Ty::Fn with Ty::Lends result, or set member / closure with lent_result fact), set_lends, lent_globals (facts.names / facts.walked), lent_call, owned_slot (lending lambda can't fill an owned-result fn type), owned_args. Consumes BodyFacts (lent_result, names, walked) => the fact/fixpoint infrastructure across bodies exists (LentResult query).

### keep/* overall
- Keep = ~2,170 lines (keep.rs 796 + live 737 + 5 small). Correct-by-accretion: each R05.x rule is an extra field or filter (relent, via, cells, fn_vals, via_fn, moves, seen, read_at). 12 pieces of state; 6 are in Flow.
- It is the most complete model of the spec and the natural base for the single analysis. Needed changes: (a) one Kind per var = Owned | Lent(Loan) | (join) Mixed, replacing relent + loans; (b) take Moved state from Moves into the same Flow, deleting Keep.moves/moved_out and Moves.lent; (c) output: rewrite reads in the body (Use -> View/Lend/Move/Copy) at the points where value()/moved_out()/args() already classify them; (d) explicit last-use (liveness) instead of lazy pending-only, since "lend whose owner is finished becomes owner" needs it.

## lower.rs (HEAD 475; tree +? prototype) — PARTIAL: HEAD filtered lines 1-230 read; CONTINUE at 230 (`git show HEAD:crates/cpl-own/src/lower.rs | rg -v '^\s*$' | rg -v '^\s*\| (EK|Stmt)::' | sed -n 230,420p`)
- Post-link, per instance, over CTy. "Legality was decided before link, so this never rejects".
- `Callee {lends, params: [(Mode, viewed, CTy)], hands}` read from the callee's LINKED body: `lends` = whole-program least fixpoint over instances (`pointers::returns_lent`), i.e. "does this instance return a value lent from its read params" is RE-INFERRED after link from body shape, although the signature's `lends` clause + check already decided it. `views(f)` = which params the callee reads in place, inferred from the body.
- lower_one pipeline (7 passes, each a full body walk): pointers::keep -> Settle.block (each EK::Pass => view or read) -> steer::hand_places -> views() -> lent::mark -> move_exchange -> drops::place -> mark_moves.
- move_exchange: exact-shape match of a 4-statement body `(a,b)=(b,a)` on two mut params to turn copies into moves. Pure shape recovery of one idiom (swap) — should fall out of general move rule (reads before writes, both refilled).
- mark_moves: movable(l) = not lent param, !f.is_lent(l), !plain, not CTy::Ref, not addressed; `Last` (drops.rs) gives last reads per stmt; moves_expr turns Copy -> Move at last read. This is last-use analysis #3 (after lend.rs move_in, Moves) on post-link IR.
- Cross-instance dependency: lowering instance A reads Callee facts of B derived from B's linked body => OwnLower of A depends on link bodies of callees, not signatures. Incrementality + ordering cost.
- lower.rs HEAD 230-end READ => lower.rs (HEAD) FULLY READ.
  - moves_expr: only `EK::Copy(Place::Local(l))` whole-local at its last read becomes Move; fields/variants never move here (a field read is always Copy => deep copy unless a later opt pass recovers). Args to kept params are skipped.
  - views(f): param viewed iff Mode::Read && body never sets it && not plain — re-derived from body (`sets`), although Mode::Read already means "caller lends" in the spec. (What is a Read param that the body sets? to verify: R-rule for assigning a read param = local copy? => hidden copy source.)
  - **Settle** = where undecided reads become copies: `EK::Pass(p, true)` in arg position => Arg::View(p); EVERY other `EK::Pass` (view=false, or not directly an arg) => `EK::Copy(p)`. Post-lowering Copy of a heap place = deep copy at runtime unless mark_moves flips a whole-local last read. So the rule in code is "default = copy; view and move are recovered special cases" — the inverse of decision 767 ("default = lend/move; copy only when written"). This inversion is the core of the debt.
  - Settle.block: `Let(_, Pass(_, view=true))` statement is DROPPED (continue without push) — presumably pointers::keep already aliased the local; TO VERIFY in pointers.rs.
  - Region args in a suspending generator with unstable place => spilled into a fresh local with a Copy (hidden copy for generator entry values; decision 813 area).
  Prototype diff in lower.rs: small; not final.

## pointers.rs (494) — PARTIAL: filtered lines 1-250 read; CONTINUE at 250 (`rg -v '^\s*$' crates/cpl-own/src/pointers.rs | rg -v '^\s*\| (EK|Stmt|Place)::' | sed -n 250,470p`)
- Header says it: "Ownership's lent verdicts, carried into the instances' types" — but it does not carry verdicts, it RE-INFERS them post-link from body shape:
  - returns_lent(f): every return is a read through a lent slot under a param / a cell (RawGet, Place::Slot) / a lending call given only read params / a binding of those. Whole-program fixpoint in lower(). CLONES the body (`f.body.clone()`) just to iterate returns mutably; uses() also clones the block (`b.to_vec()`), window() calls uses() per statement => quadratic compile-time work per candidate local.
  - views(f): which locals become pointers (CTy::Lent): set once, never written/lent after, from Copy through a param's lent slot or lending call built only from params' places, or lent_binding (source not addressed, not disturbed within `window` = the single-block stretch from let to last use; requires let and ALL uses in one block).
  - keep(): rewrites local types to CTy::Lent, return exprs to EK::Lent, ret type to CTy::Lent.
- This is the "pattern match guess" lowering that fails often (single block, set once, param-rooted) => falls back to deep copy. It is view-inference #4 and return-lend inference #2 (check has `lends` + LentResult).
- Everything it decides is knowable pre-link from Keep (loans with sources) + signatures. Candidate for deletion once binding kinds are written into the IR; CTy::Lent for locals/returns then comes from the decided node, not inference.
- pointers.rs 250-end READ => pointers.rs FULLY READ.
  - views(): candidates = Let bound exactly once, not touched (assigned / LendOut / region var / AddrOf / Lent / Arg::Lend), not plain, not already CTy::Lent. Any `var` reassigned, any binding lent mutably, any binding in a different block from a use => not a view => copy.
  - At: rewrites view lets to EK::Lent, roots places at views through Place::Through; hoists lending calls into a CTy::Lent temp; **`EK::Move(q)` of a view local => EK::Copy** ("a pointer binding is its source's: taking it whole copies it") => a deep copy is manufactured here when a lent binding is stored somewhere (should be a checker error asking for .clone(), or a move if the source is dead).
  - Has its own scan/scan_exprs walkers (partial, with `_ => {}` catch-alls => silently skip new IR variants, unlike the exhaustive ones elsewhere).
  - Note the wildcard `_ => {}` arms: at least 10 in this file; risk class: new Stmt/EK variant silently ignored by view inference.

## drops.rs (HEAD 603; tree has prototype edits) — PARTIAL: HEAD filtered 1-210 read; CONTINUE at 210 (`git show HEAD:crates/cpl-own/src/drops.rs | rg -v '^\s*$' | rg -v '^\s*\| (EK|Stmt|Place)::' | sed -n 210,430p`)
- place(): owned[l] = !is_lent(l) && not mut param && stores(ty) — **static per-local** release decision (whole body) => a local that is lent on one path and owned on another cannot be represented => forces "always owned" => the deep copy at `var best = rows[0]`. This is where Holds::Mixed + flag must land (f.drops + per-local flag).
- calm[l] = owned && !addressed. Placer: hoist, overwrite (release old value before/after computing new), Stmt::Expr of a storing value => temp + Drop.
- lent_vars(): region vars lent when target is a value or a lending instance (4th source unioned in lent.rs).
- **expand_calls / expand_calls_by / member_call live here** (closure call expansion for canonical bodies; `pub`, used by link canonicalize) — unrelated to drops; misplaced module (cohesion debt).
- drops.rs HEAD 210-330 READ: overwrite (calm && !reads => Drop then set; else temp, Drop, Move, Drop temp); temp/held; hoist; **Placer::args re-decides view-vs-copy AGAIN, after Settle**: `Arg::View(p)` given to a param the callee does not view => rewritten back to `Arg::Value(EK::Copy(p))` (site 0!) = DEEP COPY when callee's body "sets" its read param or owns it; and `Arg::Value(Copy(p))` to a viewed param => Arg::View if no later operand can write it, else copied into a held temp. So a call argument's final form is decided by (1) lower-stage/checker Pass flag, (2) lend.rs move_in/constructor, (3) Settle, (4) Placer::args using the callee's inferred `views`, (5) mark_moves. Five stations.
  CONTINUE drops.rs at HEAD filtered 330 to end.
- drops.rs HEAD 330-end READ => drops.rs (HEAD) FULLY READ. item() spills into held temps with synthesized `EK::Copy(Place::Local(t))` site 0 (relies on mark_moves to flip to Move; if it doesn't => copy of a temp). needs/arg_needs/spills/reads (reads clones the expr to visit places). 3 unit tests on Placer shapes (only unit tests seen in cpl-own besides conformance).

## (cpl-ir) last.rs (205) — READ first 120 filtered lines (core). `Last`: backward liveness over structured IR, generic over IrStage (works pre- AND post-link). Statement-granular: "a statement that names the local once, after which no path reads that value again"; compound heads never last; whole locals only (no field paths). cycle() for loops/regions. Uses clone of sub-statements (`Stmt::Expr(c.clone())`, `s.clone()` for region head) => allocation-heavy; count() recomputed recursively (quadratic on deep nesting).
  => This is the one reusable liveness. Used by lower.rs mark_moves (post-link). lend.rs move_in has its own. Moves/Keep have none (lazy). Unified analysis should run `Last` (extended to field paths) once on the generic body.

# ===== cpl-own: ALL 30 FILES READ (8,841 lines) =====
