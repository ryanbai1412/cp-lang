# Contract 2: syntax → declarations

Answers "what does this name mean" without looking inside any body.

## What crosses

```rust
struct ModuleDecls {
    module:  ModuleId,
    imports: List<Import>,
    decls:   Map<DeclId, Decl>,
    scopes:  ScopeTree,                 // name → DeclId | LocalBinding, at each point
    impls:   List<Impl>,
}
struct Decl {
    id: DeclId, kind: Fn | Struct | Enum | Trait | Domain | Const | Alias | Context | Attribute,
    visibility, doc, attributes: List<AttrUse>,
    generics: List<Param>,              // each with kind (Type | Domain | Const | Pack) and bounds
    signature: Signature,
}
struct FnSignature {
    params:  List<ParamSig>,            // name, label, type, mode (value | mut | lend), default
    result:  Declared(Type) | Derived(UnitId),   // Derived: ask contract 3 for the body's type
    lends:   List<LendClause>,          // which parameters the result borrows from
    uses:    List<ContextId>,
    preconditions: List<ExprSyntax>,    // leading asserts over parameters; lowered in the caller
    captures: Derived(UnitId),          // for a fn declared inside a program file
    value_params: List<ValueParam>,     // run-time values its types mention
}
struct Impl { trait_: DeclId, for_: TypePattern, where_: List<Bound>, assoc: Map<Name, Type>, methods }
struct Interface { decls, impls, hash: InterfaceHash }     // what another library can see
```

Two queries live here and nowhere else:

```rust
fn lookup_member(recv: Type, name: Name, from: ModuleId) -> Result<Candidate, Ambiguity>
fn solve(type_: Type, bound: Bound, env: Bounds) -> Result<ImplChoice, NoImpl | Overlap>
```

## Producer guarantees

- The module graph is acyclic, or the cycle is one error.
- **Coherence:** at most one impl applies to a trait and a type. An
  overlap is an error where the second impl is written.
- `lookup_member` has one fixed order: own members, then traits, then
  free functions by specificity; the calling module wins a tie; a
  remaining tie is an error. A candidate from another library that
  beats a fitting one from the calling library is an error with a fix.
- Core types (`Int`, `List`, `Str`) are ordinary `Decl`s. There is no
  second table.
- Every attribute use is classified: marker, decorator (a library
  function), or directive (closed list in the spec).
- A `Derived` result type or capture set has a value. A caller depends
  on that value, not on the body.

## Consumer may assume

- A `DeclId` survives edits to bodies and to other declarations.
- A signature's types are fully resolved or are the error type with a
  diagnostic already recorded.

## Must never

- No consumer may test a declaration's name to decide behaviour ("is
  this `List`"). It asks for a marker or an impl.
- No consumer may resolve a member by its own search.

## Ids

- A fn, struct, trait, const or context id is an `ItemNo`: the number an append-only
  `Interner` gave its `ItemKey` (its item, and its place among that item's declarations of
  its kind), made of its module's place among the layer's modules and the key's place among
  that module's keys, first seen first. A module's numbers so never depend on what the
  modules before it declare, and a module's declarations made alone are numbered as in the
  whole. The number still depends on what was interned before, so:
  - an id is `Copy`, `Eq` and `Hash`, with no `Ord` and no `Display`;
  - order goes through the declarations (`cpl_next_ir::order::Keys`: where each was built,
    module order then the order it is written in), never through the number;
  - no output iterates a hash map or set keyed by an id; it sorts first, by `Keys`;
  - nothing is kept by an id: what persists names the `ItemId`.
- Checked by: a test that counts every std number from the other end (the last place
  first, and the last key in it), and gets the same C++, stdout and diagnostics byte for
  byte for programs over it.

## Names

- A name's `Sym` is its text hashed (SipHash-2-4 under a fixed key, decision 730), not the
  order it was first interned in. The same text has the same `Sym` in every answer: a std
  module's read, a component's declarations, a body's own names. So answers join as a union
  of their names, with nothing renumbered.
