# Ownership v2: one model (stage 5 draft, blind)

Written from `requirements.md`, `evidence.md` and `prior-art.md` without consulting spec ch. 5;
the comparison is section 9. Status: draft, before paper validation and the adversarial pass.

## 1. The model in six sentences

1. A plain value (no heap part) copies; every other value has one owner, and `.clone()` is the
   only deep copy.
2. A value is either owned or lent from named places; a lent value is a pointer that may not
   outlive, or see a write to, what it is lent from.
3. A parameter is read (lent to the callee), `mut` (lent for writing) or `var` (moved in).
4. A result or a yielded item is owned unless its signature says `lends`, which names the
   parameters it is lent from (all read parameters when unnamed); `lends mut` returns a
   writable place.
5. Lent-ness flows through type arguments: a `T` bound from lent items (walking a list) is a
   lent `T`, so whatever a generic function builds from it lends what those items lend.
6. A closure is a struct of its captures: plain, owned or lent according to them.

Everything below is the precise form; each rule says what it checks and where.

## 2. Values and kinds

| Kind | Example | Copy | Move | Lifetime |
|---|---|---|---|---|
| plain | `Int`, `(Int, Bool)`, fn with plain captures, any `lends` of a plain type | implicit | n/a | free |
| owned heap | `List<Str>` local, `var` param, owned result | `.clone()` | binding, `var` arg, return, yield | owner's scope |
| lent(P) | read param, `xs[i]`, item of a list walk, `lends` result | `.clone()` gives owned | the lend itself copies (it is a pointer) | while every place in P is alive and unwritten |
| lent mut(P) | `mut` param, `lends mut` result | no | no (reborrow per use) | while P is alive; P untouched meanwhile |

A plain value is never lent: lending a plain value copies it (zero cost, no lend tracked).

A binding's kind is per assignment: `var acc = m.id` starts lent from `m`, and
`acc = m.op(acc, x)` makes it owned. Std moves out of a raw slot it then treats as dead with a
private `raw_take`; users move out with `pop`, `drain`, `swap` and `replace`.

## 3. Signatures

```
fn f(a: A, mut b: B, var c: C) -> R                 # R owned
fn get(self, i: Int) -> lends T                     # lends self (unnamed = read params)
fn pick(a: Str, b: Str, first: Bool) -> lends(a, b) Str
fn at(mut self, i: Int) -> lends mut T              # a writable place in self
fn each(self) -> yields lends T                     # items lent from self
fn map(self, f: T -> U) -> yields U                 # items owned (computed)
fn drain(mut self) -> yields T                      # items moved out of self
fn add(self, o: Self) -> Self ; fn add_assign(mut self, o: Self)
```

- `mut` and `var` parameters never lend a result implicitly; `lends` names read params only
  (and `lends mut` names `mut` params only).
- A trait method fixes its receiver and parameter modes; impls match them exactly. A trait may
  offer both forms under two names (`each` / `drain`), never one name with two modes, with one
  exception: a place pair.
- A place pair is a read form and a `mut` form of one name, both returning places:
  `fn last(self) -> lends T` and `fn last(mut self) -> lends mut T`. The call picks a form from
  syntax alone: the `mut` form where the call is written (`=`, `+=`), passed to a `mut` param or
  is the receiver of a `mut` method; the read form elsewhere. `xs[i]` is this rule over `at`, so
  std has no `get_mut`/`last_mut` twins (A14). Forms differing in anything else, such as owned
  versus lent items (`each`/`drain`), take two names.
- A `lends` result whose type is plain at the call holds nothing: the call returns a copy.
- A store through a place (`b[0] = x`, `b.f = x`, a `lends mut` result) is a store into the
  place's root container: a lent value stored there makes the container lend it (A11).

## 4. Lent type arguments (the generic rule)

At each call, each type argument is bound owned or lent(P), P a set of the call's read
arguments. It is lent(P) exactly when it is bound from a lent item type in a signature: an
item of `yields lends T`, a `lends T` result, or the element of a lent argument's walk; P is
the arguments those come from. Plain types are always bound owned.

A trait's item type may be lent by an impl: under `trait Seq<T>: fn iter(self) -> yields T`,
List's impl writes `fn iter(self) -> yields lends T` and Mapped's writes `yields U`. Solving
`S: Seq<T>` at a call through a lending impl binds `T` lent from the arguments whose types
mention `S`; those must be read arguments, since a generic body treats the items as owned `T`
and could write a `mut` source or drop a `var` one under them (A12). So `xs.filter(p)` binds
`T = Str@xs` from List's impl, and Filtered and `collect` pass it through.

Inside a generic body, `T` is opaque and heap-like (unless `T: Copy`): values of type `T` move,
never copy; they may be stored in any `T`-typed slot (the mark travels with the type). A body
never learns the mark, so it is checked once. At the call, a result whose type mentions a lent
type argument lends P.

`x.clone()` on `x: T` returns `own T`: `T` with its mark removed. `own T` is written only in the
few std signatures that promise fresh values (`cloned`, `to_list`); users never need it.

An adapter keeps its source with a lend: `filter<S: Seq<T>, T>(self: S, p: T -> Bool) ->
lends(self) Filtered<S, T>`, so `xs.filter(p)` costs \(O(1)\) and moves nothing. A temporary
lent by a `let` initializer lives as long as the binding, so `let m = xs.filter(p).map(f)`
keeps its `Filtered` temporary alive and lends `xs` through it (A13).

