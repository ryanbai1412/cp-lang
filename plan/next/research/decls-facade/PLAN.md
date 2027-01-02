# Declarations and the driver facade: plan

Scope: `cpl-items` (about 24,700 lines), the items side of `cpl-driver`
(`front*`, `db_items*`, `std_said.rs`, about 4,800 lines), and the
places the rest of the driver reads the whole declaration set.
Designed from the code at main `c00fe744f3`. `RUNBOOK.md` says where
the work stands; this file says what is being built and why. What was
read, and how closely, is in `read.md`.

## 1. What is wrong today

1. **One value holds everything.** `Decls` has about 80 fields: rows,
   names, visibility, method and impl indexes, roles, struct facts,
   diagnostics. Any signature edit changes it, so every reader depends
   on every declaration.
2. **Every field is written by several hand-kept paths.**
   `collect::layer` builds it; `Decls::rebuilt` and `Prepared::rebuilt`
   inflate it again from a loaded library; `LibFacts` and `LayerFacts`
   mirror it for saving; `Decls::merged` (`collect/merge.rs`, 612
   lines) joins std groups field by field. A new field is four edits.
   Only tests build declarations by group. Production collects std in
   one pass (`StdCollected`) and groups bodies by import cycles when
   reporting diagnostics (`StdComponents` in `std_said.rs`).
3. **Per-item answers are projections of the whole.** Std is collected
   whole, projected per item (`StdSignature`, `StdModuleAnswer`), and
   rebuilt whole (`StdDecls`). A program's `SignatureOf` is the same
   projection of `Declared`. Nothing builds a signature from its item.
4. **Items are not closed.** A program writes rows into std's items:
   impls of std traits, core derives and records for the program's
   shapes, `impl T:` blocks into a struct's method table, a `replaced`
   flag on a std-derived impl. So `SignatureOf` is keyed
   `(Scope, ItemId)`, `ProgramSignatureItems` exists to find the
   leak, and `Layer<T>` exists to make "copy std's row and change it"
   cheap.
5. **Std is a special case, twice over.** `Scope::{Program, Std}` keys
   nearly every query, each query body is "std's answer, then fold the
   program's items on top", and about 27 `Std*` queries mirror the
   program ones. Module ids are positions in one list.
6. **The driver facade is a second dependency tracker.** `DbItems`
   implements about 125 methods over 17 view traits. Most record a small
   read for the dependency and take the value from `whole()`. A view
   that forgets its read is a silent staleness bug; `get_covered`
   exists only for this. Index answers are whole-scope values, so each
   consumer read needs a hand-written by-value wrapper
   (`db_items/module_read.rs`, `tops.rs`).
7. **Collection reads bodies.** Domain and ordered parameters, value
   parameters and fresh results are inferred from fn bodies, and domain
   parameters then spread across the scope in a loop with depth caps.
   Record shapes come from a walk of every body before anything is
   declared.
8. **Semantics depend on row order** in at least six places (marks,
   overload groups, role claims, coherence errors, ranked impls), and
   the order is "module place, then the order the collector built
   things". Duplicate coercions, views, patterns and role claims are
   resolved by first-wins with no diagnostic.
9. **Library diagnostics are hidden four ways** (`of_program`
   branches, `Named::Refused`, parked `item_errors`,
   `module_or_program_errors`), which is why `cpl check std/x.cp`
   cannot work.
10. **Everything after declarations takes the whole set.** Lowering,
    ownership checking, reach, const evaluation, host and the editor
    index read `Declared` directly (23 sites at the time of the read).

The cause behind all ten: declarations are a table per program.

## 2. Target design

### 2.1 Identity

Already stable, and kept:

- `Sym`: SipHash of the name's text (decision 730).
- `ItemId`: module path, name, which item of that name.
- Row ids: a hash of `(salt, ItemId, ordinal within the item)`
  (`ItemNo::of_key`); the salt exists so tests can renumber.
- Record items: named by their field names under the core's first item
  (`records::record_item`).

New:

- `LibId`: a library. Std is one. A program is one with an entry
  module. A `[libs]` directory is one (the `Libraries` input exists).
- `ModRef { lib, path }` replaces positional `ModId` in every key and
  persisted value. There is no `PROGRAM` module; the entry module is a
  property of the job.
- `ImplRef`: the impl's item and its ordinal, or for a generated impl
  its content key (`(record shape, trait)`, `(struct, derived trait)`).
  Replaces row positions (`ImplIdx::Row`). Link's plan depends on it.
- `OrderKey = (library order, module place, item's source ordinal,
  ordinal within the item)`. Every fold that can observe order uses it
  and nothing else. Decision 735 (order by place) is kept and extended
  to within a module. Nothing positional is persisted.

