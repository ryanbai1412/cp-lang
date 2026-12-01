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
   parameters it is lent from (unnamed: `self`, else the one heap parameter; 770); `lends mut` returns a
   writable place.
5. Lends never appear in a type: generic code that keeps borrowed items clones them, which is
   free at plain types.
6. A closure uses outer variables in place and can't outlive them; a `move` closure takes them (768).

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
fn get(self, i: Int) -> lends T                     # lends self (unnamed = self, 770)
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

## 4. Generic code and borrowed items

Lends never appear in a type: a type argument is always bound to an owned type, and a lent value
(a view, a lent item, a lending closure) is lent as a value, never through its type. Decision
765's marks were dropped on 2026-12-01 (decision 766, `whats-new.md`).

A trait's yield may be refined by an impl: under `trait Seq<T>: fn iter(self) -> yields T`,
List's impl yields `lends T` and Mapped's yields owned `U`. A concrete caller sees the impl's
kind (§5). A generic body walking through the bound `S: Seq<T>` can't know the impl, so it sees
each item as lent for one iteration.

Inside a generic body, `T` is opaque and heap-like (unless `T: Copy`): values of type `T` move,
never copy. Anything the body keeps or builds from lent items is a `.clone()`, so `collect`,
`partition`, `min` and `find` over a bound carry `T: Clone`. At a plain instance the clone is
the value (§7); at a heap instance it is a deep copy, visible in std's code and in the bound.

An adapter keeps its source with a lend: `filter<S: Seq<T>, T>(self: S, p: T -> Bool) ->
lends Filtered<S, T>` is an \(O(1)\) view that moves nothing. A temporary lent by a `let`
initializer lives as long as the binding, so `let m = xs.filter(p).map(f)` keeps its `Filtered`
temporary alive and lends `xs` through it (A13).

A `lends` result is a place inside its sources or a view onto them. A new container of borrowed
items is inexpressible, so a caller knows the layout from the signature (A15):

```
fn window(xs: List<Str>, l: Int) -> lends List<Str>     # a view: a pointer into xs
fn names(xs: List<Str>) -> List<Str>                    # a new list of owned strings
```

Consequences, all from signatures: `xs.filter(p).collect()` on `List<Str>` is an owned list of
copies, and on `List<Int>` the copies are free. `xs.map(f).collect()` is owned; its clones are
of owned temporaries, which lowering turns into moves (§8). `heads<T: Clone>(xs: List<T>) ->
List<T>` returns an owned list and its body clones `xs[0]`.

Why no marks: binding a type argument "lent from `xs`" would save 43 std clones, all free at
plain types, at the price of a region system: invariant `mut` params, lent struct fields, two
instances per generic against the 32 KB C++ limit, and borrow errors after `collect`. Adding
them later only removes copies.

## 5. Loops and generators

- `for x in s` calls `s.each()`; the item's kind is the yield's kind. Lent items borrow the
  walked value (not the iteration): they may be kept after the iteration while `s` is unwritten.
  `best = Some(x)` over a list compiles and lends the list.
- Owned items move into `x` each iteration.
- A generator yielding a lend of its own locals is an error: it can only yield owned values or
  lends of its parameters (nothing else outlives a resume).
- `xs.drain()` moves elements out; there is no `for x in var xs` (771).

## 6. Closures

Decision 768 (model B in `closure-proposals.md`; full design in `closures.md`). A closure
without `move` holds its captured variables in place: each call, and each use of a value holding
it, uses them at that moment, and it never freezes them. It is lent with those variables as
sources, so it can't outlive them and they can't move while it lives. `move` closures take their
captures (copy plain, move owned), go anywhere, and only read what they own (E0609). Fn values have no `Clone`. A callee keeps a closure only through `lends(p)`.
Closures meeting in one fn type lower to an enum of them (769).

## 7. Copy and Clone

`Copy` = plain by shape, no impls; `T: Copy` gives `T: Clone`, so a generic body bound by
`Copy` may call `.clone()`. `Clone` is a normal trait (non-cloneable types stay possible);
std implements it for every std type. `opt` rewrites `clone` on a type plain at
the instance to the value itself: no `clone` instance, no call (§8).

## 8. Queries and lowering

Unchanged boundaries, simpler contents: `own::check(item)` reads one body and callee signatures
and emits every ownership error; what a call lends is computed from signatures there. `effects`
is only for nested fns writing captures and main-program top level. `own::lower(inst)` sees
concrete types: plain lends become copies, owned moves become moves, drops placed; every
written `.clone()` stays a copy;
no diagnostics. `copies(inst)` lists every deep copy (each is a written `.clone()`).

**Copies are removed by optimization, never by language rules** (decision 767). The rules
decide what compiles and where a `.clone()` is written; a written `.clone()` is the worst case.
Semantics stop at `own::lower`, which lowers every written copy and elides none. The `opt`
stage then runs these passes on each instance; they may make a program faster, never change
what compiles or prints, and none can emit a diagnostic. The reference interpreter runs
`own::lower`'s output unoptimized while the engine and C++ run `opt`'s, so their existing
agreement check (R4) tests every pass; `own` and `check` can't depend on `opt` (`arch.toml`
ranks). The passes:

- a clone of a type plain at the instance is the value;
- a clone of an owned temporary that dies right after is a move (`xs.map(f).collect()`);
- a clone of a lent item whose source outlives the copy, where neither the source nor the copy
  is written while the copy lives, is a borrow (`xs.filter(p).collect()` read and dropped);
- a clone of a part of an owned source at the source's last use is a move out of it, and the
  rest of the source is dropped (`xs.filter(p).collect()` with `xs` dead afterwards).

Each pass is pinned by `copies(inst)` counters; a pass that misses costs time, never
correctness.

## 9. Differences from spec ch. 5 + decisions 755-761

| Topic | Today | v2 |
|---|---|---|
| Generic result lending | inferred: result keeps `T` and `T` non-plain (758) | never lent: owned unless `lends`; generic code clones what it keeps |
| Loop items | lent for one iteration (R05.9.2) | yield's kind; lent items borrow the walked value; owned items move |
| Results | owned unless `lends`, plus 758 inference | owned unless `lends(params)`; no inference |
| `mut` param results | could lend | never lend unless `lends mut` |
| Closures | fn values plain; captures lent or moved | struct of captures: plain/owned/lent |
| Trait modes | fixed read params | per-method modes; `add_assign`, `drain` |
| Clone on plain | instantiates `clone` | identity at link |
| Places | `lends mut` one-expression | `lends mut` any body |

## 10. Open questions (for validation)

1. `own T`: gone with marks (766). It meant `T` with its lent mark removed; results are now
   owned unless the signature says `lends`.
2. Elision: settled by 770 (`self`, else the one heap parameter, else named).
3. Named structs with a lent field (`lends s: Str`): not needed (2026-12-01). A `lends` result
   makes the whole struct a borrowed value: `fn parse(s: Str) -> lends Parser: Parser(s, 0)`
   freezes `s` while the parser lives, and its `var` fields stay writable
   (`core-05/lends-result-struct-*`).
4. Owned writable closure state: settled by 768 (`move` closures).
5. `for x in var xs`: settled by 771 (`xs.drain()` only).
