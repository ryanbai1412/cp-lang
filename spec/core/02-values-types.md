# 2. Values and types

Status: draft for 0.3.0. Numbers, ranges, widths, niches and layout are
chapter 3; positions, cuts and domains chapter 4; ownership chapter 5;
traits, generics and row types chapter 8. Sources: decisions 1.x, 2.x,
33, 88, 124, 128, 131, 132, 134-136, 141, 149; archived
`design/spec/11-13, 23`.

## The model in one paragraph

Every value is plain, heap or a function. Plain values (numbers, `Bool`,
`Char`, positions and cuts, `?T` of a plain `T`, and tuples, records,
structs and enums built from them) copy and fit in registers. Heap values
(`List`, `Str`, arrays, maps, every container) move, and copy only with
`.clone()` (decision 128). Function values capture nothing at zero size
and are always inlined. `?T` is the one way to say absent, stored in a
spare value of `T` (chapter 3). Inference unifies within one expression,
never across statements (decision 131), so a type error points at the
line that caused it.

## 2.1 The kinds of value

Every value is one of:

- a **plain value**: numbers, `Bool`, `Char`, positions and cuts of a
  domain, `?T` of a plain `T`, and tuples, records, structs and enums
  built only from plain values. Plain values copy on assignment and fit
  in registers or a few words. (R02.1.1, permits)
- a **heap value**: `List<T>`, `Str`, `[D]T` arrays, `Map`, `Set`, every
  library container, and any struct holding one. Heap values move on
  assignment and are copied only by `.clone()` (decision 128). (R02.1.2)
- a **function value**: `fn` items (a static fn named through its type,
  `MaxSub.of`, included), lambdas and operation values. They
  are zero-size when they capture nothing and are always inlined; there
  is no boxed function type (chapter 13). A type name is not a value:
  `a.fold(MaxSub)` is E0302, and a summary type folds as
  `a.map(MaxSub.of).fold(+)` (decision 472). (R02.1.3)
- a **generator value**: a recipe that pushes elements to a loop body
  (chapter 6, `07-sequences.md`).

Whether a value is owned or lent is not part of its type (chapter 5). (R02.1.4)

## 2.2 Scalars

| Type | Values | Notes |
|---|---|---|
| `Int` | `-(2^63 - 1) ..= 2^63 - 1` | the default integer; `Int.MIN` is one above `-2^63`, which is `?Int`'s `None` (decision 49) |
| range types `lo..=hi`, `lo..hi`, `lo..`, `..=hi` | the integers in the range | an `Int` with a contract and a storage width (chapter 3) |
| `U64` | `0 ..= 2^64 - 1`, wrapping | hashes, masks, bit tricks |
| `I128` | signed 128-bit | products past `Int` |
| `F64` | IEEE double | `==` is exact; `close(a, b, eps:)` is the tolerant compare |
| `Bool` | `true`, `false` | 1 byte; packed in `Bits`; `Int(b)` is 1 or 0; `Bool.MIN` is `false` and `Bool.MAX` is `true` |
| `Char` | ASCII `0..=127` | 1 byte; `Int(c)`, `Char(i)` (traps outside `0..=127`), `c.is_digit`, ...; ordered by code, so `'b' < 'c'` and `max` work; `Char.MIN` is `Char(0)` and `Char.MAX` is `Char(127)`, so `s.fold(max)` and `s.fold(min)` have an identity |
| `()` | the unit value | what statements and `print` return |
| `Never` | no values | the type of `return`, `break`, traps, `todo` |

There are exactly four number types (decision 1.7). Narrow storage is a
range type, never a separate integer type: `[V]0..=255` stores one byte
per element. (R02.2.1)

Literal-union types are scalars too: `'+' | '-'` or `"add" | "del"` has
exactly those values, reads validate them, and `match` is exhaustive over
them (decision 135). A union mixes only literals: a token that is `-1` or
in `1..=1e8` reads as `-1..=1e8`. (R02.2.2)

## 2.3 Strings

`Str` is a flat sequence of `Char` indexed by `0..len`, with the sequence
capabilities of chapter 7 (it is `Indexed`, `Sized` and `Bidir`). Slices
keep source positions, as for every sequence (`04b-keys.md`). (R02.3.1)

