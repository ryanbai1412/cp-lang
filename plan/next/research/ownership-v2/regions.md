# Marks are regions: what that implies for the rest of the language

> Superseded 2026-12-01: marks were dropped (decision 766). Kept for the analysis; the
> current proposal is `whats-new.md`.

Ryan (2026-12-01): "`@xs` is basically just a lifetime right? i just want us to think through
the implications this has on the rest of the language." Yes: a mark is a region, named by the
places it borrows instead of by a variable. This note settles what kind of region it is and
walks every part of the language for consequences.

## 1. What kind of lifetime it is

Spec ch. 5 §13a says lends are "second-class: never in a type, never past the caller's block".
v2 keeps the second half and drops the first: a mark sits in a type argument. The design rule
that keeps this from becoming Rust's lifetime system:

- **Regions are named only by places in scope**: a local or param of the current body, or, at
  a call, the call's arguments (`lends(xs)`). There are no region variables (`'a`), no outlives
  bounds (`'a: 'b`), no region params on structs, no variance to learn.
- **A value whose type mentions a mark is a lent value** (R6) and stays second-class: it lives
  at most as long as the block of its sources, freezes them while alive (R7), and leaves a fn
  only through a declared `lends` result. So a mark never has to be named outside the fn that
  owns its source, and the only region relation is place containment (freezing `ys` freezes
  what `ys` borrows).
- **Generic code is region-polymorphic for free**: `T` may be bound to a marked type, the body
  never sees it, and the mark comes back out in the result type at the call. This is the one
  thing Rust needs lifetime parameters for that we get from ordinary type parameters.

Alternative considered: keep lends out of types (the old "the mode is not in the type"). Then a
list of lent items has no type, and either `collect` must clone (the 138-clone std of the old
p1.7) or the caller must read `collect`'s body (decision 758, which broke O2). A lent `T` also
lays out differently (a pointer), so it is in the instance key either way; the type is the
honest place for it. Requirements' non-goal "lifetimes, references stored in types beyond
second-class lends" is amended to: no region variables, and marked values stay second-class.

## 2. Consequences, part by part

| Part | Consequence | Rule |
|---|---|---|
| Signatures | A result's marks are written or the result is owned: `-> lends T` (a place), `-> List<lends(xs) Str>` (owned list, borrowed items). Unwritten is owned, so a body that returns borrowed items without saying so is an error in that body. | design 4 (A15) |
| Read params | Marks don't matter to the body: reading a read param's items already gives lends of the param. So a read param accepts any marks, `fn solve(names: List<Str>)` takes `xs.filter(p).collect()`, and each mark shape is its own instance. Elided-lifetime behaviour without syntax. | new: read-param mark polymorphism |
| `mut`/`var` params | Marks do matter: the body may store owned values into or move items out of them. Their marks are as written (owned unless `List<lends Str>`); passing a marked list to `mut out: List<Str>` is an error at the call with a fix ("clone the items, or take `List<lends Str>`"). | design 4 (A1, A16) |
| Locals | Marks inferred once per body like element types; a written local type elides marks; never changes after declaration. | design 4 (A16) |
| Structs | A struct holds borrowed items only through a type parameter (`Filtered<S, T>`). A non-generic field is owned. Constructing a struct with a lent argument makes the struct lent (R05.4.4, unchanged). No region params on structs. | unchanged R05.7.2 |
| Enums, optionals, tuples | `?Str` holding a lent `Str` is `?lends(xs) Str`; `best = Some(x)` over a list lends the list. | R6 |
| Traits and impls | Impl selection ignores marks: `impl Show for List<T>` covers `List<lends(xs) Str>`. Coherence and impl search see no marks; only instances do. A lending impl (List's `iter`) is where marks enter a generic. | design 4 (A12) |
| Closures | A closure capturing a lend is lent; its fn type carries the mark like a type argument; a lending closure can't be returned or stored past its source. | design 6 |
| Generators | May yield lends of params only; a generator value with a lent argument is lent. | design 5 |
| Top level, globals | Main-program top-level `var`s are locals of one fn, so marks between them work as in any body. Library top-level `let`s are constants and hold no marks. `@cache` fields hold no marks from call arguments. | R05.11, R05.10a |
| Domains | Unrelated: a domain is a type, not a region; a table indexed by `t.Pre` borrows nothing. | unchanged |
| Maps and sets | `HashMap<lends(s) Str, Int>` is a local map keyed by borrowed strings, no key copies, as long as `s` is unwritten. | follows |
| Recursion | Marks are bound per call from signatures, so recursion needs no fixpoint over regions. | follows |
| Type inference | Marks are a separate, simpler pass over the same body after types: union of sources, no unification of region variables. Linear per body. | O11 |
| Diagnostics | An error that blames a mark names the call that bound it: "`ys` borrows `xs`: its items come from `xs.filter(p)` (line 3)". Hover shows `List<lends(xs) Str>`. | design 4 |
| Lowering and codegen | A lent `T` is a pointer; the instance key carries lent vs owned per type argument, not which source. The interpreter uses the same keys. Pointers are valid because sources are frozen. | design 4 (A2) |
| Code size | Each lent/owned shape of a generic is a separate C++ instance, and the C++ limit is 32 KB (decision 762). Mitigation: the emitter shares one template across shapes where C++ templates already would (`T*` vs `T` is a template argument, not a copy of the code). To measure in p1.7.5. | risk |
| Incrementality | Marks come from signatures and per-body inference only; a callee body edit never changes them. | O2 |
| Editor | Marks are per-body facts, available at definition time for hover and inlay hints. | O12 |
| Docs | One added sentence to the six: "a borrowed value's type says what it borrows, `List<lends(xs) Str>`, and it can't outlive or be changed under that". §13a's "never in a type" becomes "never past their sources' block". | spec ch. 5 §1, §13a |

## 3. Where it hurts

1. **Accidental borrowing.** `let ys = xs.filter(p).collect()` then `xs.push(..)` is an error on
   heap items; the fix (`.cloned()`) is visible but surprising once. At most 36 corpus sites;
   count exactly once the checker runs. The error must offer `.cloned()`.
2. **`mut` sinks of borrowed items.** A helper `fn add_all(mut out: List<Str>, ..)` can't take
   lent items without writing `List<lends Str>`. Rare in contest code; std uses generics.
3. **Instance growth** against the 32 KB limit (above).
4. **One more concept to teach.** Paid for by removing ~110 clones and ~90 `Clone` bounds
   from std (validation.md) and by `collect` no longer copying.

## 4. Open

- Spelling: `List<lends(xs) Str>` in hover; whether users may write `lends` without sources in
  a `mut` param (`List<lends Str>`, meaning any outside source) or must go generic.
- Whether read-param mark polymorphism should also cover `mut` params whose body never stores
  into the item type (it can't be known from the signature, so likely no).
