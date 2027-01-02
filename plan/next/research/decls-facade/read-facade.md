# Notes: the consumer contract (for S5)

Notes of a full read, for writing S5's page. At main `b62a62ffe3`.

## `cpl-items/src/views.rs` (read in full but lines 180 to 430)

The contract a consumer reads is a set of traits, each implemented by
`Decls` at the end of the file and by the driver's `DbItems`:

- `TypeTables` (alias, const, node, core type, top value, operator,
  getter, top type), over `Texts + Shapes + RoleStructs`.
- `RoleRows`: role trait and fn, `marked(f, d)`, binary and unary
  operator, operator traits and method, literal trait, walk, role
  member.
- `Marks`: `role_fns(r)`, `marked_fns(d)` return every fn with the
  mark. The doc says a holder is a whole-program input until each
  search has an index keyed by more than the mark (decision 686).
- `MarkSearches`: the keyed replacements (index fns by type, index
  key by arity, coercion by (from, to, lent), view, from-op by
  struct, traces, pattern by struct). These are PLAN 2.4's keyed
  indexes already stated as a contract.
- `RoleStructs`, `Shapes` (sets, value params, defaults, owned
  params, by arity, tuple, record, record fields, field names...).
- `Items`: rows by id (`f`, `s`, `t`, `imp`, `context`), places
  (`fn_place`, `struct_place`, `trait_place`, `impl_row`,
  `context_place`), impl indexes (`impls_by_trait`,
  `impls_by_trait_head`, `ranked`, `impls_named`,
  `impls_named_for`, `live`, `impl_traits`), `dom_rows`,
  `struct_ids`, `fns_of(item)`, `ranges_after`.
- `Signatures` (`sym`, `traits_with(name)`: a scan of every trait),
  `Texts`, `FnFacts` (overloads, domain, value and ordered params,
  memo clear, ret hole, refused, body rejected, place pair),
  `DomFacts`, `Names` (named, export, ambiguous, free form, top
  bindings, names, exporters, module name, statements).

Findings for the design:

1. The trait set is already close to the target `Cx`: most methods
   are keyed. What is not: `Marks` (whole lists), `struct_ids`,
   `traits_with` (scan), `impl_traits` for a type variable (every
   trait with an impl), `exporters` (scan of modules), `names(m)`.
   Each needs a keyed index or a stated reason to stay whole.
2. Places (`fn_place` and the rest, `impl_row`) are row positions
   handed to consumers for ordering (`cpl_ty::order::Keys`). These
   are what `OrderKey` (PLAN 2.1) replaces; S1's test of order
   equality covers them.
3. Many methods return `&[..]` or `&Decl` borrowed from the table.
   A query-backed implementation returns owned or shared values, so
   the contract's return types change (`Arc` or owned), which is
   most of S5's mechanical cost.
4. `Items::ranked(tr)` is an `Option`: ranking exists only once
   coherence has run. That staging (before and after coherence) is
   visible in the contract and goes with S4b.

Other traits in `views.rs`: item, struct, trait and module errors;
`TopLevel`; `ImplChoice { impl_for, impls_on }` giving
`Chosen { imp: ImplIdx, binds }`; `Bodies` (item, node, source,
file items, text, names).

## `cpl-driver/src/db_items.rs` (lines 1 to 330 read)

How `DbItems` meets a contract that returns borrows:

- It holds `whole: OnceLock<Arc<Decls>>`, loaded with
  `db.get_covered::<Declared | StdDeclared>`: a read the db does not
  count as a dependency.
- Before answering from `whole`, a view records a small read through
  the db: `DeclRead((scope, Read))`, `ImplRead((scope, ImplAsk))`,
  `ModuleRead`, `RowRead`, `TableAsk`. Those queries project the
  same whole answer and are cut off by value; they are what the check
  depends on. `f(id)` is: record `Read::ItemsF(id)` once, then
  return `&whole.fns[id]`.
- Each record is deduplicated per check in hand-made sets
  (`read` by hash, `decls_read` ordered sets because std's check
  reads `f` 12M and `t` 6M times, `impls`, `impl_asks`,
  `tables_read`).
- `answer(r, whole)` falls back to the whole when `decl_read` gives
  none.
- Some views already read real per-scope answers with no whole:
  `RolesOf`, `StructClaimsOf`, `StructHeadOf`, `MarksOf`,
  `MethodsOf`, `DomKeys`, `Basics`, `TopValueAt`. `ImplsOf` is read
  covered, with each lookup recorded as an `ImplAsk`.
- `record_id` reads `StdLibAnswers` for the record home and salt.

Findings for the design:

5. The facade is a second dependency tracker beside the db's: the
   data comes from an uncounted whole and the dependency from a
   parallel projection. It is correct only while every view records
   exactly what it reads. That is the invariant
   `tests::early_cutoff` polices, and why a view must not read a
   whole per-scope answer directly. The target removes the pattern:
   a view's data and its dependency are the same keyed query.