- Like an id, a `Sym` is `Copy`, `Eq` and `Hash`, with no `Ord`: what reaches output sorts by
  text or place, and nothing iterates a hash map keyed by `Sym` into output.
- Two texts with one `Sym` stop the compiler as an internal error, never a program's
  diagnostic (`sym::collided`).
- Checked by: the reference vectors of SipHash-2-4; a test forcing two names onto one `Sym`;
  and the renumbered-seeding test, which also interns std's names in reverse module order
  first and gets the same C++, stdout and diagnostics byte for byte.

## Std groups

- Std's declarations are made group by group (`std_components`): a group is the modules that
  read one another, and it is built over the merged declarations of the groups it reads.
- A module's edges come from the names it reads: its `use` lines, and the core every module
  reads. An attribute naming nothing adds no edge: `@derive` sits on the trait, so a struct
  gets a derived impl without its module reading the trait's.
- What a group cannot see is made after the merge, over every group's declarations
  (`std_derived`): each `@derive` impl a std struct lacks, and each domain's `Uniform` and
  `Random` rows. Each is keyed by its struct's or domain's item and sorted into that item's
  module place, so the order of std's declarations is still module place, then row.
- Groups merge in `StdModules` order with no renumbering: ids and `Sym`s are already the same
  in every group's answer (Ids, Names).
- Checked by: a test that std made by groups declares what std made whole does, and a test
  that a module that writes no `use` of a trait's module gets no edge to it.

## Checked by

- Compiler-held: later layers get `DeclId`s, not names; the name table
  is private to this crate.
- Test: copy a std module under a new name; programs using the copy
  behave the same and emit the same C++ apart from names.
- Scan: no string comparison against a std name outside `core`.

## Open

- **Declarations inside a body.** A struct, type or domain may be
  declared inside a function, or below `@!multitest`, and use that
  body's run-time values (R01.9.1). Such a declaration is not in
  `ModuleDecls`. It is exported by the unit that contains it
  (contract 3), its `DeclId` includes that unit, and its signature
  names the body's value parameters. Not yet worked through.

- `Derived` signatures make this layer depend on contract 3 for one
  unit. The dependency is by demand with a cycle check; recursion
  without a declared result type is the cycle to specify.
- Signatures that need a constant computed by library code depend on
  contract 5 (raw IR) and the reference interpreter. Same demand rule.
- Whether preconditions are a declared clause or "leading asserts".
- **Audit 4, finding 2. In a program file this layer is not below
  the typed tree.** `domain V = 0..n` runs where it is written and
  needs the type of `n`; hoisted functions with no result type have
  signatures that depend on `V`. A program that does all of this runs
  today. So inside a program file, signatures and statement units are
  computed by demand over each other, with a cycle check. The layer
  order holds for library modules only.
- **R06.1.7:** every capture of a hoisted function must be initialized
  before the first call. That is a "definitely initialized" check in
  contract 4 that reads the callee's capture set. Nothing enforces it
  today (verified bug).
- **Audit 4, finding 6.** The spec says the decorator set is closed
  (about 25 names, unknown is E0107); the design said libraries may
  declare their own. At least twelve entries change checking or
  lowering and four are std-only. Each needs a class or a language
  feature. A decision for Ryan: may a library declare a decorator.
- A `DeclId` path needs the enclosing block: two structs named `P` in
  the two arms of one `if` compile today.

## Round 5 (2026-11-25, not yet reviewed)

- **Summaries are part of this contract.** Each declaration carries a
  derived `Summary` (effects, lends, called parameters, mode
  variables, witnesses), computed by demand like result types. See
  `representation.md`. Callers are checked against summaries, never
  against bodies.
- **Types written in a body can declare.** `let a: [0..n]Int` makes an
  index type. Turning written types into types is pure for signatures
  and not for bodies (slice finding 17).
