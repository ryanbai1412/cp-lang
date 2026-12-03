# Name resolution facts from today's checker

> Status: draft v3 for review (2026-12-03), folding review 1's eight and review 2's six
> blocking issues. Part of
> `README.md`. Fills `check.md` §4's `TypedBody::resolved` (and the items' `names`,
> `features/navigation.md` §2) from the current checker, so hover, definition, references,
> highlights, rename, signature help and completion read one fact (`core.md` §8). The checker
> redesign keeps this interface and replaces the internals.

## 1. Owners

| Owner | Records | Where |
|---|---|---|
| **items** (`cpl-items`) | every identifier of a top-level item outside its body: signatures, `use` lines, item decorators and their arguments, `uses` clauses, generic parameter declarations, field/variant/param declarations, precondition and lend clauses, impl heads, trait method decls | `ItemNames` per item, query `names(item)` |
| **body** (`cpl-check`) | every identifier lexically inside a body: fn bodies, const initializers, top-level statement runs, nested fn headers and their decorators, `let`/lambda annotations, written type arguments, loop labels, default-argument expressions (each checked once as its own generic body, check.md 4b.4) | `TypedFn::resolved` (the generic check only, §4) |

The rule is lexical: an identifier inside a body's braces is the body's; anything else in an
item is the items'. No identifier has two owners or none (§7 checks this).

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
    Fn { fn_: FnId, call: Option<SourceId> },   // joins TypedFn::calls on the call's SourceId: targs
    Method { fn_: FnId, via: Option<FnId>, call: Option<SourceId> }, // chosen fn; `via` = trait decl through a bound
    Op { fn_: FnId, call: Option<SourceId> },   // operator spelled by name or symbol: the impl fn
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
    Label(DeclKey),            // a loop label use
    Error { wanted: Wanted },  // looked up, not found
}
pub enum Wanted { Value, Type, Member { recv: Ty }, Label { fn_: FnId } }
```

### 2a. Identity across revisions

Ids inside `Resolution` (`FnId`, `StructId`, `CtxId`, `SourceId`) are per-revision arena
indices: right for hover and signature help on this revision, never stored. What outlives a
revision is a `DeclKey`, built from paths and names only:

```rust
pub enum DeclKey {
    Item(ItemPath),                                  // fn, const, type, trait (overloads: path + arity)
    TopValue { item: ItemPath, name: String },       // each name of `let (a, b) = ..` its own key
    Local { item: ItemPath, name: String, binder: u32 }, // binder: offset of the binder in the item's text
    Param { fn_: ItemPath, name: String },
    Field { owner: ItemPath, name: String },
    Variant { owner: ItemPath, name: String },
    CtxField { ctx: ItemPath, name: String },
}
```

`ItemPath` is module path plus name (plus arity for overloads; plus the first statement's name
or text hash for a top-level statement run), never a block counter. Every `Resolution` maps to
its `DeclKey` through one function in the driver. A `DeclRef` is a `DeclKey` plus the revision
and a hash of the declaring item's text: if that item's text changed since, rename answers
`Stale` and `uses` answers empty. The LSP calls `name_at` again on every request, so a stale key
costs one lookup, never a wrong edit.

Rules:
- **R1** Exactly one entry per identifier token, from the committed generic check (§3, §4). A
  punned token is one entry with `also`; a field-walk token is one `PerField` entry. Spans of
  one item are disjoint and sorted.
- **R2** Synthetic bindings (`temp`, `$param`, checker slots) record nothing and do not count
  in `ordinal`.
- **R3** Recorded where the checker decides, never recomputed by a tool: `name.rs::name` (every
  branch incl. self field, `itself` (patched to the `let` binder's key once `let_bind` makes
  it), `TypeValue`, domain, variant), `member.rs` (`member`, `member_on`, `method_call`,
  `static_call`, `ctx_read`, `@memo` `f.clear`, `@aka`), `call.rs` (`overloaded_value`,
  `call_named`, `punned`, labels), `lambda.rs` (`filled`, `forwarding`, `defaulted_fn_value`,
  params), operators, binders (`bind_as`, `let_bind`, `var a: T`, `for`, params).
- **R4** A body with errors records every token it checked; an unresolved token records
  `Error { wanted }` and has a diagnostic (check.md 4b.2), except `ParamMember`, which is not an
  error.

## 3. Speculation

Probes (`assign.rs` `filled_ty`/`probe_ty`, `cell.rs`, `index.rs`, `stmt.rs`, `pair.rs`,
`member.rs::lent_recv`, `domain.rs::counted_domain`, `nested.rs::nested_sig`) check and then
discard. `probe.rs` owns every rollback: `mark()`, `rewind(mark)` (for a probe whose mark and
rollback sit in different fns) and `probe(|cx| ..)`. A `Mark` covers everything a check outputs
or a later branch reads: errors, obligations, `refused_names`, `assigning`, `resolved` and the
scope tree. The `bare-truncates` arch rule counts `truncate`/`drain`/`clear` of those outside
`probe.rs` and must stay 0; a `split_off` whose messages are said again (instances, field walks)
is not a rollback. A rewound probe leaves no entry.

## 4. Copies

Only the generic check records. Instance copies (`unify.rs::nested` with `inst`), context
copies (`copy != 0`) and `at_impl` copies of trait default methods record nothing; the trait's
own generic check (with `Self` a parameter) records for its default methods, and copy 0 is
always checked for `uses` fns. Debug builds assert each context copy would have recorded the
same list. A member of a type parameter resolved per instance records `ParamMember`. Calls
through a bound, operators and value calls get `TypedFn::calls` rows like direct calls.

## 5. Driver index and API

- Per file: item and body entries mapped to file spans (as `view.rs::types`), sorted, with the
  scope tree (block spans and binder offsets, recorded by the body checker beside `resolved`)
  for identifier completion.
- `FileApi::name_at(offset) -> Option<(Range, DeclRef)>`, `declaration_at`,
  `Snapshot::uses(&DeclRef)`. `DeclRef` wraps `DeclKey` plus the revision and the name; a
  `DeclRef` whose key no longer names a binder of that name answers `Stale` (core.md §3a).
- `uses` covers every file of the workspace (open or not); a module shared by two roots is
  indexed once per root and answers are merged by `DeclKey`; a token the roots resolve
  differently is reported as a conflict, not merged.
- The trait rename group (trait decl, impl methods, `via` calls) is an items query.
- `facade.rs`'s `word_at`, `item_at` hover and prefix completion are deleted when the features
  move onto the index.

## 6. Broken code

- After `a.` with no name: a zero-width `Error { wanted: Member { recv } }` right after the `.`.
- Inside an unclosed call: the callee's entry carries `call`, whose `TypedFn::calls` row has
  the type arguments; an ambiguous callee records `Candidates`.
- Identifiers inside string interpolation holes are recorded with spans inside the string token.

## 7. Tests

- Golden cursor cases per resolution kind, each also with a broken statement after the cursor
  and an unclosed bracket before it (`testing.md` §2).
- Coverage invariant on the corpus: every identifier token of an item holds exactly one entry
  (two via `also`) or is on a listed exemption.
- Rollback: in debug builds every `rewind` asserts the output lists equal their state at the
  mark (probes cannot be disabled: `counted_domain` picks a path from its probe).
- Ownership: every identifier token of a file is owned by exactly one of items and body.
- Rename oracle: renaming each declaration (locals, fields, methods, params with named args,
  trait groups, across files) and re-checking gives the same resolution graph (each use's
  `DeclKey`), not merely the same typed tree.
- Stale `DeclRef`: an edit above a local, inserting a same-named binder above it, and splitting
  a top-level statement run with a new fn: rename hits the same declaration or returns `Stale`.
- Migration oracle: old `facade::definition` vs the index on the corpus, every difference
  explained.

## 8. Build order

1. `probe.rs` + lint. 2. Calls rows for trait/operator/value calls; defaults checked once.
3. Body recording, `PerField`, copies. 4. Items' `names`, the driver's `DeclKey` map. 5. Driver index, `name_at`/`declaration_at`/`uses`; hover and definition move onto it.
6. Broken-code holes and scope tree; completion and signature help.
