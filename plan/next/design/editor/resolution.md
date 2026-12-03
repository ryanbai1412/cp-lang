# Name resolution facts from today's checker

> Status: draft for review (2026-12-03). Part of `README.md`. Fills `check.md` §4's
> `TypedBody::resolved` from the current checker so hover, definition, references,
> highlights, rename, signature help and completion read one fact (`core.md` §8,
> `features/navigation.md`), and the checker redesign keeps the interface and replaces
> the internals.

## 1. The fact

Each checked body (a fn, a const initializer, the top-level code of a module) records, beside
its typed tree, every name occurrence it resolved:

```rust
pub struct Resolved { pub at: Span, pub to: Resolution }   // `at`: the name token, item-relative
pub enum Resolution {
    /// The binding of a local or a top-level value: `let x`, a pattern name, a parameter.
    Binds(VarRef),
    /// A read or write of one.
    Var(VarRef),
    Fn(FnId),                    // a fn item named bare or by path, called or as a value
    Const(ConstId),
    Field { owner: Ty, index: usize },
    Method { owner: Ty, fn_: FnId },        // a member fn, by its impl or trait decl
    TraitFn { tr: TraitId, method: Sym },  // chosen per instance (TK::CallTrait)
    Variant { enum_: EnumId, index: usize },
    Type(TypeRef),               // a written type: struct, enum, trait, alias, domain, param
    Module(ModuleId),            // the first segment of a path
    /// Looked up and not found; `wanted` is what the position accepted (value, type, member
    /// of `owner`), the input completion reads.
    Error { wanted: Wanted },
}
```

Rules:
- **R1** One entry per name token the body checks, in source order, spans disjoint. A
  token checked twice (a retried call, a context copy) keeps the first entry; instance copies
  (`unify.rs` `nested`) record nothing, so generic bodies resolve once over their parameters.
- **R2** A synthetic binding (checker slots, temporaries, `$param`) records nothing.
- **R3** The resolution is recorded where the checker decides it, never recomputed by a
  tool: `name.rs::name` per branch, `member.rs` (`member`, `member_on`, `method_call`,
  `static_call`), pattern and `let` binders (`bind_as`, `let_bind`, the `var a: T` path),
  lambda and fn parameters, and the type-reading paths.
- **R4** A body with errors still records every name it checked (recovery.md R2); an
  unresolved name records `Error` with what was wanted, never nothing.
- **R5** `Binds` spans are the binder's name token, so definition of a local is its entry.

## 2. Where it lives

- `TypedFn::resolved: Vec<Resolved>` for fn bodies; the top-level code's and const
  initializers' lists ride beside their typed statements.
- The driver turns item-relative spans into file spans once per file (as `view.rs::types`
  does) and keeps a sorted index; `FileApi::name_at(offset)`, `declaration_at`, and
  `Snapshot::uses(decl)` read only that index. `DeclRef` for a local is `(item, VarRef)`;
  for an item, its `ItemId`.
- `facade.rs`'s `word_at`, `item_at`-based hover and prefix completion are deleted when the
  features move onto it.

## 3. Tests

- Golden cursor cases per resolution kind, each also with a broken statement after the
  cursor and with an unclosed bracket before it (`testing.md` §2).
- An invariant check over the corpus: every `NameRef` token in a checked body has exactly one
  entry; `Binds` and `Var` agree on `VarRef` for every local; no entry in a synthetic span.
- Rename round trip: renaming each local of a corpus program by its entries and re-checking
  gives the same typed tree.

## 4. Open questions

- Q1 Context copies: record on copy 0 only (R1) or merge.
- Q2 Whether `Type` resolutions come from `cpl-items` (signatures) or the body checker only.