Consequences, all from signatures: `xs.collect()` on `List<Str>` is a list lent from `xs` (no
copy); `xs.map(f).collect()` is owned (no copy, no `Clone` bound); `xs.cloned().collect()` is
an owned deep copy, visible in the code; `xs.min()` on `List<Str>` lends `xs`; on `List<Int>`
it is a plain copy. `heads<T>(xs: List<T>) -> List<T>` binds `T` owned (from the list's type
argument, not from an item), so it returns an owned list, and its body must clone `xs[0]`
because `xs[0]` is lent and an owned `List<T>` can't hold it.

A call that binds `T` lent from an argument it also takes by `var` is an error (the items would
outlive their source). A type argument bound from several arguments takes the union of their
marks, and after the call every `mut` argument whose type mentions it lends that union
(adversarial A1). Marks are part of the instance key: lowering lays out a lent `T` as a pointer
(A2).

**Writing marks.** A mark is written `lends(P)` before a type argument: `List<lends(xs) Str>` is
an owned list whose items borrow `xs`, which is what `xs.filter(p).collect()` returns. Hover,
diagnostics and docs show marks in that spelling; `Str@xs` is shorthand in these notes only.
`lends` before a result means a place inside its sources, never a container of borrowed items,
so a caller knows the layout from the signature (A15):

```
fn window(xs: List<Str>, l: Int) -> lends List<Str>     # a view: a pointer into xs
fn evens(xs: List<Str>) -> List<lends(xs) Str>          # a new list of pointers into xs
fn names(xs: List<Str>) -> List<Str>                    # a new list of owned strings
```

A signature's marks are fixed: unwritten means owned. A local's marks are inferred once over
its body, like its element type, and never change after it is declared: in `var out = []`
followed by `for x in xs: out.push(x)`, `out` is `List<lends(xs) Str>` from its declaration.
A written local type leaves its marks inferred (`var out: List<Str> = []` is the same program).
So the `mut`-argument rule (A1) is a constraint on the inferred marks of the `mut` argument,
not a change to its type; for a `mut` param, whose marks the signature fixes, it is an error
(A16). Inference is per body and reads only signatures, so it keeps checking once and
incremental.

A diagnostic that blames a mark names its origin: "`ys` borrows `xs`: its items come from
`xs.filter(p)` (line 3)", from the call that bound the type argument.

## 5. Loops and generators

- `for x in s` calls `s.each()`; the item's kind is the yield's kind. Lent items borrow the
  walked value (not the iteration): they may be kept after the iteration while `s` is unwritten.
  `best = Some(x)` over a list compiles and lends the list.
- Owned items move into `x` each iteration.
- A generator yielding a lend of its own locals is an error: it can only yield owned values or
  lends of its parameters (nothing else outlives a resume).
- `xs.drain()` (and `for x in var xs` sugar: open) moves elements out.

## 6. Closures

A closure is an anonymous struct whose fields are its captures, each captured as:
plain copy; move (an owned local at its last use, read-only in the body, or a `var` capture
list item); read lend; write lend. The closure value is plain if all fields are plain, owned if
any field owns heap, lent(P) if any field is a lend. Its fn type carries the mark like a type
argument, so `List<Int -> Int>` of lending closures is lent.

Write lends are taken per call: between calls the captured place may be read and written by
its owner (keeps `inc(); print(cnt); inc()`). A closure with a write capture can't be stored or
returned (it is second class), since per-call lending needs the owner's frame.

An owned closure is `Clone` when its captures are; `let g = f` moves an owned closure.

## 7. Copy and Clone

`Copy` = plain by shape, no impls; `T: Copy` gives `T: Clone`, so a generic body bound by
`Copy` may call `.clone()`. `Clone` is a normal trait (non-cloneable types stay possible);
std implements it for every std type. Link resolves `clone` on a type plain at the instance to
the value itself: no `clone` instance, no call.

## 8. Queries and lowering

Unchanged boundaries, simpler contents: `own::check(item)` reads one body and callee signatures
and emits every ownership error; marks are computed per call from signatures there. `effects`
is only for nested fns writing captures and main-program top level. `own::lower(inst)` sees
concrete types and marks: plain lends become copies, owned moves become moves, drops placed;
no diagnostics. `copies(inst)` lists every deep copy (each is a written `.clone()`).

## 9. Differences from spec ch. 5 + decisions 755-761

| Topic | Today | v2 |
|---|---|---|
| Generic result lending | inferred: result keeps `T` and `T` non-plain (758) | `T` lent only when bound from lent items; otherwise owned |
| Loop items | lent for one iteration (R05.9.2) | yield's kind; lent items borrow the walked value; owned items move |
| Results | owned unless `lends`, plus 758 inference | owned unless `lends(params)`; no inference |
| `mut` param results | could lend | never lend unless `lends mut` |
| Closures | fn values plain; captures lent or moved | struct of captures: plain/owned/lent |
| Trait modes | fixed read params | per-method modes; `add_assign`, `drain` |
| Clone on plain | instantiates `clone` | identity at link |
| Places | `lends mut` one-expression | `lends mut` any body |

## 10. Open questions (for validation)

1. Is `own T` needed outside std? Count it in the std rewrite.
2. Elision: should an unnamed `lends` on a method mean `self` only rather than all read params?
3. Do struct fields of type `T` with a lent mark need any user-visible syntax (`View<T>`)?
4. Owned writable closure state (FnMut-like counters): include, or keep as a struct?
5. `for x in var xs` sugar versus `xs.drain()` only.
