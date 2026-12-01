# 03. Front end: syntax, declarations, checker

The front end answers, per item, everything an editor needs and everything
lowering needs. It has no IR (01). Its three crates and their contracts:

## 3.1 Syntax (`cpl-next-syntax`)

Owns: tokens, the lossless tree, recovery, typed AST views, doc comments.

```rust
pub struct Parse { green: GreenNode, errors: Vec<SyntaxError> }   // Eq, Arc-shared nodes
pub struct ItemSyntax { item: ItemId, node: GreenNode, poisoned: Vec<LocalIx> }
pub fn parse(text: &Text, kind: FileKind) -> Parse;              // FileKind: Program | Library
pub fn item_nodes(p: &Parse) -> Vec<(ItemHead, TextRange)>;      // what item_tree reads
pub fn local_index(node: &GreenNode) -> LocalIndex;              // pre-order LocalIx <-> node
```

Invariants:

- **Lossless:** `parse(t).to_string() == t` for every input, including
  garbage (suite `lossless-syntax`, fuzzed).
- **Total:** the parser never panics and always yields a tree; unparseable
  regions become `Error` nodes. A subtree containing an `Error` node is
  **poisoned**: later layers check it as `Ty::Error`, report nothing inside
  it, and do not accept the program (verdict `Rejected` from the syntax
  error alone).
- **No semantics:** no name lookup, no knowledge of std, no decorators'
  meanings. Decorators are parsed generically (`@name(args)`); `decls`
  reads their meaning from the role table.
- `cpl-fmt` and highlighting read this crate directly; it is the only
  compiler crate tools may depend on.

## 3.2 Declarations (`cpl-next-decls`)

Owns: which modules a program loads, what every name means at item level,
every signature, the impl index and coherence, records, roles, synthesized
items. Never reads a body (a fn's body syntax is not even in its inputs:
`DeclInputs::item_head` returns the head only).

```rust
pub trait DeclInputs {
    fn item_tree(&self, m: &ModuleId) -> Arc<ItemTree>;
    fn item_head(&self, i: &ItemId) -> Arc<ItemHeadSyntax>;   // signature syntax only, no body
    fn scope(&self, m: &ModuleId) -> Arc<Scope>;
    fn signature(&self, i: &ItemId) -> Arc<Signature>;
    fn module_file(&self, m: &ModuleId) -> Result<FileId, Missing>;
}
pub fn item_tree(p: &Parse, m: &ModuleId) -> ItemTree;
pub fn scope(i: &dyn DeclInputs, m: &ModuleId) -> Scope;
pub fn signature(i: &dyn DeclInputs, item: &ItemId) -> Signature;
pub fn impls(i: &dyn DeclInputs, tr: TraitId) -> ImplIndex;
pub fn impl_choice(idx: &ImplIndex, tys: &[CTy]) -> Result<ImplRef, NoImpl>;

pub struct ItemTree { items: Vec<ItemEntry>, imports: Vec<Import>, errors: Vec<Msg> }
pub struct ItemEntry { id: ItemId, kind: ItemKind, vis: Vis, roles: Vec<Role> }
pub enum ItemKind { Fn, Struct, Enum, Record, Trait, Impl, TypeAlias, Domain, Const, Context, TopBlock }
pub struct Scope { names: BTreeMap<Sym, Resolution>, errors: Vec<Msg> }
pub enum Resolution { Item(ItemId), Module(ModuleId), Ambiguous(Vec<ItemId>), NotFound }
pub enum Signature {
    Fn(FnSig), Type(TypeSig), Trait(TraitSig), Impl(ImplSig), Const(ConstSig),
    Domain(DomSig), Context(CtxSig), Alias(Ty), Error,
}
pub struct FnSig {
    item: ItemId, owner: Option<ItemId>, self_mode: SelfMode,
    generics: Vec<GenericParam>,         // types, domains, value params (`P` of `Mod<P>`)
    bounds: Vec<Bound>,                  // `T: Ord`, associated-type bounds
    params: Vec<Param>, ret: RetDecl,    // RetDecl::Written(Ty) | Inferred
    uses: Vec<ContextRef>,               // context parameters (R09.1.4)
    lends: LendSummary,                  // what the signature says it borrows/yields; own reads this
    effects: Effects,                    // io, trap, nondeterminism: from signature + roles
    per_instance: bool,                  // body walks a type parameter's fields (R08.2.13)
    roles: Vec<Role>,                    // main, test, alt, check, interactor, intrinsic(Intr), law, ...
    errors: Vec<Msg>,
}
```

Rules:

- **Roles, not names.** Every behaviour std gets from the compiler is a
  role declared in source (`@role(op_add)`, `@intrinsic(raw_get)`,
  `@entry(test)`) and listed in the role table (`spec/core/12-powers.md`).
  `decls` turns attributes into `Role` values; no crate matches a string
  against `"std"`, `"core"`, a type name or a fn name (check
  `no-name-gates`, 08).
