# Name resolution facts from today's checker

> Status: v4 (2026-12-03), folding review 1's eight, review 2's six and the final pass's four
> blocking issues. Part of
> `README.md`. Fills `check.md` §4's `TypedBody::resolved` (and the items' `names`,
> `features/navigation.md` §2) from the current checker, so hover, definition, references,
> highlights, rename, signature help and completion read one fact (`core.md` §8). The checker
> redesign keeps this interface and replaces the internals.

## 1. Owners

Ownership is by syntax node, never by position in the text:

| Owner | Nodes | Where |
|---|---|---|
| **items** (`cpl-items`) | declaration names (fn, struct, enum, field, variant, param, generic param, trait, impl head, alias and const names) and type nodes not inside an expression node: signatures, `use` paths, `uses` clauses | `ItemNames` per item, query `names(item)` |
| **body** (`cpl-check`) | `Block` nodes and every expression node anywhere: bodies, const initializers, top-level statement runs, default arguments, preconditions, decorator arguments; plus top-level `let` binders, which the top-level check binds through destructuring and shadowing, and everything inside a block (nested fn headers, `let`/lambda annotations, written type arguments, labels) | `TypedFn::resolved` (the generic check only, §4) |

Every expression is resolved by a body-like check with types, so `a.len()` in a precondition
resolves like one in a body. A default argument is checked as its own generic body: members of
its type parameters resolve as `ParamMember` (`id: F = F.zero`), and each per-call instance is a
copy that records nothing (§4). The generic check of a default reports no diagnostics (each
per-call copy reports, as today), and a node that fails only generically records `ParamMember`,
never `Error`, so what programs mean does not change. (Landed for fn parameter defaults: `check_fn` checks each once for its
names, keeps no diagnostic, and a slot it made that holds an error holds `()`, as no tree reads
it; `ParamMember` is still to come.) No node has two owners or
none (§7 checks this).

A tool reads both through one driver index per file (§5); neither owner recomputes the other's.

## 2. The fact