### 2.2 Closed items

A signature is the answer of one query keyed by `ItemId` alone, built
from that item's syntax plus keyed reads of other items' heads. Rows
are owned by the item that causes them: an impl by its impl item, a
derived impl by the deriving struct's item, a record's struct and
impls by the content-named record item. No item's answer depends on
which program loaded it, so std's are shared by every program and are
what is saved. `(Scope, ItemId)` keys, `ProgramSignatureItems`,
`holds_rows_of` and `Layer<T>` go.

A struct's head (generics, fields, bounds) is the struct item's. Its
methods are an index lookup, not part of its row.

### 2.3 Three classes of answer

| Class | What | Shape |
|---|---|---|
| Local | Forms, heads, signatures, impl heads and fns, derived-impl forms, item diagnostics | One query per item |
| Index | "The items with property P for key K" | One mechanism, 2.4 |
| Recursive struct fields | Set parameters of function fields | Collapse strongly connected components before counting slots (S3b) |
| Fixpoint | Derived-impl availability, coherence | Monotone queries through `Query::bottom`, each with a written lattice and order |

Most of the collector's builders are already pure over keyed inputs
(`SigCx`, `ItemOut`, `TyCx` over `TypeTables`); several late passes
run late only because of collection order. The design effort is in the
index and fixpoint classes.

### 2.4 One index mechanism

Each item publishes `ItemMarks(item)`: a small list of `(kind, key)`
rows (impl of `(trait, head)`, member name, inherent method of
`(struct, name)`, coercion, view, index fn, operator, literal, role
claim, memo word, free form, overload name). `ModIndex(module, kind,
key)` folds a module's items; `Lookup(mods, kind, key)` folds the
visible modules in `OrderKey` order. `mods` is the interned, sorted
module closure of the job's entry module; impl visibility depends on
the modules loaded, so a set of libraries is too coarse.

It replaces `MarkIndex`, both impl indexes, `method_index`,
`memo_homes`, the operator table, `by_arity`, `StructClaims`,
`RoleTable`, `Roles` and `Sugar` (about 60 hand-listed fields, joined
first-wins), and the struct method tables. A bucket changes only when
an item with that key changes, so no consumer is handed a whole-scope
value and the by-value wrappers go.

Duplicate coercions, views, patterns and role claims become
diagnostics (decided 2027-01-01). Where first-wins stays, it is first
in `OrderKey`.

### 2.5 Coherence

`Coherence(mods, trait)` reads that trait's impl heads from the index
and returns the live impls in rank order, the replaced set and the
diagnostics. "Written beats derived" is part of its answer, never a
write to another item's row. Generated impls (derived, record) are
ordinary candidates. The bound-never-holds rule asks whether the
bound's trait has a fitting impl: a dependency on another trait's
bucket, through the db fixpoint for cycles. The later impl in
`OrderKey` gets the error. Coherence across separately checked
libraries stays as it is today (decided 2027-01-01).

Status: designed from a full read of the impl code, not yet proven.
It needs a spike compared against today's answers (RUNBOOK, S4b).

### 2.6 Records on demand

A record's identity is already a pure function of its field names.
`RecordStruct(shape)`, `RowTrait(row)` and `WithoutTrait(form)` are
each built from one shape, row or form. Every record impl is generated
from the shape alone (product `Domain` and `Order`) or from a
`(form, shape)` pair (`without`). So:

- The three are queries keyed by content, asked when a type names the
  shape. A call to a variadic fn makes its shape when it is checked,
  so the by-name pre-walk of call sites and the library-wide
  `variadics` list go.
- Impl lookup for a record head generates its candidates from the
  shape and the forms and positions role in scope.
- The whole-scope shape set, `Records::past`, `ShapeWriters`,
  `unseen_records` and `retain_claims` go if nothing needs to
  enumerate shapes. If something does (to be settled by reading how
  check and link consume record impls), the set is a fold of a
  per-item `ItemWrites(item)`, cut off by value.

To confirm before S4c: how a row trait is met (`synth.rs`), and that
rows over 26 fields, dropped silently today, get a diagnostic.

### 2.7 Domain and constant parameters

Decided by Ryan, 2027-01-01: domain parameters are inferred from the
fn's signature only. A type parameter is a domain parameter when a
bound says so (written on the fn, or on its impl or struct header),
or when a type in the fn's own signature puts it in a domain's place
(`[V]Int`, `Graph<V>` where `Graph` declares or stores `V` as a
domain). Nothing comes from a body, the fn's own or another's, and
nothing spreads from a sibling method or through a loop over bounds.