- `Str of "01?"` is a string whose characters come from the literal's
  alphabet. The alphabet is a domain, so `[Alpha]Int` is a table over it
  and reads validate it. `Str(len: 1..=2e5)` bounds the length, checked
  on read like a range (decision 134); the bounds may be runtime values, so
  `read<Str(len: n..=n)>()` checks an exact length. The two compose:
  `Str(len: n..=n) of "01"` bounds both (decision 385). (R02.3.2)
  The charset is an ordinary string literal, escapes included:
  `Str of "./\\"` allows `.`, `/` and `\` (decision 381).
- `+` concatenates (allocating; the cost is visible as a new value); either
  side may be a slice, and the right side may also be a single `Char`.
  Both `s[r..] + s[..r]` and `s + c` produce a new `Str`.
  `s.push(c)` appends in place, and `s[i] = c` on a `var` string replaces
  one character (`Str` is `IndexedMut`, R07.3.6). (R02.3.3)
- Interpolation `"{x}"` formats through the `Show` trait (chapter 10).

## 2.4 Optionals

`?T` is `T` or `None`.

- `x.is_some_and(p)` tests a value and a predicate at once (`false` on `None`);
  `x.is_none_or(p)` is its dual (`true` on `None`). `x.map(f)` and `x.and_then(f)`
  (for `f: T -> ?U`) transform the value and keep `None`. (R02.4.1)
- `T` converts to `?T` implicitly; the other way is explicit: `x ?? d`
  (lazy fallback), `x!` (unwrap or trap, naming the place), `if let`,
  `while let`, `let ... else`, `match`. (R02.4.2)
- When `T` has a spare value (a niche), `?T` takes no more bytes than `T`
  (chapter 3). Otherwise it adds a flag byte, rounded to alignment.
  `?(?T)` is legal and adds a flag around `?T`. (R02.4.3, permits)
- **Arithmetic and bitwise operators lift**: `?Int + Int` is `?Int`,
  `None` if either side is. Lifting is three ordinary impls, not a
  language rule (`impl<T: Add> Add for ?T`). (R02.4.4)
- **Ordering does not lift**: `?T` is not `Ord`, so `dp[j] + c < best`
  with an optional left side is an error, never a silent `false`. `==` is
  structural (`None == None`). A `?T` compared with the `None` value
  (`None` itself or a `let` bound to it, on either side) tests presence,
  as the pattern `None` does, so it needs no `Eq` on `T`; with any other
  `?T` value `==` is `Optional`'s `Eq`, which needs `T: Eq` (R08.1.5). (R02.4.5)
- `min`, `max`, `min=` and `max=` treat `None` as the identity: a `None`
  target takes the right side, a `None` right side changes nothing. With
  lifted arithmetic this is "skip unreachable states": (R02.4.6)

  <!-- given:
    domain V = 0..4
    var dist: [V]?Int = [V].filled(None)
    let (u, v, w) = (V.first!, V.last!, 5) -->
  ```cp
  dist[v] min= dist[u] + w          // dist[u] none: nothing happens
  ```

- **Postfix `x?`** propagates where operators don't reach: `a[x?]`,
  `f(x?)`, `x?.len`, `(dp[j]? + w, j)`. The extent is the nearest
  enclosing parenthesized group, call argument, left operand of `??`,
  lambda or `fn ... =` body, or statement right-hand side. A `?` in an
  `if` or `while` condition is an error (write `... ?? false`), and a `?`
  whose result is dropped is an error. `?` is never control flow; an
  early exit is `let x = e else: return None` (chapter 6). (R02.4.7)
- `x!` is the `Unwrap` trait. `?T`, `[D]?T` and `List<?T>` implement it;
  the array forms check every element in one pass and trap naming the
  first gap ("depth[17] is None"). This ends a fill phase:
  `let depth = depth!`, in any body, the per-test region below
  `@!multitest` included (R01.9.1). `.all_some()` is the non-trapping form. (R02.4.8)
- `?T` is not a `Seq`: `for v in x` on a `?Int` is E0302 naming `if let`.
  A sequence prints and folds, and `?T` is not `Show` (R10.3.7), so an
  optional walked as zero or one element would print a value or nothing.
  To use one as a sequence, wrap it: `chain([t.parent(v)].present(),
  t.children(v))` (decision 464). (R02.4.9)
- `x!` on a place is the payload place: `m.vals[i]! += 1`,
  `s.slot!.push(v)` and `lend mut m.vals[i]!` write the payload in place,
  like `xs[i]`, after the same check that it is present (decision 776). (R02.4.10)

## 2.5 Tuples and records

- Tuples `(Int, V)` are positional; `.0`, `.1` and destructuring read
  them. (R02.5.1)
- Records `(lo: Int, hi: V)` are anonymous structs with named fields.
  Two record types are equal when they have the same field names and
  types in the same order. Records are structural: a record with fields
  `.to` and `.w` satisfies field traits such as `Target<V>` and
  `Weighted<W>` without an impl (chapter 8). (R02.5.2)
- Record update copies with replacements: `a with to: u` or
  `(..a, to: u)`. (R02.5.3)
- Row types `R: (u: V, v: V, ..)` accept any record with at least those
  fields, and `..R without (u, v)` names the rest. There is no record
  subtyping and no implicit field dropping: a function that wants fewer
  fields says so with a row bound (chapter 8). (R02.5.4)
- A record pattern names fields: `(u: a, v: b)` binds `a` and `b`, and
  `(u:, v:)` is shorthand for `(u: u, v: v)`, in `let`, `for`, `match`
  and parameters. Fields not named must be written as `..`:
  `(u:, ..)`. A tuple pattern reads a record's fields in order:
  `let (r, f) = d.root(v)` binds `root` and `flip`. A tuple pattern opens a tuple, a record, or a struct whose fields are
  all readable where the pattern is, in declaration order (decision 751).
  A struct with a `@coerce` fn to a type no struct heads opens as what it
  reads as, never by its fields: `let (u, v) = pairs.find(p)!` opens the
  found pair, not the entry (decision 805). Nothing
  else opens: on a list, a slice or a struct with a hidden field it is E0302. A fn or generator says why its result or item
  can't be taken apart with `@on_destructure("<message>", fix: "<text>")`:
  a tuple pattern of `n` over it that can't open it is that error, E0302
  unless `code:` names another, with the message, `{n}` the count, and the
  fix writes `<text>` after the call (std's `runs`). The checker finds it
  through the callee's declaration; any library may use it. On anything
  but a fn with a result or a generator, or without a message, it is
  E0505 (decision 682). (R02.5.5)

## 2.6 Structs

<!-- given: domain V = 0..4 -->
```cp
struct Edge: u: V, v: V, w: Int