- **Coherence is `impls`' job.** Overlap, orphan rules, blanket impls with
  bounds, specificity: all decided when building `ImplIndex`, with
  diagnostics there. Every consumer (checker, link) asks `impl_choice`;
  there is one impl-selection fn in the codebase (check `one-owner`).
- **Operators are traits.** `a + b` is the `Add` role's trait method. There
  is no second channel for operator lookup.
- **Synthesized items** (derives, memo wrappers, jagged helpers) are real
  `ItemId`s with `Disamb::Synth(kind)` and source-free signatures; their
  bodies are ordinary `body` answers built from a `SynthBody` template.

## 3.3 Checker (`cpl-next-check`)

Owns: every type, every resolved callee, every conversion, every implicit
operation, pattern exhaustiveness, inferred return types, and all typing
diagnostics. After it, nothing infers.

### Units and answers

A **unit** is a fn item, a top-level block of a program file (`top(ModuleId)`
is one unit containing all top-level statements in order), or a const
initializer. Lambdas and nested fns are checked inside their unit.

```rust
pub struct BodyAnswer {
    key: AnswerKey,
    typed: TypedBody,                 // the tree below
    lambdas: Vec<LambdaInfo>,         // sorted by LambdaId = (owner ItemId, LocalIx)
    domains: Vec<DomMade>,            // domains/structs the body declares locally
    calls: Vec<CallSite>,             // (SourceId, callee ItemId, Targs, ImplRef?) - the body's edges
    requires: Vec<Requirement>,       // what a generic body leaves to each call (R06.4.17)
    msgs: Vec<Msg>,                   // typing diagnostics, every one with a SourceId
    unbuilt: Vec<Unbuilt>,            // features the checker refuses, with SourceId
}
pub struct TypedBody { params: Vec<LocalId>, locals: Vec<Local>, root: TExpr, ret: Ty }
pub struct TExpr { at: SourceId, ty: Ty, kind: TK }   // TK: the closed set of typed node kinds
```

Exact rules:

1. **Independence (S1/S2).** `body(i, item)` depends only on `item` and
   what it reads through `BodyInputs`. Checking A then B or B then A gives
   equal answers. No answer holds a reference to another answer or to
   checker state; no `Cx` survives the call.
2. **Generic once, per-instance only when declared.** A generic fn is
   checked once against its bounds. Only an item whose
   `FnSig::per_instance` is true has `instance(item, targs)` answers, and
   only link asks for them (through `LinkInputs::instance`, 05). The
   checker never walks call graphs to discover instances.
3. **No unknown types in accepted code.** `Ty::Infer(_)` never appears in a
   `BodyAnswer`; an unresolved variable is defaulted by the spec's rule or
   reported. `Ty::Error` appears only under a reported diagnostic or a
   poisoned subtree. Verified by the IR verifier after lowering
   (`untyped_sites` must be empty) and by the checker's own debug assert.
4. **Explicit implicit operations.** Every implicit conversion, auto-deref,
   widening, range-to-domain, method receiver adjustment is its own `TK`
   node (`TK::Convert { from, to, how }`), so lowering never decides one.
5. **Callees are resolved.** Every call node holds `Callee::Item(ItemId,
   Targs)`, `Callee::Method { trait, impl: ImplRef | Generic, .. }`,
   `Callee::Local(LocalId)` (fn value) or `Callee::Intrinsic(Intr)`. No name
   text after the checker.
6. **Return inference** is `return_type(ItemId)` with bottom `Never`;
   mutually recursive fns without written returns converge or get E-code
   "write the return type" (never an iteration cap).
7. **Ownership is not decided here.** The checker records syntax-level
   mode requests (`&`, `move`, `copy` written by the user) as `TK` nodes;
   it does not decide whether a use copies, moves or lends.
8. **Function-value sets are not closed here.** A fn-typed local's type is
   `Ty::FnVal(sig)`; which fns flow into it is link's job.
9. **One error per root cause.** A node whose operand has `Ty::Error`
   reports nothing. Diagnostics are sorted by `SourceId` in the answer.
10. **Constants**: a `const` reference in a type position (`Mod<P>`,
   array sizes) asks `BodyInputs::const_value`, which the driver answers by
   running the ordinary pipeline on the const's initializer (05, S7).
   The checker has no evaluator.

### What the editor reads from the front end

`hover`, `complete`, `goto`, `references`, `signature_help`, inlay types
and lints are built in the driver from `parse`, `scope`, `signature` and
`body`. Each typed node has a `SourceId`, so "type at cursor" is a lookup
in `TypedBody` by `LocalIx`, no re-check.