```rust
pub struct Resolved {
    pub item: ItemPath,        // the item whose text holds `at` (§2a)
    pub at: Span,              // the identifier token, item-relative; zero-width only for §6's holes
    pub to: Resolution,
    pub also: Option<Resolution>, // a punned token (`f(x:)`, `S(x:)`, punned patterns): label + value
}
pub enum Resolution {
    Binds(DeclKey),            // a binder: let/pattern/param/for/lambda param/nested fn name
    Var(DeclKey),              // a read or write of a binder or top-level value
    Fn { fn_: FnId, targs: Vec<Ty> },           // targs zonked into the entry (§4)
    Method { fn_: FnId, via: Option<FnId>, targs: Vec<Ty> }, // chosen fn; `via` = trait decl through a bound
    Op { fn_: FnId, targs: Vec<Ty> },           // operator spelled by name or symbol: the impl fn
    Field(FieldRef),           // FieldRef { struct_: StructId, index } (declaration identity)
    CtxField { ctx: CtxId, index: usize },      // `ctx.f`, `with` lines
    Param { fn_: FnId, index: usize },          // named-argument labels; also the param binder's DeclKey
    Variant { enum_: StructId, index: usize },
    Const(ConstId),
    Type(TypeRef),             // struct, enum, trait, alias, domain, generic param
    TypeValue { param: usize },                 // `P` of `Mod<P>` read as a value
    Domain(TypeRef),           // a domain read as a value
    Module(ModuleId),
    ParamMember { param: usize, name: String }, // member of `T` resolved per instance (`per_instance`)
    Candidates(Vec<FnId>),     // ambiguous (E0701): every candidate, for hover and signature help
    PerField(Vec<Resolution>), // a field-walk body token (`for f in fields(x)`), one answer per field
    Label(DeclKey),            // a loop label use; `'outer:` itself records Binds
    Error { wanted: Wanted },  // looked up, not found
}
pub enum Wanted { Value, Type, Member { recv: Ty, offered: Vec<Offered> }, ArgLabel { fn_: FnId } }
```

In `cpl-check` an entry names its item by `ItemId` and a binder by this revision's `VarRef`; the
driver turns them into the `ItemPath` and `DeclKey` above (§2a), so the checker keeps no paths.

### 2a. Identity across revisions

Ids inside `Resolution` (`FnId`, `StructId`, `CtxId`, `SourceId`) are per-revision arena
indices: right for hover and signature help on this revision, never stored. What outlives a
revision is a `DeclKey`, built from paths and names only:

```rust
pub enum DeclKey {
    Item(ItemPath),                                  // fn, const, type, trait (overloads: path + arity); a struct's const or method is named in it, `Dir4.up`
    TopValue { item: ItemPath, name: String },       // each name of `let (a, b) = ..` its own key
    Local { item: ItemPath, name: String, binder: u32 }, // binder: offset of the binder in the item's text
    Param { fn_: ItemPath, name: String },
    Field { owner: ItemPath, name: String },
    Variant { owner: ItemPath, name: String },
    CtxField { ctx: ItemPath, name: String },
    Label { item: ItemPath, name: String, binder: u32 },
    Module(Arc<str>),                                // a module a `use` path names: `std.marks`
    Root(Arc<str>),                                  // a library root a `use` path starts at: `std`, `lib` (R11.2.1)
    Decorator(Arc<str>),                             // a decorator of the closed set: `memo` of `@memo(array)` (R06.4)
    Owned { owner: Box<DeclKey>, path: String },     // `Pre` of `t.Pre`: the domain binding `t` owns (R02.9.3)
}
```

A root is no module: it holds modules and declares nothing, so it has no text to open (go to
definition answers nothing), hovers as `lib std` with what the root is, and rename refuses it as
outside the workspace. The items layer records it where it resolves the `use` line (`UseWord`),
from the modules the build loaded under it, never from the word's spelling.

A decorator is the language's, not an item: hover shows what its table row says and the rule,
highlighting colors it `decorator`, and it has no text to open. The items layer records it, and
the struct a `@memo(word)` keeps (`DecoratorWord`), from each item's decorators. An owned domain
has no declaration either (R02.9.3): the checker records `t` of a written `t.Pre` as the binding
and `Pre` as `TypeRef::Owned`, found through that binding as reading the type found it; go to
definition goes to the binding.

`ItemPath` is module path plus name (plus arity for overloads). A top-level statement run is
keyed by its first statement's name or text hash plus its ordinal among runs with the same key,
never a block counter. `ItemPath` is a lookup key only, never a db key, so editing a run's first
statement loses no memos. Every `Resolution` maps to
its `DeclKey` through one function in the driver. A `DeclRef` is a `DeclKey` plus the revision
and a hash of the declaring item's text: if that item's text changed since, rename answers
`Stale` and `uses` answers empty. The LSP calls `name_at` again on every request, so a stale key
costs one lookup, never a wrong edit.

Rules:
- **R1** Exactly one entry per identifier token, from the committed generic check (§3, §4). A
  punned token is one entry with `also`; a token of a concrete field walk's body, checked once per field, is one entry: the
  answer when every field's check agrees, else one `PerField` entry (landed; the index keys a
  `PerField` by what its answers agree on). An alias binder (`if let s = seen` in a copy
  passed a `?mut` `seen`, whose code reads `seen`'s place) binds a local of its own that its
  reads name (`Env::aliases`, landed). Spans of one item are disjoint and sorted.
- **R2** Synthetic bindings (`temp`, `$param`, checker slots) record nothing.
- **R3** Recorded where the checker decides, never recomputed by a tool: `name.rs::name` (every
  branch incl. self field, `itself` (patched to the `let` binder's key once `let_bind` makes
  it), `TypeValue`, domain, variant), `member.rs` (`member`, `member_on`, `method_call`,
  `static_call`, `ctx_read`, `@memo` `f.clear`, `@aka`), `call.rs` (`overloaded_value`,
  `call_named`, `punned`, labels), `lambda.rs` (`filled`, `forwarding`, `defaulted_fn_value`,
  params), operators, binders (`bind_as`, `let_bind`, `var a: T`, `for`, params).
- **R4** A body with errors records every token it checked; an unresolved token records
  `Unresolved { cause: Cause, wanted: Wanted }` and has a diagnostic (check.md 6.3), except `ParamMember`, which is not an
  error.

## 3. Speculation

Probes (`assign.rs` `filled_ty`/`probe_ty`, `cell.rs`, `index.rs`, `stmt.rs`, `pair.rs`,
`nested.rs::nested_sig`) check and then discard; trials (`member.rs` with `pair.rs::lent_recv`,
`domain.rs::counted_domain`) check and then keep or discard. `probe.rs` owns both:
`probe(|cx| ..)`, and `trial(|cx| ..)` with `commit` or `discard`. A probe commits no facts by
construction: a probe, and a trial until decided, records `resolved`, the scope tree and unbound
reads into a scratch `Recorded` that replaces the body's while it runs. A probe's scratch is
dropped, a committed trial's is appended whole, and the body's facts are never written and then
cut back, so no `Mark` covers them. A kept check that reads written syntax another kept check
already read (each later name of `let a, b: T = v`, an axis type the table's walk reads again)
runs as a trial whose facts `commit_where` keeps only outside that syntax. A `Mark` covers
what a check says or a later branch reads: errors, obligations, `refused_names`, defaulted ints
and `assigning`; `discard` rewinds to it, and `unsay` drops what was said and keeps the facts. The `bare-truncates` arch rule counts
`truncate`/`drain`/`clear` of errors, obligations, `refused_names` and `resolved` outside
`probe.rs` and must stay 0; a `split_off` whose messages are said again (instances, field walks)
is not a rollback.

## 4. Copies

Only the generic check records. Instance copies (`unify.rs::nested` with `inst`), context
copies (`copy != 0`) and `at_impl` copies of trait default methods record nothing; the trait's
own generic check (with `Self` a parameter) records for its default methods, and copy 0 is
always checked for `uses` fns. Debug builds assert each context copy would have recorded the
same list. A member of a type parameter resolved per instance records `ParamMember`.
`TypedFn::calls` holds source and target pairs for reachability and result cycles.
Resolved entries and typed calls retain the inferred type arguments. Every zonk entry
point settles them, including top-level runs, default bodies and `Wanted::Member { recv }`.

## 5. Driver index and API

- Per file: item and body entries mapped to file spans (as `view.rs::types`), sorted, with the
  scope tree (block spans and binder offsets, recorded by the body checker beside `resolved`)
  for identifier completion.
- `FileApi::name_at(offset) -> Option<(Range, DeclRef)>`, `declaration_at`,
  `Snapshot::uses(&DeclRef)`, with `DeclRef` and `Stale` as in §2a (core.md §3a).
- `uses` covers every file of the workspace (open or not); a module shared by two roots is
  indexed once per root and answers are merged by `DeclKey`; a token the roots resolve
  differently is reported as a conflict, not merged.
- The trait rename group (trait decl, impl methods, `via` calls) is an items query.
- `facade.rs`'s `word_at`, `item_at` hover and prefix completion are deleted when the features
  move onto the index.

## 6. Broken code

- After `a.` with no name: a zero-width `Error { wanted: Member { recv } }` right after the `.`.
- Inside an unclosed call: the callee's entry carries its `targs`; an ambiguous callee records
  `Candidates`.
- Identifiers inside string interpolation holes are recorded with spans inside the string token.

## 7. Tests

- Golden cursor cases per resolution kind, each also with a broken statement after the cursor
  and an unclosed bracket before it (`testing.md` §2).
- Coverage invariant on the corpus: every identifier token of an item holds exactly one entry
  (two via `also`) or is on a listed exemption.
- Rollback: a probe's and a discarded trial's facts never reach the body's (§3). Nothing folds
  a token's entries: `resolved_since` asserts each token holds one, and the check harness misses
  a token with two. Its `probe-sites.cp` resolves each name a probe or a trial checks once
  (probes cannot be disabled: `counted_domain` picks a path from its trial), and
  `const-axis.cp`, `table-count-axis.cp`, `let-names-one-type.cp` and `type-args-once.cp` each
  name syntax a kept check reads twice.
- Ownership: every identifier token of a file is owned by exactly one of items and body.
- Rename oracle: renaming each declaration (locals, fields, methods, params with named args,
  trait groups, across files) and re-checking gives the same resolution graph (each use's
  `DeclKey`), not merely the same typed tree.
- Stale `DeclRef`: an edit above a local, inserting a same-named binder above it, and splitting
  a top-level statement run with a new fn: rename hits the same declaration or returns `Stale`.
- Migration oracle: old `facade::definition` vs the index on the corpus, every difference
  explained.

## 8. Build order

1. `probe.rs` + lint. 2. Defaults checked once as generic bodies, per-call copies.
3. Body recording, `PerField`, copies. 4. Items' `names`, the driver's `DeclKey` map. 5. Driver index, `name_at`/`declaration_at`/`uses`; hover and definition move onto it.
6. Broken-code holes and scope tree; completion and signature help.