So the local signature query reads the fn's row and the declarations
of the types it names. `decls/domains.rs`' body scan, `by_struct`,
`place_domains` and the loop over bounds are deleted, and no
declaration answer reads an ordinary fn body for this.

Undeclared single-capital parameters and constants learned from a
type (`impl Show for Mod<P>`) come from the signature already and
stay as they are.

Measured at main `8002608318` by printing what today's inference
finds (throwaway instrumentation in `domains.rs` and
`tyconv.rs::unnamed`), over std and the 869 corpus programs.

| Where a fn's domain parameter comes from | Std | Corpus programs |
|---|---|---|
| A bound in the fn's row, written on the fn or on its impl or struct header | 1,008 | 2 |
| A type in the fn's own signature | 737 | 12 |
| The fn's own body only | 130 | 3 |
| Only other code (a sibling method, a struct named in the body, a trait bound) | 408 | 0 |
| The owner struct's fields | 1 | 0 |

In std, 1,161 of the 1,930 fns with a domain parameter rely on
inference for at least one; 895 of the 1,276 inferred cases are
struct methods, so a bound on the struct's header covers many at
once.

Undeclared single-capital parameters (R02.10.4): in fn parameter
types, none in std and none in the corpus, so removing that form
from fns costs only the spec's and the docs' examples. In impl
headers (`impl Show for Mod<P>`), 230 in std of about 1,018 impls,
none in the corpus.

Constant parameters: `const P: Int` is already the syntax (R08.2.4)
and six std structs declare one. A fn or impl that takes `Mod<P>`
learns from `Mod` that `P` is a constant; std writes `Mod<P>` 415
times.

Under the rule, the body-only and other-code rows need a bound
written: 538 cases in std, 3 in the corpus. Grouped by where the
bound would be written, std's 538 are about 185 edits: 52 struct
headers (covering 401 method cases; `SegTree` and `Bitset` 41
each), 38 impl headers, 93 free fns and 2 traits. Those estimates
include false positives. For instance, a `Positions` bound supplies
`count` on a segment tree. Only the methods that use domain operations
need a stronger bound.

The implementation walks pairs of struct and parameter index, so it
can follow a stored key through a recursive type that swaps arguments.
Supertraits use a separate visited set of trait ids. RFC 0005 and
R08.2.14 describe the rule. The compiler, library, examples and ports
move together in one change. Existing missing-bound diagnostics offer
an edit for named function parameters, with no transitional warning.

### 2.8 Diagnostics and constants

A diagnostic is part of the answer of the query that found it. The
report step picks which items to show. The four hiding mechanisms go,
which with `LibId` is what makes `cpl check std/x.cp` work.

Impl matching compares constant type arguments by value when the
caller passes a reader and by spelling when it does not, and a second
coherence pass catches what the first missed. One `ConstValue(source)`
query feeds every caller; a constant still generic is an opaque
identity.

### 2.9 Std is a library

Std is `LibId(std)` and answers the same queries as any library. Its
module list, core and prelude are `LibManifest(lib)`. The `Std*`
mirror queries and `Scope` go. The saved artifact is the library's
per-item and per-module answers plus the manifest, as
`std_artifact.rs` already intends ("until A3a keys them by library").
`LibFacts`, `LayerFacts`, `rebuilt.rs` and `loaded.rs` go when
nothing inflates a `Decls`.

### 2.10 One consumer contract

Today the driver's `DbItems` is a second dependency tracker beside
the db's (`read-facade.md`). A view records a small read through the
db (`decl_read`, `impl_read`, `module_read`, `row_read`,
`table_read`), then takes its data from a whole answer loaded with
`get_covered`, which the db does not count. The recorded reads are
already answered per item for rows and fn facts, so early cutoff
works; it is correct only while every view records exactly what it
reads.

The target keeps the contract's shape and removes the split: a view's
data comes from the same keyed answer its dependency does.

- `DbItems` keeps a per-check arena of the `Arc` answers it has
  read (signatures, module parts, index entries) and hands out
  borrows from it. The view traits keep returning borrows, so
  consumers change little. The checker makes on the order of 10
  million declaration reads for std, so a repeated read stays a map
  lookup: a cache of query answers, not a second source.
- `whole()`, the `get_covered` reads of `ImplsOf` and
  `decl_tables`, and the fallback in `answer` are deleted. Then
  `decl_read`'s type-erased `Read` and `Got` can become one query
  per answer, which also names them in logs and `perf`.
- The reads that still project all declarations move to their
  owners: the list is in `read-facade.md` (nine `Read` variants,
  and the per-scope answers `decl_tables`, `decl_top_values`,
  `decl_doms`, `decl_seed`, `decl_basics`).