struct Tally:
    var top = 0  // typed by its default
    var sum = 0
    name: Str = ""
    fn add(mut self, x: Int):
        self.top max= x
        self.sum += x
```

- Fields are fixed after construction unless declared `var`, in the body
  or in the header (`struct Rng(var s: U64)`); assigning a non-`var` field
  is an error naming the field (decision 136). What is fixed is the
  field's binding, not its contents: `x.f[j] = v`, `t.s[0] = 5` and a
  `mut self` method's `s[i] = 7` write into a fixed field and are legal
  (decision 136). (R02.6.1)
- Constructors are generated: `Edge(a, b, 5)` or `Edge(u: a, v: b, w: 5)`;
  fields with defaults may be omitted (decision 134). A custom
  constructor is a static fn (`Graph.read()`). A `type` alias is the type
  it names everywhere: `type Z = Mod<1e9 + 7>`, then `Z(a)`; `type G =
  Subset<R>`, then `for s in G` walks the subsets. On its right side the
  alias's own name means what it means outside it, so `type Mod =
  Mod<998244353>` names std's `Mod`; an alias defined by itself (`type A =
  List<A>`, or `type A = B` with `type B = A`) is E0323. An alias of a
  range type has that range's `.MIN`, `.MAX` and `.count`: after `type M =
  -10..=10`, `M.MIN == -10`, `M.MAX == 10` and `M.count == 21`, as a generic
  `T` bound to `M` sees (decision 538). An alias is never an impl's head:
  `impl Random for Order<W>` with `type Order<W> = [W]W` would be an impl for
  every `[W]W`, so it is E0501, and a type with impls of its own is a
  struct, `struct Order<W>(p: [W]W)`, as std's `Perm<V>` is (decision 702).
  There are no constructor side effects and no destructors. (R02.6.2)
- **Two kinds of constructor, one rule each.** A generated constructor
  (`Edge(a, b, 5)`, a struct literal) stores its arguments, so it takes
  them by value: an owned heap argument moves in, a lent one makes the
  struct lent. A custom constructor is an ordinary static fn
  (`SegTree(max, a)` is `SegTree.new(max, a)`, `Rooted(g, root: r)`): its
  parameters are lent for the call and its result is owned unless the
  signature says `lends` (chapter 5, decision 147). The cost rule tells
  them apart: a custom constructor that keeps data copies it (\(O(n)\),
  documented) or says `lends`. When a type declares a static `new`,
  `T(args)` always calls it, taking the form of `new` its labels and
  count fit like any call (R06.1.6), so `Mod<7>(10)` reduces to `3` and the
  field form `Mod<7>(v: 3)` is E0310. `T(x)` is `x`'s conversion to `T`
  (R04.2.28) only when no form of `new` takes one positional argument: a
  type with `new()` and `new(a)` builds from `T()` and `T(a)` alike, and
  one with `new(a)` and an `impl Into<T>` calls `new(x)`. (R02.6.3)
- `struct List<T>` with no body is opaque: its fields are private to its
  module. A struct body may hold methods with `self` or `mut self`. In
  its methods' signatures, as in an inherent `impl`, `Self` is the struct
  at its own parameters: in `struct P<T>`, `fn twice(self) -> List<Self>`
  returns a `List<P<T>>`. (R02.6.4)
- Named structs satisfy traits only through `impl`, including field
  traits (`impl Target<V> for Edge` with no body when the field exists). (R02.6.5)
- `@get` on a read-only method whose other parameters all have defaults
  lets it be called without parentheses (`v.next` is `v.next(1)`); it
  must be \(O(1)\) (decision 140). (R02.6.6)
- Storage may reorder fields to remove padding; source order is what
  constructors, patterns and printing use (chapter 3). (R02.6.7)

## 2.7 Enums

<!-- given: domain V = 0..4 -->
```cp
enum Dir = L | R | U | D  // payload-free: an index type
enum Ev:
    Add(v: V)
    Ask(l: V, r: V)
    fn is_query(self) -> Bool = self is Ask
