# Name resolution facts from today's checker

> Status: draft v2 for review (2026-12-03), folding review 1's eight blocking issues. Part of
> `README.md`. Fills `check.md` §4's `TypedBody::resolved` (and the items' `names`,
> `features/navigation.md` §2) from the current checker, so hover, definition, references,
> highlights, rename, signature help and completion read one fact (`core.md` §8). The checker
> redesign keeps this interface and replaces the internals.

## 1. Owners

| Owner | Records | Where |
|---|---|---|
| **items** (`cpl-items`) | every identifier in signatures, `use` lines, decorators, `uses` clauses, generic parameter declarations, field/variant/param declarations, impl heads, trait method decls | `ItemNames` per item, query `names(item)` |
| **body** (`cpl-check`) | every identifier the body checker reads in a fn body, a const initializer, or a top-level statement run | `TypedFn::resolved` (copy 0 only, §4) |

A tool reads both through one driver index per file (§5); neither owner recomputes the other's.

## 2. The fact

```rust
pub struct Resolved {
    pub item: ItemId,          // the item whose text holds `at` (the top body spans many)
    pub at: Span,              // the identifier token, item-relative; zero-width only for §6's holes
    pub to: Resolution,
    pub also: Option<Resolution>, // a punned token (`f(x:)`, `S(x:)`, punned patterns): label + value
}
pub enum Resolution {
    Binds(DeclKey),            // a binder: let/pattern/param/for/lambda param/nested fn name
    Var(DeclKey),              // a read or write of a binder or top-level value
    Fn { fn_: FnId, call: Option<CallNo> },     // CallNo indexes TypedFn::calls: targs at the call
    Method { fn_: FnId, via: Option<FnId>, call: Option<CallNo> }, // chosen fn; `via` = trait decl when through a bound
    Op { fn_: FnId, call: Option<CallNo> },     // operator spelled by name or symbol: the impl fn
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
    Error { wanted: Wanted },  // looked up, not found
}
pub enum Wanted { Value, Type, Member { owner: TypeRef }, Label { fn_: FnId } }
pub enum DeclKey {
    Item(ItemId),              // fns, consts, types, top-level values (normalised: VarRef::Global
                               // and VarRef::Named(Top(k)) both become the TopValueId's item)
    Local { item: ItemId, name: String, ordinal: u32 }, // ordinal: same-named non-synthetic binders before it
    Param { fn_: FnId, index: usize },
    Member(FieldRef),
}
```

Rules:
- **R1** Exactly one entry per identifier token, from the committed check (§3). A punned token
  is one entry with `also`. Spans of one item are disjoint and sorted.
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
`domain.rs::counted_domain`, `nested.rs::nested_sig`) check and then discard. One
`Mark { errors, obligations, resolved }` and `speculate(|cx| ..) -> (T, kept: bool)` replace
every hand-written truncate pair; an `arch` lint forbids a bare `errors.truncate` in
`cpl-check`. A discarded probe leaves no entry.

## 4. Copies

Instance copies (`unify.rs::nested` with `inst`) and context copies (`copy != 0`) record
nothing; copy 0 is always checked for `uses` fns. Debug builds assert each context copy would
have recorded the same list. A member of a type parameter resolved per instance records
`ParamMember`.

## 5. Driver index and API

- Per file: item and body entries mapped to file spans (as `view.rs::types`), sorted, with the
  scope tree (block spans and binder offsets, recorded by the body checker beside `resolved`)
  for identifier completion.
- `FileApi::name_at(offset) -> Option<(Range, DeclRef)>`, `declaration_at`,
  `Snapshot::uses(&DeclRef)`. `DeclRef` wraps `DeclKey` plus the revision and the name; a
  `DeclRef` whose key no longer names a binder of that name answers `Stale` (core.md §3a).
- `uses` covers every file of the workspace (open or not); a module shared by two roots is
  indexed once per root and answers are merged by `DeclKey`.
- The trait rename group (trait decl, impl methods, `via` calls) is an items query.
- `facade.rs`'s `word_at`, `item_at` hover and prefix completion are deleted when the features
  move onto the index.

## 6. Broken code

- After `a.` with no name: a zero-width `Error { wanted: Member { owner } }` right after the `.`.
- Inside an unclosed call: the callee's entry carries `call`, whose `TypedFn::calls` row has
  the type arguments; an ambiguous callee records `Candidates`.
- Identifiers inside string interpolation holes are recorded with spans inside the string token.

## 7. Tests

- Golden cursor cases per resolution kind, each also with a broken statement after the cursor
  and an unclosed bracket before it (`testing.md` §2).
- Coverage invariant on the corpus: every identifier token of an item holds exactly one entry
  (two via `also`) or is on a listed exemption.
- Probe equivalence: resolutions with probes and with probes disabled agree.
- Rename oracle: renaming each declaration (locals, fields, methods, params with named args,
  trait groups, across files) and re-checking gives the same resolution graph (each use's
  `DeclKey`), not merely the same typed tree.
- Stale `DeclRef`: an edit above a local, then rename hits the same local or returns `Stale`.
- Migration oracle: old `facade::definition` vs the index on the corpus, every difference
  explained.

## 8. Build order

1. `speculate` + lint (no behaviour change). 2. Body recording with `DeclKey` normalisation and
copies. 3. Items' `names`. 4. Driver index, `name_at`/`declaration_at`/`uses`; hover and
definition move onto it. 5. Broken-code holes and scope tree; completion and signature help.
