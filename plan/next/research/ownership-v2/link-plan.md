# Plan 2: link

Scope: `cpl-link` (5,238 lines) and the driver files that run it (`linked/per.rs`,
`lower.rs`, `canon.rs`, `opt.rs`, `reach.rs`, `staged.rs`, `reached.rs`, `found.rs`).
Designed from the code. (verified) means read in code; (inferred) is my conclusion.

## 0. What link is and what is wrong (verified)

Link is a partial evaluator. It takes a generic lowered body and a key (type arguments,
closure sets, check mask) and produces a concrete body. Along the way it substitutes
types, decides compile-time branches (`if T: Trait`, kept checks), resolves trait calls
through the shared solver, picks representations (ranges become `Int`, lent slots,
struct layouts), works out which closures each fn value can hold, unrolls field walks,
and threads hidden domain sizes. That is a legitimate stage. It is not a second checker:
it calls the checker's impl search through `LinkInputs::impl_for`.

The debt is in how it is organised:

1. **Two pipelines.** Ordinary builds run a per-instance query chain (instance, grown,
   needs, threaded, lends, views, owned, canonical, optimized). Trace builds,
   `--opt-limit` and optimizer debug logging run a separate whole-program path through
   ownership lowering, canonical form and the optimizer. Turning on a log level changes
   which implementation runs, and `--opt-limit` bisects the path production doesn't use.
2. **Instances depend on the job.** Per-instance answers are keyed `(LinkCtx, InstKey)`
   where `LinkCtx` holds the root, build settings and run context. A std fn at std types
   is remade per program unless a runtime flag (`reads_job`) routes it to a shared home.
   `Instance.top` stores the number of top-level globals, and callees are job numbers.
3. **Every job stage copies the program.** Link, ownership lowering, canonical form and
   optimize each build a whole `Program` by cloning every instance body and renumbering,
   even when every instance is cached.
4. **One mutable object.** `Linker` plus the 20-field `Making` (its comment calls it
   interim) mix type decisions, construction, caches filled as side effects (layouts,
   const types, names), errors and growth records.
5. **Link and ownership form a loop.** Link sees a concrete receiver layout, asks the
   driver for a "lent copy" of the generic fn for that shape, the driver re-marks and
   re-lowers it, and link links the result. Lent marks are also re-derived call by call
   (`take_arg_marks`) because the checker solves type arguments without them.
6. **Failures are internal errors.** A missing impl, an unresolved type-level value or a
   domain whose declaring body wasn't reached is pushed as an internal message. The real
   language limits found here (instance growth past 400, a type holding itself through
   fn values) are reported without the chain of instantiations that caused them.
7. **Library errors depend on reach.** A std body's type error is reported only if link
   reaches it, so link is on the diagnostic path.
8. **Two type languages with conversions both ways** (`Ty` and `CTy`, `to_lookup_ty`,
   `fit_cty`), and the check mask sits in every key and every linked type's closure set.

## A. High-level design

### A1. Three layers with one direction
| Layer | Key | What it does | Depends on the job? |
|---|---|---|---|
| **Specialize** | `InstId` | Pure function from a generic body and its key to one concrete body with symbolic references | No |
| **Solve** | `InstId` or global | Closure-set growth and lent-shape fixpoints, as least-fixpoint queries | Only for globals the program's top level writes |
| **Assemble** | job | Reachability from the entry, numbering, global slots, trace wiring, whole-program finite checks | Yes |

Nothing in Specialize or Solve reads a job. Assemble never edits a body.

### A2. Instance identity
`InstId` is an interned `InstKey { func: FuncKey, targs, sets, opts }`.
- `func` is an `ItemId` from plan 1, or a lambda, const or lent variant of one.
- `opts` is the small set of per-instance build options (check mask, trace on or off).
  It is one field of the key, not a mask threaded through every type.
- There is no `LinkCtx` and no "home". An instance of a std fn at std types is the same
  answer in every program and can be persisted with the std artifact.

### A3. Symbolic references inside an instance
A specialized body refers to other things by identity: a callee by `InstId`, a global by
`GlobalId` (the item that declares it), a constant by `ConstId`, a closure set by
`SetId`. Numbers (function index, global slot) are assigned once, at assemble, in a side
table the backends read. So `Instance.top` goes, a body never has to be cloned to be
renumbered, and a program is an index of `InstId`s plus tables.