```

- Variants are `PascalCase` names in their enum's scope, like `Some` and
  `None` of `?T` (decision 157). Context resolves bare variant names in
  patterns and where the expected type is the enum, through a tuple annotation and the
  arms of an `if` or `match` too (`let (c, s): (Int, Side) = if k > 2: (1, Left) else: (2, Right)`); a lowercase name in
  a pattern always binds. (R02.7.1)
- `@tag(lit)` on a variant names the token it reads and prints as (`@tag("Q") Ask(h: Int)`,
  `@tag(1) Add(l: V, r: V)`); without it the token is the variant's name. Tags are distinct
  within the enum (E0407). A token set whose tokens carry nothing is a
  literal union (`"DR" | "DL"`, R02.2.2); when a payload follows the
  token, it is an enum with `@tag` (decision 498). This is the one spelling:
  an enum-level `@tags(...)` is E0503 naming `@tag` on each variant (decision 459). (R02.7.2)
- A payload-free enum is a domain: `[Dir]Int` is a table, `for d in Dir`
  walks it. (R02.7.3)
- `match` is exhaustive. Patterns match only the stored shape; there are
  no user-defined patterns (decision 132). (R02.7.4)
- A record pattern names the fields it binds, `(to: u, w: c)`, and `..`
  skips the rest; `(total:, take:)` binds each field to its own name, as the
  record expression `(total:, take:)` builds one. It works wherever a pattern
  does: `let`, `for`, `match` (decision 230). (R02.7.6)
- Layout uses niche filling, so `Ev` is 8 bytes with no tag when `V`
  positions are 4 bytes (chapter 3). (R02.7.5, permits)

## 2.8 Arrays and lists

- `[D]T` is a fixed-size array indexed by domain `D` (positions of `D`,
  never raw `Int`; an array over an anonymous range such as `[n]T` or
  `[0..=n]T` takes any `Int`, checked, R04.3.3). `[R, C]T` is a dense row-major 2-D array indexed
  `g[r, c]`; `[(R, C)]T` is the same type. `g[r]` is the row place. A
  counted dimension `[n]T` means `[0..n]T`. (R02.8.1)
- `List<T>` grows, is indexed by `0..len` positions, and its slices keep
  source positions. A counted array `[n]T` passes where a `List<T>` is
  read (same `0..n` positions); it still never grows. (R02.8.2)
- `[D]T` arrays are built by tables (`[V] v => 0`), typed reads
  (`read<[V]Int>()`), comprehensions with an expected array type, or
  `[D].filled(x)`, or any `x: T` where a `[D]T` is expected (a fill,
  R04.4.27, so `var adj: [V]List<V> = List()` too); every element is initialized. (R02.8.3)
- `xs[i]` on a heap element lends it (`let row = rows[i]`); on a plain
  element it copies. (R02.8.4)
- Large arrays never live on the C++ stack (chapter 13). (R02.8.5)

## 2.9 Fresh types: domains and runtime-parameterized types

A binding can introduce a type whose identity is the binding:

<!-- given:
  domain W = 0..3
  let t = Graph.undirected([(W.first!, W.last!)]) -->
```cp
domain V = 1..=read<1..=2e5>()
let (domain Piece, piece_of) = components(t)
type Z = Mod(read<2..=1e9 + 7>())  // runtime modulus
```

- Two fresh types are never equal, even from the same expression. (R02.9.1)
- A fresh type is block-scoped. A value whose type mentions it cannot
  leave the block by `return`, by assignment to an outer `var`, by a
  stored closure, by a per-program binding (so a position cannot leak
  into the next test case), or by a field of a struct declared outside
  the block. Passing it to a call is always fine. (R02.9.2)
- A function may return a fresh type existentially:
  `fn components(...) -> (domain P, [V]P)`; the caller binds it with
  `let (domain P, ...) = ...`, or with a capitalized name alone in that first
  slot, `let (P, ...) = ...`; the other parts' types name `P`. User code can write such functions: the
  body returns a tuple whose `domain` slot is a domain declared in the
  body, `(J, [J] j => 0)`. A struct return may leave a domain parameter
  as `_`, `-> Rooted<V, _>`: the body's value fixes it, and the caller
  reads it as a member, `t.Pre`. The signature leaves the body's base out,
  so a function returning a fresh domain documents it; every one in
  `std` is counted from 0 (`0..k`), so `Int(c)` runs `0..C.count`
  and 1-based output adds 1. (R02.9.3)
- A fresh type carries runtime data (a domain's count, a modulus) in one
  static slot per declaration site, saved and restored when a recursive
  block re-enters. Generic code reads the slot; nothing is passed
  hidden. A compile-time constant specializes the slot away. (R02.9.4)
- `V.count` is typed by the declared range, which is where storage
  widths and overflow proofs come from. (R02.9.5)
- Product domains `domain State = (V, K)` and disjoint unions
  `domain Node = In + Out` are domains too (decisions 2.x, 88). Written
  inline, `(V, K)` is the anonymous product domain, the same one that
  `[V, K]T` is indexed by: `(V, V).all((u, v) => d[u, v] == d[v, u])`
  (decision 159). (R02.9.6)
- A fn whose result leaves a `_` (R02.9.3) may not reach itself through
  calls of fns whose results leave one: the body's value fixes the `_`,
  and a call of the fn itself has no value to fix it with, only another
  activation's fresh domain. The set is every such fn that calls back into
  it, found from the calls, not from the order bodies are checked: E0204 at
  the first call inside the set, naming each of its fns in source order.
  Recurse in a helper whose result is written out, and declare the domain in
  the outer fn (decision 720). (R02.9.7)

## 2.10 Type inference

- Inference is local. Siblings in one expression (list elements,
  `if`/`else` branches, `match` arms, comprehension results) are unified
  before generics are fixed, with `None` joining `T` to `?T`. Inference
  never looks at later statements: `var x = None` followed by `x = 3` is
  an error asking for `?Int` at the declaration (decision 131). (R02.10.1)
- `let` keeps the computed range of its initializer; an unannotated
  `var` widens to `Int`; `var x: lo..=hi` checks each assignment.
  Range inference goes through arithmetic on `let`s, runs no loop
  fixpoints and crosses no calls. A local's range type may have runtime
bounds (`var i: 1..=n = read()`). (R02.10.2)
- A range type anywhere, a signature or a field type included, may end
  at a value the program's top level binds with `let` (`let m: 1..=1e4 =
  read()`, then `fn f(c: 1..=m) -> 0..=m`, `[B]?1..=m`). The value is fixed
  before any fn runs, so the type is one range for the whole run, as a
  domain's runtime count is (R04.4.25). What a value of it is proven to
  lie in, and the width that holds it, come from the `let`'s own declared
  range (`1..=1e4`); a store into it is checked against the run-time end.
  A top-level `var` can't end a type (E0326): it may change while the
  type is in use, so freeze it first with `let`. (R02.10.3)
- Function signatures are written in full except that a single-capital
  type parameter used in a parameter type may be left undeclared
  (`fn peel(s: [D]Bool)`). (R02.10.4)

## 2.11 Never implicit

- No implicit numeric conversions except into a wider range of the same
  type, `T` into `?T` and `Int` into `Mod<P>` (R04.4.22-28). `Int` to `F64`
  is `F64(x)`; `F64` to `Int` names its rounding: `floor(x)`, `ceil(x)`,
  `round(x)` or `trunc(x)`. `Int(x)` of an `F64` is an error (E0302)
  whose fix offers `floor(x)`. (R02.11.1)
- No implicit copies of heap values (`.clone()`), no implicit
  allocation behind an \(O(1)\)-looking member, no implicit `Int` to
  position (`V(x)` traps out of range; `V.at(x)` is `?V`). (R02.11.2)
- No inheritance, no subtyping, no overloading by argument type
  (decision 127), no implicit conversions but R04.4.22's list and a struct's `@coerce`
  fn (R06.4.12). (R02.11.3)
- Overloading a generic struct by arity is allowed: `struct Prefix<D, T>`
  and `struct Prefix<R, C, T>` in one module are two types, and a written
  `Prefix<A, B, C>` names the one with three parameters. Each has its own
  constructor, methods and impls (`impl Show for Prefix<R, C, T>`); the
  count of type arguments picks the struct, never an argument's type. A
  bare `Prefix` or `Prefix(..)` with no type arguments is the module's
  first declared. Two of one name and one arity is a duplicate (E0202).
  (R02.11.4)

## 2.12 Why, compared with C++, Python and Rust

This section is rationale, not rules; the rules above decide.

**Plain values copy, heap values move (decision 128).** `let b = a` on an
`Int` or a record of `Int`s copies; on a `List`, `Map`, `Str` or a struct
holding one it moves, and using `a` afterwards is an error whose fix is
`a.clone()`. The alternatives each cost a P0 class:

- *Implicit deep copy* (C++ `vector b = a`): correct, but an O(n) copy
  hides in an `=`, and "costs are visible" fails.
- *Shared references* (Python `b = a`): O(1), but `b.append(x)` also
  changes `a`, the aliasing bug the language exists to rule out.
- *Explicit ownership types* (Rust `&T`, `&mut T`, lifetimes): precise,
  but a contestant pays in annotations for programs that are a page long.
  Chapter 5 §13a says what CP Lang keeps from Rust and what it drops.

Moving is what a contestant already means when a value has no later use,
and the error at the one place it isn't names `.clone()`.

**Optionals, not sentinels.** `?T` replaces `-1`, `INF` and "0 means
absent": a sentinel is a valid value that the next `max` or `+` quietly
uses. `?T` costs no space where `T` has spare bit patterns, `??` and `!`
make the absent case one token, and `min=` from `None` starts a running
minimum without an `INF`.

**Inference stays inside one expression (decision 131).** Siblings of one
expression unify (`[Pair(1, None), Pair(2, 3)]` is `List<Pair<Int,
?Int>>`), but no type is inferred from a later statement. Whole-function
inference (Hindley-Milner) would accept `var x = None` and fix its type
three lines down, and then report a mismatch far from the line that
caused it; first-element inference rejects the `Pair` list above. Local
inference keeps every error at its cause and compile time linear.

**Nothing converts implicitly (§2.11).** C++ converts `int` to `long long`
after the overflow, and `size_t` arithmetic wraps below zero. Here widths
come from ranges and every conversion is written, so the place an overflow
can happen is the place it is checked.

**Limits.** There is no shared mutable value: a graph of objects that point
at each other is written as arrays over a domain with positions as links.
There is no inheritance; traits and records cover what contest code needs.