6. The cost that shaped it is real and S5 must keep it: tens of
   millions of reads per std check, so a `Cx` read must be a map
   lookup after the first, not a db call each time. The per-check
   memo (the ordered sets) stays in some form; what goes is the whole
   behind it. Measure a `Cx` read before and after.
7. The borrow-returning contract (`&FnDecl`) forces either the whole
   or an arena per check. With `Sig(item)` as an `Arc`, `DbItems`
   can keep the `Arc`s it has read in a per-check arena and still
   hand out borrows, so the trait signatures need not all change
   (this softens finding 3).

## `db_items/read.rs` (lines 1 to 120 read)

`decl_read(scope, Read)` is one query for about 30 view methods: a
macro declares a `Read` variant per method with its arguments and
the projection from `&Decls`. The answer is `Got`, an
`Arc<dyn Same>` compared by value through a downcast, or `Gone` when
an id no longer names anything (a kept check asks again about ids it
read before an edit).

Findings:

8. Every `Read` variant is already a key of the target: fn, struct
   and trait rows by id; places by id; errors by id; each `FnFacts`
   field by fn. The migration is to answer each from the owner
   item's `Sig` and the indexes, not from `project(&Decls)`, one
   variant at a time, with `front_equal` as the check. `Gone` stays:
   it is how a stale id is answered.
9. `ItemsStructIds` (every struct) and the four `*Place` reads are
   the whole-order reads; see findings 1 and 2.
10. One type-erased query for 30 answers hides them from `perf` and
    from the log: they all show as `decl_read`. Keyed queries per
    answer fix that as a side effect.

## `db_items/read.rs` (lines 120 to 300 read)

`DeclRead::compute` does not always project the whole. In order:

- `ItemsTopName` reads `TopValueAt`; `FnFactsArgMayBeDomain` reads
  `RolesOf` and `ImplsOf`.
- `from_signature`: fn, struct and trait rows, trait errors, and the
  fn facts (value, domain and ordered params, memo clear, ret hole,
  and more) are answered from the owner item's `SignatureOf` through
  `SigRows::of_fn`, `of_struct`, `of_trait`; then
  `from_module_answer`.
- Only what is left falls to `declared(db, scope)` and
  `project(&Decls)`.

Finding:

11. **The dependency side of the facade is already mostly per item.**
    A check's recorded reads of rows and fn facts depend on one
    item's signature, which is why early cutoff works today. What
    still comes from the whole is the data the view returns (the
    borrow from `whole()`), and the reads not yet moved. So S5 is
    smaller than PLAN 2.10 suggests on the dependency side and is
    mostly: (a) list the `Read` variants that still reach
    `project`, (b) serve the data from the same answers the
    dependency already uses, with a per-check arena, (c) delete
    `whole()`. The exact list for (a) is the first task of S5's
    page: the tail of `from_signature`, `fn_read`, `struct_read`
    and `from_module_answer` (lines 300 to 465, not yet read).

## `db_items/read.rs` (lines 300 to 465 read; the file is now read in full)

`SigRows::of_fn(f)` finds `f`'s owner item in `RowOwnersOf(scope)`
and reads `SignatureOf((scope, item))`. Inside a query this is
safe: `decl_read` cuts off by value. A test
(`a_row_read_from_its_signature_is_the_row_decls_has`) holds each
moved read equal to the projection over all of std.

**`Read` variants that still project the whole `Decls`** (S5's task
list for this file):

| Read | What it needs |
|---|---|
| `ItemsRangesAfter(item)` | top-level ranges after an item: a program-module answer |
| `ItemsStructIds` | every struct: find its consumers; a keyed index or a visible-set fold |
| `ItemsContextKey`, `ItemsContext` | context rows: owned by their item's signature like the other rows |
| `ItemsDomRows(dom)` | a domain's generated impl rows: the domain's home item (S4b) |
| `ItemsFnPlace`, `ItemsStructPlace`, `ItemsTraitPlace`, `ItemsContextPlace` | row positions: `OrderKey` from S1 |

Everything else in `Read` is answered per item already.

12. `RowOwnersOf(scope)` maps every row id to its owner item: a
    whole-scope answer every moved read goes through. It exists
    because a row id does not say which item owns it. PLAN 2.1 keeps
    row ids as hashes of (item, ordinal), so the owner is not
    recoverable from the id; either the id carries its item
    (`ItemRef` plus ordinal) or this index stays as a keyed query
    `OwnerOf(row)`. Decide in S3a.

## `db_items.rs` (lines 330 to 739 read by method, bodies skimmed)