### A4. Typer and Maker
Split the `Linker` by what each half is allowed to touch:
- **Typer**: immutable context for one instance. Substitution, `Ty` to `CTy`,
  representation, static branch facts, dispatch through `impl_for`, set evaluation.
  Layout is a query `layout(CTy)`, not a cache filled on the side.
- **Maker**: owns the body being built: locals, frames, the list of references found,
  diagnostics. It asks the Typer and never the other way round.
The passes that run after a body is made (needs, threaded sizes, field walks) stay
separate per-instance queries, as they already are.

### A5. One ownership contract, no loop
Lent shape is a fact about an instance's types, so it is decided once, at the instance:
- The pre-link ownership check produces, per generic fn, a **lend summary**: which
  parameters and results may be lent, in terms of the fn's type parameters.
- Specialize applies that summary to the concrete types. A "lent copy" is just an
  instance whose `targs` carry lent marks. There is no call back into the driver to
  re-lower a generic body, and no `FuncKey::Lent` with an interned side table.
- Post-link ownership lowering reads the instance and its callees' signatures only.
This contract is shared with the ownership cleanup and must be agreed with it.

### A6. One pipeline
The whole-program path is deleted. Trace is an instance option (an instance made with
trace on has event points and references the trace instances it needs), so trace builds
use the same queries. `--opt-limit` and optimizer logging become options of the
per-instance optimize query.

### A7. Diagnostics
- A semantic decision that can fail for a user program is made by the checker per
  generic body and carried in the lowered IR. If link then fails to resolve it, that is
  a compiler bug, reported as an internal error with the instantiation chain.
- Genuine instantiation-time limits (growth, infinite types through fn values) are
  ordinary diagnostics at the call site that started the chain, with the chain shown.
- Every body of a library being checked is checked by the check command, not by reach.
  Link never decides whether a body's errors are shown.

### A8. What this buys
One implementation to debug. Instances shared across programs and persisted. Job
assembly proportional to what changed. A clear place for each new feature: a type rule
goes in the Typer, a whole-program property in Assemble.

### A9. Non-goals
No change to monomorphization as the strategy, to closure sets as the fn-value model, or
to the canonical form the backends read. `Ty` and `CTy` stay separate types; the plan
narrows the conversions to one module and does not merge them.

## B. Code-level plan

### Step 0: gates (about 2 days)
- Ratchets: `LinkCtx` mentions, `home(` calls, fields of `Making`, internal-error push
  sites in `cpl-link`, whole-program calls `cpl_own::lower(` and `cpl_opt::optimize(`
  outside tests.
- Differential test `paths_agree`: for every conformance program, the per-instance path
  and the whole-program path give byte-equal canonical and optimized IR. This pins
  today's behaviour before one path is deleted. Any difference found is a bug to fix
  first.
- Reuse test `std_instances_shared`: two different programs that both sort a list make
  the shared instances once.
- Baselines: link and assemble time for the largest corpus program, cold and after a
  one-body edit.

### Step 1: one pipeline (about 1 week)
- `cpl-driver/src/staged.rs`: remove the branch on events, `opt_limit` and log level.
- Trace: move `events.rs` insertion to the per-instance `instance` query under
  `opts.trace`; the trace wave in `linker.rs` becomes ordinary callee references.
- `--opt-limit n`: the job computes which (instance, pass) pairs run from the stable
  instance order and passes a per-instance pass budget into `optimized_instance`.
- Delete `cpl_own::lower` (whole program), `canonical` (whole) and `cpl_opt::optimize`
  once unused, keeping their tests by pointing them at the per-instance functions.
- Gate: `paths_agree` was green before deletion; trace and `--opt-limit` cases pass.

### Step 2: job-free keys (about 2 weeks; needs plan 1 step 5)
- `cpl-link/src/table.rs`: `InstKey` gains `opts`; `checks` leaves `CSet` members and
  `Env`. Intern to `InstId` through the db.
- `linked/per.rs`: queries keyed by `InstId`. Delete `LinkCtx`, `home()`, the
  try-shared-then-job pattern in `reached.rs`, and `reads_job`.
- The only job-dependent inputs are closure sets of globals the top level writes. Make
  that explicit: `global_set(GlobalId, slot)` is a query keyed by the global; an
  instance that reads it depends on it by value.
