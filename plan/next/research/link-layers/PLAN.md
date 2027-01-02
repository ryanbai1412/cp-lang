# Link: plan

Scope: `cpl-link` (about 5,200 lines) and the driver files that run it
(`staged.rs`, `linked/{per, lower, canon, opt, reach}.rs`,
`reached.rs`, `found.rs`). Designed from the code at main
`c00fe744f3`. `RUNBOOK.md` says where the work stands; `read.md` what
was read.

## 1. What link is, and what is wrong

Link is a partial evaluator. It takes a generic lowered body and a key
(type arguments, closure sets, check mask) and makes a concrete body:
it substitutes types, decides compile-time branches, resolves trait
calls through the shared solver (`LinkInputs::impl_for`), picks
representations, works out which closures each fn value can hold,
unrolls field walks and threads hidden domain sizes. That is a real
stage and not a second checker. The debt is in how it is organised.

1. **One pipeline since L1.** Tracing, pass limits and optimizer debug
   logging use the same per-instance chain as an ordinary build
   (instance, grown, needs, threaded, lends, views, owned, canonical,
   optimized). The remaining job dependencies are listed below.
2. **Instances depend on the job.** Per-instance answers are keyed
   `(LinkCtx, InstKey)`; `LinkCtx` holds the root, build settings and
   run context. A std fn at std types is remade per program unless a
   runtime flag (`reads_job`) routes it to a shared home.
   `Instance.top` stores the number of top-level globals; callees are
   job numbers.
3. **Every job stage copies the program.** Link, ownership lowering,
   canonical form and optimize each build a whole `Program` by cloning
   every instance body and renumbering.
4. **One mutable object.** `Linker` and the 20-field `Making` mix type
   decisions, construction, caches filled as side effects (layouts,
   const types, names), errors and growth records.
5. **Hidden cross-instance inputs and first-seen numbering.** Domain
   facts enter an instance by loading another fn's body (`doms.rs`,
   `taken.domains`). Library-constant globals are numbered in
   first-read order (`consts.rs`). `share.rs` maps each type to the
   first type seen with the same erased form, with a dummy `DomId` as
   a sentinel.
6. **Dispatch depends on row order.** An impl is referred to by its
   row position (`ImplIdx::Row`).
7. **Failures are internal errors.** A missing impl, an unresolved
   type-level value or a domain whose declaring body was not reached
   is pushed as an internal message. The real limits found here
   (instance growth past 400, a type holding itself through fn values)
   are reported without the chain of instantiations that caused them.
8. **Library errors depend on reach.** A std body's type error is
   reported only if link reaches it.
9. **Lent-ness is stored inside types**, so link refits impl bindings
   (`fit_cty`), converts back to lookup types (`to_lookup_ty`), keys
   lent copies (`FuncKey::Lent`) and calls back into the driver
   (`lent_copy`). Calls through fn values are expanded in ownership's
   `drops.rs` for ordering reasons only. **Both are owned by the
   ownership plan** (its P7 and P10), not this one; section 4.

## 2. Target design

### 2.1 Three layers, one direction

| Layer | Key | What it does | Depends on the job |
|---|---|---|---|
| Specialize | `InstId` | A generic body and its key to one concrete body with symbolic references | No |
| Solve | `InstId` or global | Closure-set growth as least-fixpoint queries | Only for globals the top level writes |
| Assemble | job | Reach from the entry, numbering, global slots, merging equal representations, whole-program finite checks | Yes |

Nothing in Specialize or Solve reads a job. Assemble never edits a
body.

### 2.2 Instance identity

`InstId` is an interned `InstKey { func, targs, sets, opts }`. `func`
is an item (declarations plan) or a lambda or const of one. `opts` is
the per-instance build options (check mask, trace); it is one field of
the key, not a mask threaded through every type's closure set. There
is no `LinkCtx` and no home: an instance of a std fn at std types is
the same answer in every program. The ownership plan adds the
representation arguments to this key.

### 2.3 Symbolic references, numbered late

A specialized body names a callee by `InstId`, a global by the item
that declares it, a constant and a closure set by identity. Function
indexes and global slots are assigned once, at assemble, in a
`Numbering` table the backends and the verifier read beside the
instance. `Instance.top` goes; no body is cloned to be renumbered; a
program is an index of instances plus tables. The entry module's top
level is an instance like any other.

### 2.4 Keyed inputs

- `DomFacts(DomId)` is a query, replacing `taken.domains` and the
  recursive body load.