- The 17 view traits fold into one `items::Cx` last, and only if it
  still pays: the traits are already mostly keyed, and the fold is
  renaming.
- Direct `Declared` reads outside `db_items` (about 23) move to the
  same queries.

### 2.11 Non-goals

No change to what the checker decides, apart from 2.7 and the new
duplicate diagnostics in 2.4. No change to the artifact's purpose.

## 3. Steps

Rule: no permanent dual system. New queries are built beside the
collector and proven equal to it by a differential test. Consumers
switch one family at a time. The collector is deleted at the end.
Each step lands green on its own and deletes what it replaced as soon
as the last reader is gone.

| Step | What | Estimate | State |
|---|---|---|---|
| S0 | Gates: ratchets, `items_equal`, exact early-cutoff tests, baselines | 2 days | in progress, `steps/S0.md` |
| S1 | `LibId`, `ModRef`, `OrderKey`, delete the test-only declaration builder, retain body groups. S2 removes the placeholder program. | 1 week | `steps/S1.md` |
| S2 | Module queries keyed by `ModRef`: items, own names, exports, scope; `ItemForms(item)`; `ItemMarks`, `ModIndex` | 1 week | `steps/S2.md` |
| S3a | Local item queries: heads, signatures, impl heads, inherent fns, derived-impl forms, the late item-local passes | 2 weeks | needs research |
| S3b | Struct set layouts from keyed field dependencies | 1 week | `steps/S3b.md` |
| D | The domain rule (2.7), diagnostic fixes and migration | 2 weeks | `steps/D.md` |
| S4a | `Lookup` with `OrderKey` and duplicate diagnostics | 1 week | needs research |
| S4b | `Coherence(mods, trait)`, `ImplRef` | 2 weeks | needs a spike |
| S4c | Records on demand, `ConstValue` | 1 week | needs research |
| S5 | `items::Cx`; move check, lower, own, link, ide; replace direct `Declared` reads | 2 weeks | needs research |
| S6 | Delete `Decls`, `Prepared`, the collector, `Layer`, `rebuilt`, `loaded`, `Std*`, `Scope`, `get_covered`; artifact by library | 1 week | blocked on S5 |

The estimates are untested. What each "needs research" has to answer
is in `RUNBOOK.md`.

Dependencies: S0 to S6 in order; D any time after S0 and before S3a
lands the local signature query. Link's stable impl references need
S4b. Link's per-item inputs need S5. The optimizer plan does not
depend on this one.

Rollback: through S4 the collector still answers everything, so a new
query reverts alone. In S5 each trait family is one commit. S6 lands
only after a week of S5 green with the ratchets at 0.

## 4. Done means

- `Decls`, `Scope`, `get_covered`, `Layer` and the `Std*` mirrors do
  not exist, and an arch check keeps them out.
- Every `items::Cx` method is one `Db::get`.
- Each std file checks clean alone.
- The exact early-cutoff tests pass.
- Cold `print(1)`, cold and warm std check and a one-line recheck are
  within their baselines.

- Each finding in sections 1 and 5 has a verified resolution. Record the
  regression check in the step page. For a retained design, record which
  required behavior depends on it and the evidence. Flag any deferral
  to Ryan before closing the migration.

## 5. Additional exit checks from the audit

| Step | What to verify |
|---|---|
| S2 | One definition of own names serves scope and declarations. Editing a different std module leaves the core's first item and unrelated modules' names cached. |
| S3a | Alias conversion, rest parameters and cycle detection agree on the same reference edges, including imported and cyclic aliases. Centralize construction of the 20-field `TyCx` by purpose. |
| S3a | Exercise four and five optional mutable parameters. `add_shapes` currently stops at four. Check omitted and supplied arguments against R05.4.5, including writes to the caller's place. |
| D | Test domain discovery through types and supertraits either side of depth eight, and through a cycle. Today `keys` and `is_domain` can miss a signature dependency beyond eight. |
| S4a | Check that law generation uses the resolved trait with two modules declaring the same spelling. |
| S4b | Compare the type constructors and binding semantics handled by `bind`, `could_fit`, `Meet::unify`, `agree` and `fit_nested`. Share common logic and test each intentional distinction. |
| S4b | At depth four `may_hold_in` conservatively assumes a bound might hold. Test a real overlap and a provably disjoint pair beyond four, plus a later impl that enables overlap (R08.1.2). |
| S4b | At depth 32 derived bounds and impl lookup can fail silently. Exercise deep finite and cyclic obligations separately. Distinguish exhausted resources from an unmet bound and verify the diagnostic site. |