- `taken.rs`: the up-front "take" of sets and domains from all root bodies becomes
  per-body summaries (`SetAdds` already comes from the checker per body).
- Gate: `std_instances_shared`; early-cutoff test "editing one program body remakes only
  instances whose generic body or key changed".

### Step 3: symbolic references and assembly (about 2 weeks)
- `cpl-ir`: `Target::Inst` carries `InstId` before assembly; `Place::Global` carries
  `GlobalId`. Add `prog::Numbering { funcs, globals, consts }` built by assemble.
  Backends and the verifier take `(&Instance, &Numbering)`.
- `cpl-link/src/instance.rs`: remove `Instance.top` and local callee tables.
- `cpl-link/src/linker.rs` becomes `assemble.rs`: reach from the entry over
  `Made.reached`, order, number, globals, `finite.rs` checks. No body edits.
- `linked/lower.rs`, `canon.rs`, `opt.rs`: delete the per-stage program rebuild loops.
  The job holds `Arc`s of per-instance answers.
- `main` stops being special: the entry module's top level is an instance like others.
- Gate: assemble time after a one-body edit drops to near the cost of the changed
  instances; IR dumps unchanged except for numbering being printed from the table.

### Step 4: Typer and Maker (about 2 weeks)
- New `cpl-link/src/typer.rs`: `Typer<'a> { inputs, env }` with `ty`, `shape`, `set`,
  `key`, `decided`, `chosen`. Moves in from `lib.rs`, `shapes.rs`, `sets.rs`,
  `dispatch.rs`, `doms.rs`. It holds no `&mut`.
- New `cpl-link/src/maker.rs`: `Maker { typer, out }` with the statement and expression
  building from `stmts.rs`, `walks.rs`, `rows.rs`, `consts.rs`.
- `Making` is deleted; its fields become `Maker` locals or `Typer` inputs.
- `layout(CTy)` and `const_ty` become db queries; `Caches` and `take_made` go.
- `to_lookup_ty` and `fit_cty` live in one module, `convert.rs`, the only place that
  goes from `CTy` back to `Ty`.
- Gate: ratchet "fields of `Making`" at 0; no IR change (byte-equal dumps).

### Step 5: the ownership contract (about 2 weeks; with the ownership cleanup)
- `cpl-own`: export `LendSummary` per generic fn from the pre-link check.
- `cpl-link`: apply it in the Typer when building callee keys; delete `lent_key`,
  `receiver_layout`, `take_arg_marks` as separate mechanisms, `FuncKey::Lent`, and the
  driver's `lent_copy`/`LentAsk` path in `reached.rs`.
- Gate: ownership conformance cases unchanged; ratchet on `lent_copy` at 0; the lend
  decision is made in two named places (summary, application) and nowhere else.

### Step 6: diagnostics (about 1 week)
- Classify every `errors.push` in `cpl-link` as bug or language limit. Limits become
  `Diag`s with a code and an instantiation chain (`InstId` parents recorded in reach).
  Bugs go through one `internal(chain, what)` function.
- `found.rs`: checking a library checks all its bodies; remove the "said after link
  reached it" path.
- Gate: a new conformance case per limit shows the chain; a fuzz run over std with
  random instantiations reports zero internal errors.

### Order and dependencies
0, 1, then 2 to 6. Step 1 has no dependency and removes the most risk, so it goes first.
Steps 2 and 3 need plan 1 step 5 (per-item bodies and `impl_for` by `Vis`). Step 4 can
run any time after step 1. Step 5 needs agreement with the ownership work.

### Rollback
Step 1 keeps the whole-program functions in the tree, unused, for one week before
deletion. Steps 2 and 3 change keys and IR references behind the `paths_agree`-style
byte-equal dump test, and each reverts as one commit series. Step 4 is a pure move.
Step 5 keeps the old lent-copy path behind the new one until the ownership cases pass
on both, then deletes it in the same step.

### Done means
- One pipeline; no `LinkCtx`, `home`, `Making`, `Instance.top` or `FuncKey::Lent`.
- An instance's answer is the same in every program that makes it.
- Job assembly clones no body.
- Every user-reachable link failure is a coded diagnostic with an instantiation chain.

## C. Confidence and open questions
- **High:** the two-pipeline problem, job-dependent keys, per-stage cloning, and step 1.
- **Medium-high:** symbolic references. It touches every backend's input type, so its
  cost is the least certain.