- `global_set(global, slot)` is a query keyed by the global; an
  instance that reads it depends on it by value. The up-front take of
  sets and domains from all root bodies (`taken.rs`) becomes per-body
  summaries.
- Impls are named by `ImplRef` (declarations plan, S4b), so dispatch
  does not depend on row order.
- `repr_key(inst)`: the key with domain identities and range bounds
  erased where the body does not observe them. Assemble merges
  instances with equal keys for every backend; `share.rs` moves to
  `cpl-ir`'s layout module with a real key in place of the sentinel.

### 2.5 Typer and Maker

- **Typer**: immutable context for one instance. Substitution, `Ty` to
  `CTy`, representation, static branch facts, dispatch, set
  evaluation. Layout and const types are queries, not side caches.
- **Maker**: owns the body being built (locals, frames, references
  found, diagnostics). It asks the Typer, never the reverse. Row and
  walk rewrites (`rows.rs`, `walks.rs`) are its.

`Making` is deleted. `Ty` and `CTy` stay separate; going from `CTy`
back to `Ty` lives in one module.

### 2.6 One pipeline

The whole-program path is deleted. Events are per-instance rewrites
plus origin numbering (`events.rs`, read in full), so trace is an
instance option. `--opt-limit n` becomes a per-instance pass budget
the job computes from the stable instance order.

### 2.7 Diagnostics

A decision that can fail for a user program is made by the checker per
generic body. If link then cannot resolve it, that is a compiler bug,
reported through one function with the instantiation chain. Real
instantiation-time limits (growth, infinite types through fn values,
`Growth::Capture`) are coded diagnostics at the call that started the
chain, with the chain shown. A library's bodies are checked by the
check command; link never decides whether a body's errors are shown.

### 2.8 Non-goals

Monomorphization, closure sets as the fn-value model, and the
canonical form the backends read all stay.

## 3. Steps

| Step | What | Estimate | State |
|---|---|---|---|
| L0 | Gates: ratchets, `paths_agree`, repeated std instances, baselines | 2 days | done, `steps/L0.md` |
| L1 | One pipeline | 1 week | done, `steps/L1.md`. The entry-module test needs declarations S1 |
| L2 | Job-free keys: `InstId`, no `LinkCtx` or home, `DomFacts`, `global_set`, `ImplRef` | 2 weeks | blocked on declarations S4b and S5 |
| L3 | Symbolic references, `Numbering`, `repr_key`, assemble clones no body | 2 weeks | needs research: every backend and verifier entry that takes a `Program` |
| L4 | Typer and Maker | 2 weeks | ready to page after L1 |
| L5 | Diagnostics | 1 week | needs research: classify every `errors.push` in `cpl-link` |

The estimates are untested. L4 can run any time after L1. L2 and L3
wait for the declarations plan. Nothing here waits for the ownership
plan, and nothing here edits link's lent handling without telling it.

L1 removes the old path with its callers after comparing both paths
in the same checkout. L2 and L3 change keys and references behind the
same-ir gate. L4 is a pure move.

## 4. What the ownership plan owns

Decided by Ryan, 2027-01-01: lent and owned move out of types, and the
ownership plan (`../ownership-v2/`) does it, together with moving
closure-call expansion into link's `canon.rs`. The design this plan
reached for it is input to that plan, not work here:

- Types stay semantic through link; a representation tree travels
  beside them, and the instance key carries per-parameter
  representation arguments. Type arguments never contain lent marks,
  so impl lookup sees plain types and the refit goes.
- The representation covers list elements and enum payloads as well
  as struct fields; it is derived from ownership's decisions and never
  consulted to make one; instance counts must not grow.
- A per-fn lend summary is an output of the single ownership analysis.

## 5. Done means

- One pipeline; no `LinkCtx`, home, `Making` or `Instance.top`, and an
  arch check keeps them out.
- An instance's answer is the same in every program that makes it.
- Job assembly clones no body.
- Every user-reachable link failure is a coded diagnostic with an
  instantiation chain.
- Verify every section 1 finding in the step pages. For L2 and L3,
  reverse job order and discovery order, covering hidden sizes, library
  constants, representation sharing and impl dispatch. Compare complete
  answers and count reused instances and cloned bodies. For L5, check
  both reached and unreached erroneous library items with declarations
  S6. Verify the ownership handoff against P7 and P10 on main.
- Give a retained design's rationale and test or measurement. Flag any
  deferral to Ryan before closing the migration.