The views whose data still comes from `whole()` are the ones that
return a borrow: `f`, `s`, `t`, `context_key`, `context`,
`fns_of`, `ranges_after`; the four error lists; and `FnFacts`'
`overloads`, `domain_params`, `value_params`, `ordered_params`.
Each records its `Read` first. The other traits (`RoleRows`,
`MarkSearches`, `Shapes`, `Methods`, `TypeTables`, `Signatures`,
`TopLevel`, the impl lookups) answer from `RolesOf`, `MarksOf`,
`MethodsOf`, `ImplsOf`, `StructClaimsOf`, `StructHeadOf`, the
table asks and the module parts, with no whole.

13. So `whole()` has about 15 readers in this file, all of one
    shape: record a read, then borrow from the table. Replacing them
    is one mechanism: a per-check arena of the `Arc<Signature>`s the
    recorded read already fetched, from which the borrow is handed
    out. That is S5's core change, and it is small. The rest of S5
    is the table in the `read.rs` section and the per-scope answers
    (`RolesOf`, `MarksOf`, `MethodsOf`, `ImplsOf`), which S4a turns
    from whole-scope folds into keyed indexes.

Still to read in full for S5's page: the bodies in this range, and
`db_items/{module_read, tables, tops, impl_read, doms, seed}.rs`.

## `db_items/module_read.rs` (lines 1 to 120 of 246 read)

`module_read((scope, ModuleAsk))` cuts one part out of
`ModuleAnswerOf((scope, module position))`: `Name(m, sym)` (what a
name means, its export, ambiguity), `Names(m)`, `Title(m)`,
`Statements(m)`, `Up(m)` (is the program's module; the module it
sits in). `row_read((scope, RowAsk))` does the same for one row of
an item's signature: `FreeForm(fn)`, `Alias`, `Const`,
`Path(item number)`.

14. These are the keyed module queries of PLAN 2.2 and S2 in all but
    key: `ModuleAsk::Name(m, sym)` is `ModuleScope(ModRef)` looked
    up by name and cut off by value. S2 changes what they are built
    from (per-module facts, not one collection) and their key
    (`ModRef`), not their shape. The wrappers stay: they are the
    cutoff.

Not yet read: the rest of this file, `tables.rs`, `tops.rs`,
`impl_read.rs`, `doms.rs`, `seed.rs`.

## `db_items/impl_read.rs` (read in full)

`impl_read((scope, ImplAsk))` cuts one lookup out of `ImplsOf(scope)`,
the scope's whole impl index: `ByTrait`, `ByTraitHead(trait, head)`,
`Ranked(trait)`, `Named(sym)`, `NamedFor(sym, head)`, `Traits(ty)`,
`Group(trait, head)` (ids, rows and liveness), `Row(impl)` (its
position).

15. The asks are the keys of PLAN 2.4 and 2.5 (`ImplsOf(trait, head)`,
    coherence per trait). Today each is a projection of one
    whole-scope index, so any new impl recomputes the index and
    reruns every projection, which then cuts off. S4a and S4b make
    each ask its own query built from the visible set's per-item
    impl rows; the ask enum is the list of queries to build.
    `Row(impl) -> usize` is a position: `OrderKey` (S1).

## `db_items/{tables, tops, doms, seed}.rs` (read in full)

Four per-scope answers, each computed from `declared(db, scope)`, the
whole table, and each with a by-value read in front of it:

| Query | What it holds | Read in front |
|---|---|---|
| `decl_tables(scope)` | names' texts, top-level domains and types, domains' names, modules seen | `table_read((scope, TableAsk))`: `Name`, `TopDom`, `TopDomName`, `FreshName`, `Seen`, `TopType` |
| `decl_top_values(scope)` | the program's top-level values in order | `top_value_read((scope, name))`, `top_value_at((scope, id))` |
| `decl_doms(scope)` | declared domain keys and fresh domains with names | none: read whole by a check that does not read by key |
| `decl_seed((scope, build))` | what the top level's check is seeded with | none: read whole by the top-level check |

`DbItems::table(ask)` is the same pattern as finding 5: record
`table_read`, then borrow from `decl_tables` read with
`get_covered`.

16. These four, with `decl_basics`, `DeclRead`'s fallback and
    `whole()`, are the complete list of places the facade reads
    `declared(db, scope)`. Each is recomputed on any declaration
    change and then cut off. Replacements: names' texts need no
    table (`Sym` is its text's hash; a text comes from the item
    that wrote it); top-level domains, types and values belong to
    the program module's answer (S2); `Seen(m)` is `Visible(root)`;
    `decl_doms` and `decl_seed` are folds over the visible set's
    items (S4a), and the seed's clash and misdeclared lists are the
    diagnostics of S3c.
17. `alone_checker` declares every domain up front unless the body
    reads by key. Two check modes (by key or not) is itself a
    half-finished migration; find what still checks without keys
    before S5.