- **Medium:** the ownership contract. I read link's side and the driver's lent-copy
  path in full, but not `cpl-own`'s bodies in this pass. The contract needs the
  ownership owner's review before step 5.
- **Medium:** trace as an instance option. I read `events.rs` by signature only.
- **Open:** whether the check mask should be per instance at all. If checks were only
  per job, every instance would be shared across check settings, at the cost of one
  instance set per setting. I kept it per instance because the code relies on it.
- **Open:** estimates are mine and untested.

## D. Coverage
Read in full: `lib.rs`, `linker.rs`, `instance.rs`, `reach.rs`, `table.rs`,
`inputs.rs`, `taken.rs`, `shapes.rs`, `sets.rs`, `values.rs`, `dispatch.rs`,
`stmts.rs`, `doms.rs`, `checks.rs` (about 3,900 lines), and driver `staged.rs`,
`linked/per.rs`, `lower.rs`, `canon.rs`, `opt.rs`, `reach.rs`, `reached.rs`,
`found.rs`, `linked.rs`.
Signatures and comments only: `walks.rs`, `rows.rs`, `consts.rs`, `globals.rs`,
`named.rs`, `finite.rs`, `share.rs`, `canon.rs`, `events.rs` (about 1,330 lines).
Not read in this pass: `cpl-own`, `cpl-lower`.


## E. Revision after the full read

I have now read every file of `cpl-link` and the 3,650 lines of `cpl-own` that link and
lowering touch (coverage at the end). The three layers, the single pipeline, symbolic
references and the Typer/Maker split stand. A5 (the ownership contract) was too simple
and is replaced here. Where this section disagrees with A or B, this section wins.

### E1. Corrections

1. **Ownership has three phases, not two.**
   - Check, before link, per generic fn: errors only.
   - **Marking, before link** (`lend.rs`, `lend/{group, shape, storage, yields}.rs`):
     decides which values are lent and writes that into the generic body's types. Link
     then makes one instance per lent shape.
   - Lowering, after link, per instance (`lower.rs`, `drops.rs`, `pointers.rs`): inserts
     copies, moves, views, drops, and turns some bindings and results into pointers.
   A5 treated marking as part of the check. It is a separate inference with its own
   fixpoint over callee `LendSig`s, and it is the phase link's keys depend on.
2. **Lent-ness is encoded inside semantic types, in two ways.**
   - A lent value wraps its type argument in `Ty::Lent`.
   - A struct's type-argument vector carries a hidden per-field layout suffix, told apart
     only by index being past the struct's arity.
   This is the cause of `strip_lent` equality checks, `to_lookup_ty`, link's `fit_cty`
   (impl bindings refitted because impl lookup must not see lent marks), `FuncKey::Lent`,
   the `lent_copy` callback, and link keys depending on ownership. A5's "an instance
   whose `targs` carry lent marks" would have kept this encoding.
3. **Marking is bidirectional layout inference done by repeated forward walks** that
   mutate types in place, with carve-outs (a scalar short-circuit in `signature()`, a
   direct-`T`-result case, an `owned = decl == ret` case) and one std-shaped role.
4. **Calling through a fn value is expanded in ownership for ordering reasons only.**
   `drops.rs::expand_calls_by` turns a `CallValue` into a direct call or a switch over
   the closure set. It has no ownership logic. Link's `canon.rs` takes it as a callback.
5. **Representation sharing is a whole-program, first-seen-order step that lives in
   link.** `share.rs` maps each type to the first type with the same erased form, using
   a dummy `DomId` as a sentinel. Instances that differ only in domain identity or range
   bounds produce identical code, which the C++ pipeline later merges by comparing
   bodies and the C++ printer by comparing tokens.
6. **Domain facts enter an instance by loading another fn's body** (`doms.rs`,
   `taken.domains`), a hidden cross-instance input. Library-constant globals are
   numbered in first-read order (`consts.rs`). Both confirm A3.
7. **Events do not need the whole-program path** (read `events.rs` in full). They are
   per-instance rewrites plus origin numbering. The only blocker is that the program is
   recognised by the special `PROGRAM` module, which plan 1 step 1 removes.

### E2. Revised ownership contract (replaces A5)

**Types stay semantic through link. Representation travels beside them.**

- `Repr` is an interned tree of owned-or-lent per field path. A slot that cares has
  `{ ty, repr }`. `Ty::Lent` inside type arguments and the hidden suffix go.
- `InstKey = { func, targs, sets, opts, repr: ReprArgs }`, where `ReprArgs` says, per
  parameter and type parameter, whether the caller passes a borrow. `targs` never
  contain lent marks, so impl lookup sees plain types and `fit_cty` goes.
- Marking becomes two per-item queries in `cpl-own`:
  - `LendSummary(item)`: what the result and yields borrow from and which type
    parameters the fn stores. `LendSig` and `Callee` are its seeds. Least fixpoint over
    callees, as today.
  - `CallReprs(item)`: the `ReprArgs` each call site asks for.
  The order-sensitive part of marking (revisits, backing owners) stays inside one
  per-body fixpoint in the item query.
- Link applies `ReprArgs` when it specializes. `CTy::Lent` appears only there.
- Lowering after link keeps the parts that are the calling convention: `Settle` (pass to
  view or copy), callee-side `views`, `Placer::args`, and `returns_lent` with the result
  rewrite. Its optimizing parts move to plan 3's shared copy-removal pass:
  `mark_moves`, `move_exchange` (matches the exact four statements of a swap),
  `pointers.rs::lent_binding` (a fourth hand-written "source stable through the
  binding's window" proof), and `yields.rs::borrow_views` (one generator shape).

This is the largest and riskiest change in the plan. It goes last, with its own design
note and these gates: instance counts and the `storage_cost` work budgets do not
regress, and ownership conformance cases are unchanged.

### E3. Other design changes

- **One owner for defunctionalization.** `expand_calls` moves into `canon.rs`. Order is
  kept (after ownership lowering, which needs to see `CallValue` to spill the callee
  value). The callback through `canonicalize(p, expand)` goes.
- **Representation key per instance.** Specialize records `repr_key(inst)`, the key with
  domain identities and range bounds erased where the body doesn't observe them.
  Assemble merges instances with equal keys for every backend. `share.rs` moves to
  `cpl-ir`'s layout module with a real `Repr` key in place of the dummy `DomId`.
  Gate: the C++ identical-body merge and the printer's token-level merge find nothing
  more to merge on the corpus, or what they still find is listed.
- **Impl choice returns bindings link can apply.** `doms.rs::chosen()` calls
  `impl_for` then refits with `fit_cty`. With semantic `targs` the refit is unnecessary.
- **Domains are a keyed input.** `DomFacts(DomId)` is a query, replacing
  `taken.domains` and the recursive body load.
- **Stable impl references.** Plan 1 replaces positional `ImplIdx::Row(j)` with
  `ImplRef = Decl | Domain(DomId, TraitId) | Enum(StructId, TraitId)`. Link's inputs
  use it, so an instance's dispatch no longer depends on row order.
- **Row and walk rewrites stay in the Maker.** `walks.rs` and `rows.rs` are pure
  specialization. The malformed-shape `Msg::internal` sites in `rows.rs` join step 6's
  bug-or-limit classification.
- **Finite checks and constant initializers stay in Assemble** (`finite.rs`,
  `globals.rs`). `Growth::Capture` is a user-facing limit and gets a proper diagnostic.

### E4. Revised steps

| Step | Change |
|---|---|
| 0 gates | Add counters: `strip_lent` and `to_lookup_ty` call sites, `fit_cty` uses, instance count per corpus program |
| 1 one pipeline | Unchanged. Events become `evented(inst)` after ownership, with symbolic show targets and origins. Needs plan 1 step 1 for the entry-module test |
| 2 job-free keys | Adds `DomFacts(DomId)` and `ImplRef` |
| 3 symbolic references | Adds `repr_key` and the move of `share.rs` |
| 4 Typer and Maker | Unchanged |
| 5 defunctionalization owner | New, about 1 week: move `expand_calls`, delete the callback |
| 6 diagnostics | Was step 6, unchanged |
| 7 representation beside types | Replaces old step 5. About 4 weeks, in three landings: `LendSummary` and `CallReprs` as queries beside today's marking with a differential test; `ReprArgs` in `InstKey` with `Ty::Lent` still produced from it; then delete `Ty::Lent` in type arguments, the hidden suffix, `FuncKey::Lent`, `lent_copy`/`LentAsk` and `fit_cty` |

New total: about 13 weeks instead of 10. Steps 1 to 6 do not depend on step 7.

### E5. Decisions (settled by Ryan, 2027-01-01 20:34)
- **Step 7 is decided: do it.** Lent and owned move out of types.
- **`cpl-own` is being migrated by the Perf session.** Steps 5 and 7 and plan 3 step 4 are coordinated with it; the contract in E2 must be agreed there before any edit to `cpl-own`.

Original wording of the two questions:
1. **Step 7 at all.** It removes the root of the link and ownership coupling but changes
   how ownership marks every body. The alternative is to stop after step 6 and keep lent
   marks in types behind one module. I'd do it, last.
2. **Who owns the ownership half.** Steps 5 and 7 edit `cpl-own`. If another session is
   cleaning up ownership, it needs to agree the contract in E2 first.

### E6. Coverage after the full read
- **Read line by line:** all of `cpl-link` including `walks`, `rows`, `consts`,
  `globals`, `named`, `finite`, `share`, `canon`, `events`, `doms`; `cpl-own` `lib`,
  `facts`, `inputs`, `lent`, `show`, `steer`, `lower`, `lend.rs`,
  `lend/{group, shape, storage, yields}`, `calls`, `drops`, `pointers`.
- **Not read:** the error-checking half of `cpl-own` (`generic.rs`, `escape.rs`,
  `cache.rs`, `check/*`, about 4,900 lines) and `cpl-lower`. E2 assumes the check's
  facts are not needed by marking beyond what `lend.rs` reads; that is unverified.


## F. Agreement with the ownership migration (Perf session, 2027-01-01 20:35)

The Perf session is migrating `cpl-own` (its plan: `plan/next/research/ownership-v2/
tech-debt.md`, steps P0 to P12). This section overrides E where they differ.

**Ownership of the work**
| Piece | Owner |
|---|---|
| Lent marks out of types and link keys; `Repr`; `ReprArgs` in `InstKey`; deleting `fit_cty`, `to_lookup_ty`, `strip_lent` checks, `FuncKey::Lent`, `lent_copy` (E2 points 1 to 3, step 7) | This plan (replaces Perf's P7) |
| `expand_calls` into `canon.rs` (step 5) | This plan (replaces Perf's P10) |
| `cpl-own/src/check/**`, `lower.rs`, `pointers.rs`, release placement in `drops.rs`, `calls.rs`, `escape.rs` | Perf. Not touched by this plan until Perf's P6 lands |
| `LendSummary` and `CallReprs` | Shared: this plan defines the query shape and link's consumer; Perf produces them from its single ownership analysis (P4/P5) |

**Changes to E**
- `LendSummary` is an output of the one ownership analysis, not a second fixpoint beside
  it. E2's "marking becomes two per-item queries" is done by Perf's P5, not here.
- Until P5, `lend.rs` keeps producing marks in types. Step 7's first landing translates
  marks to `Repr` at the link boundary. That translation is the one temporary seam and
  is deleted when P5 produces `Repr` directly. `lend/{group, shape, storage, yields}.rs`
  are not rewritten by this plan.
- `mark_moves`, `move_exchange` and `lent_binding` do not move to the optimizer. Perf's
  P5/P6 delete them: the pre-link analysis resolves each read to copy, view, lend or
  move, so lowering stops copying by default and there is nothing to recover.
  `yields.rs::borrow_views` is Perf's P9, undecided.
- `Repr` requirements from Perf: paths cover container elements and enum payloads as
  well as struct fields (a list of lent rows, an optional lent value, tuples in lists);
  `Repr` is derived from ownership's decisions and never consulted to make one; instance
  counts in `tests/instances.tsv` must not grow, since per-lent-shape body cloning in
  `lend.rs` becomes plain instantiation.
- Anything landing under `crates/cpl-own` is announced to the Perf session first.


## G. Ownership change, 2027-01-01 20:54 (reported by the Perf session)
The Perf session now owns the whole ownership migration, including what section F gave
this plan: lent and owned out of types and link keys (Repr, ReprArgs in InstKey; its P7)
and moving closure-call expansion into link's canon.rs (its P10). There is no temporary
marks-to-Repr seam. This plan no longer implements those steps; sections E and F stay as
design input for Perf. This plan keeps: deleting the second pipeline, the three-layer
split, stable impl references, symbolic numbering until assembly, and diagnostics for
missing decisions. Tell Perf before landing anything in link's lent handling.
