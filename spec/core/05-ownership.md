# Ownership, mutation and lending

This page is the whole model. After reading it you should be able to look
at any snippet and say whether it compiles, and which rule decides it. It
supersedes the shorter statements in `core/12-powers.md` W4/W8, `plan/14-state.md`
and `plan/19-index-and-lends.md` §3.4 to §5 where they differ; §13 lists
every difference and why.

There are no lifetimes, no reference types and no pointers. Every value is
**owned** or **lent**, the checker infers which, and twelve rules (R1 to
R12) say what each may do.

## 1. The model in six sentences

1. A variable owns its value; `let` can't change it, `var` can.
2. Small values with no heap part copy; heap values (`List`, `Map`, `Str`,
   `[D]T`, structs holding them) move, and copying one is `.clone()`.
3. A parameter is a lend of the caller's value: the callee can use it but
   never keep it, and `mut` (written at both ends) lets it change it.
4. A value built from a lend is itself lent, never through its type:
   slices, views, generator values, loop items, projection results,
   closures over local state.
5. While a lent value is alive (until its last use) its sources are frozen
   for writes, or untouchable if it is a `mut` lend; and it can never be
   kept anywhere that outlives them.
6. Each call is checked as one access to everything it touches: its
   arguments and whatever the called fn or closure captures.

### Six models

1. **Values, not objects.** No two variables refer to the same list:
   `let b = a` moves or copies, never aliases. Mutation is always to a
   name you can see.
2. **A lend is "I'm looking at it, so it holds still".** Read: many
   lookers, no writers. `mut`: one looker, who may write.
3. **Looking lasts until your last glance,** and never past the block it
   started in.
4. **A call looks at everything it touches** for its duration: arguments
   and whatever its fn and closure arguments capture.
5. **Fns and closures are code, not views.** They look only while running.
6. **"Holds still" means the answers, not the bytes.** A `@cache` field
   (§10a) may change how answers are stored, never what they are.

The danger the rules prevent is a reader whose view a write breaks or
changes underneath it (iterator invalidation, a slice summed while it
changes, two names for one element). So the question is always: does
anyone hold a live view this write would break?

### Proved, promised, unsafe

| Tier | Spellings | If broken | Surfaced by |
|---|---|---|---|
| Proved | moves, lends, R1 to R12 | can't be | the compiler |
| Trap | `!`, indexing, `assert`, preconditions such as sortedness | stops with a message | checked builds check every one |
| Promise | `@cache`, `@law` | wrong answers, never undefined behaviour | `cpl explain` lists each; stress runs check them |
| Unsafe | `@trusted:` blocks, `@cpp("...")` bodies | anything | `cpl explain` lists each; debug shadow checks where possible |

Anything the compiler trusts without proof is an `@` attribute from this
closed list, so `grep -E '@(cache|law|trusted|cpp)'` finds all of it, and
adding to the list takes a decision entry. Codegen never optimizes on a
promise (no `__restrict` from a `disjoint` law), which is what keeps a
broken promise from becoming undefined behaviour. (R05.1.1)

### The picture

Every live lent value points at the variables it borrows. A variable with
a pointer at it is frozen: no writes under a read lend, no access at all
under a `mut` lend. The pointer goes away at the value's last use, and it
may never outlive the variable (R8). That is the whole checker.

- **Values built from arguments hold pointers:** slices, views, projection
  results, structs with a lent field, generator values. They lend from
  when they are made to their last use.
- **Fns and closures hold no lends.** A call acts as if everything they
  capture were passed as extra arguments at that moment. They only hold
  the captured variable's name: it can't move while they live, and they
  can't outlive it.

<!-- given:
  domain V = 0..8
  let g = Graph.undirected([(V.first!, V.last!)])
  let (s, x) = (V.first!, V.last!)
  var seen: [V]Bool = false -->
<!-- rejects: E0602 -->
```python
let walk = dfs(g, from: [s], seen: mut seen)   // seen lent `mut` from here...
print(yes(seen[x]))              // error: seen is lent to walk
let n = walk.count()             // ...to here

fn walk2() -> yields V: todo     // same DFS, using seen as a capture
print(yes(seen[x]))              // fine: walk2 touches seen only while it runs
let n2 = walk2().count()
```

## 2. Plain and heap values (R1, R2)

**R1. Plain values copy.** A value is plain when no part of it lives on the
heap: `Int`, `Bool`, `Char`, `F64`, `Mod<P>`, positions, cuts, ranges,
optionals, tuples, records and enums of plain values, fn values that
capture only plain values. Using a plain value never affects the original. (R05.2.1, permits)

**R2. Heap values move.** `List`, `Map`, `Set`, `Str`, `[D]T`, `Graph`,
`SegTree` and any struct, tuple or enum holding one move when bound,
passed to a constructor, put in a container or returned. Using a variable
after it moved on any path to that use is a compile error, including a
move in one branch of an `if` or in an earlier iteration of a loop;
`x.clone()` is the explicit \(O(n)\) copy. A move is \(O(1)\) (a few words), never
a deep copy. (R05.2.2)

<!-- rejects: E0608 -->
```python
var xs = [1, 2]
let ys = xs                 // xs moves into ys
print(xs.len)               // error: xs moved on the line above; write xs.clone() there
```

```python
let k = 5
let j = k                   // plain: a copy
print(k + j)                // fine
```

`let b = a` where `a` is used again is the error above, never a silent
copy (decision 128): a copy of a heap value is \(O(n)\), and an \(O(n)\) step
must look like one (`a.clone()`). Moving out of a place that stays alive, such as an
element, is `xs[i].take()`, which exists only where the type has an empty
value to leave behind: `None` in a `?T`, the empty `List`, `Str`, map or
set. For anything else, `xs[i].replace(x)` returns the old value.

**A type parameter is a heap value in its generic body.** A generic body is
checked once (R08.2.2), so a value of type `T` moves and lends as a heap
value does, whatever type a call gives `T`: binding it where it is used
again is E0608, and reading `self.a[i]` and then writing `self` while that
read is used is E0602. `T: Copy` makes `T` plain in the body. `Copy` holds
for exactly the plain types (R1) and no impl of it is written. Whether a call
lends its arguments follows from the signature (R05.5.3), never from the
body (decision 755). (R05.2.4)

**A parameter is lent, `mut` or `var`.** A plain parameter is lent: the
callee reads the caller's value. `mut x: T` lends the caller's place, and
the caller marks the argument `mut`. `var x: T` owns its argument, which
moves in at the call as with any binding (R2), so the caller marks nothing
and can't use a moved heap value afterwards; it is mutable in the body.
The modes don't combine, and there is no other: no `&mut T` type, no
`lazy` parameter and no `yields` parameter (only a fn's result yields).
(R05.2.3)

```python
fn split(var xs: List<Int>) -> Int:   // xs is the fn's own
    xs.push(0)
    xs.len
let ys = [1, 2]
print(split(ys))                      // ys moves in
```

## 3. Bindings and places

- `let x = e` binds `x` to `e`; `x` can never be reassigned. (R05.3.1)
- `var x = e` binds a variable that can be reassigned (`x = e2`) and, while it
  holds an owned value, written (`x.push(..)`, `x[i] = ..`). (R05.3.2)
- A **place** is a variable, a field (`s.f`), an element (`a[i]`), a slice
  (`a[r]`) or any projection result (§6). Places are what `mut` lends. (R05.3.3)
- `let p = mut a[i]` names a place: `p += 1` writes `a[i]`. `p` is a `mut`
  lend of `a` (R7). (R05.3.4)
- Reading an element or field binds a lend of it, not a copy, when the
  value is heap (`let row = rows[i]`: §6, `at` is a projection). A plain
  element copies (`let x = a[i]`). (R05.3.5)
- **The right side decides the kind; the keyword decides only rebinding.**
  A heap value is owned, a read lend or a `mut` lend (R6). `let` and `var`
  bind whatever the right side is:

  | Right side | Binds |
  |---|---|
  | a fresh or owned value: `[1, 2]`, `make(n)`, `ys.clone()` | owned |
  | an owned variable `b` | owned: `b` moves (copies if plain) |
  | any other heap place: `b[i]`, `b.f`, `b[l..r]`, `b.at(i)` | a read lend of `b` |
  | a lent value: a parameter, a view, a `lends` result | the same lend, same sources |
  | `mut place` | a `mut` lend of the place |

  Hover and inlay hints show each binding's kind (decision 757). (R05.3.6)
- **A `mut` lend is always written `mut`.** `let p = mut a.at(i)` is a `mut`
  lend; `let x = a.at(i)` reads, even when `at` lends `mut`. A `mut` lend is
  a name for a place, not a mutable variable: it is bound only by `let`,
  since `p = v` on it writes the place. (R05.3.7)
- **A `var` holds what was last assigned.** While that is a lent value the
  `var` is lent (R7, R8): it can be read and reassigned, as in
  `rest = rest.drop(1)`, but not written through. (R05.3.8)

**R3. Mutation needs a mutable place.** Writing, pushing, calling a
`mut self` method, or passing `mut x` requires `x` to be a `var` holding an
owned value, a `mut` parameter, or a `mut` lend (`let p = mut ...`). `let` bindings and plain
parameters are read-only all the way down.

## 4. Parameters and calls (R4)

**R4. Parameters are lent.** `fn f(xs: List<Int>)` reads the caller's list,
with no copy and no move. The callee can read it, pass it on, lend from it,
but never keep it (R8). `fn f(mut xs: List<Int>)` may also write it, and
the call says so: `f(mut a)`. A method receiver is the same, with no marker
at the call: `fn add(mut self, x: Int)` is called as `st.add(x)` and needs
`st` to be a mutable place. (R05.4.1) A method call
resolves to the receiver type's own method first, so a type's own non-`mut`
`swap`, or a field holding an operation value `add`, is not the built-in
mutator of that name and a `let` receiver may call it. (R05.4.2)

<!-- rejects: E0402 -->
```python
fn grow(mut xs: List<Int>): xs.push(1)
var a = List<Int>()
grow(mut a)                 // fine
grow(a)                     // error: grow takes `mut xs`; write grow(mut a)
let b = List<Int>()
grow(mut b)                 // error: b is a let; declare it var
```

A `mut` parameter is a place: the callee may assign it whole
(`xs = List()`), which replaces the caller's value. (R05.4.3)

An optional `mut` parameter, `seen: ?mut [V]Bool = None`, takes a `mut x`
(`x: [V]Bool`) or nothing. In the body the parameter itself is read-only,
and `if let s = seen:` binds `s` to the caller's place, so `s[v] = true`
writes `x`; when the call leaves it out, the `if let` is skipped. This is
how `dfs(g, from: .., seen: mut seen)` shares one table across walks
(decision 447). (R05.4.5)

**Generated constructors move.** `S(a, b)` and struct literals take their
arguments by value (R2): an owned argument moves in, a lent argument makes
the struct lent (R6). That is how a library struct holds a closure or a
source: `Filter(self, keep)`. A custom constructor (`SegTree(max, a)`) is a
static fn and follows R4/R5 below (chapter 2.6 has the one rule). (R05.4.4)

<!-- rejects: E0608 -->
```python
struct Holder: xs: List<Int>
var a = [1, 2]
let h = Holder(a)          // a moves into h
print(a.len)               // error: a was moved into h on line 3; write Holder(a.clone())
```

## 5. Returns (R5)

**R5. A fn returns an owned value, unless it is declared `lends`.**
Returning moves, and is \(O(1)\). Returning a parameter, part of one, or
anything built from one is returning a lent value, which needs `lends` in
the signature (§6), or `.clone()`. (R05.5.1)

<!-- rejects: E0603 -->
```python
fn make(n: Int) -> List<Int>:
    var xs = List<Int>()
    for i in 0..n: xs.push(i)
    xs                                  // moves out: O(1)

fn same(xs: List<Int>) -> List<Int> = xs
// error: returns the lent parameter xs; return xs.clone(), or declare `lends List<Int>`
```

**Custom constructors follow R5 too.** A static-fn constructor is a fn, so its parameters
are lent for the call and its result is owned unless it says `lends`. An
owned result never keeps its source busy: the source is free again when
the call returns. (R05.5.2)

**Generic code copies the borrowed items it keeps.** Lends never appear
in a type, so a type argument is always owned. A generic body sees each
item of a walk through a bound such as `S: Seq<T>` as lent for one
iteration, so anything it keeps or builds from those items is a `.clone()`
and the fn carries `T: Clone`: `collect` and `partition` over a
`List<Str>` deep-copy the items they keep, and over a `List<Int>` the copy
is the value itself. `heads<T: Clone>(xs: List<T>) -> List<T>` returns an
owned list and its body clones what it keeps of `xs`. Only the signatures
and the call's types decide what a call lends, never a body (decisions
763, 766). An owned binding passed whole where it is read for the last
time, as in `return Some(out)`, moves into the result and lends nothing.
`filter(xs, p) -> lends Filtered<S, T>` is an \(O(1)\) view whose `src: S`
is `xs`, and `map(filter(xs, p), f)` holds `xs` through it. (R05.5.3)

<!-- rejects: E0602 -->
```python
use std.seq.{filter}
var xs = [1, 2, 3]
let f = filter(xs, x => x > 1)
xs.push(9)                  // error: xs is lent to f until its last use
print(f.count(x => x > 0))
```

<!-- given:
  domain V = 0..3
  let g = Graph.undirected([(V(0), V(1)), (V(1), V(2))])
  let r = V(0)
  let xs = [1, 2, 3]
  fn p(x: Int) -> Bool = x > 1 -->
```python
let t = Rooted(g, root: r)        // reads g, owns its arrays: g is free
let fast = LcaTable(t)            // reads t, owns its table: t is free
let ev = xs.filter(p)             // ev holds xs: xs is lent while ev lives
```

The stdlib picks with one rule: **a result owns its data when copying
what it needs fits within the cost the fn already documents; it lends only
when copying would cost more than building**, which is the case for \(O(1)\)
views and adapters (`a[l..r]`, `.filter`, `g.weighted(f)`). So every
\(O(n)\)-or-more build (`Graph.directed`, `Rooted`, `LcaTable`, `Lift`,
`Centroids`, `t.virtual`, `SegTree`) returns an owned value, and `lends`
in a signature always means "\(O(1)\), and borrows". Sharing a domain (`V`,
`t.Pre`) is not a lend: domains are types, so a table indexed by `t.Pre`
holds nothing of `t`.

## 6. `lends` fns and projections

A fn whose result borrows from its arguments declares it:

<!-- given: domain V = 0..8 -->
```python
fn window(xs: [V]Int, l: V) -> lends [V]Int = xs[l..]       // read lend
struct Cell<D, T>:
    var a: [D]T
    pub fn at(mut self, i: D) -> lends mut T = self.a[i]  // a writable place
fn pick(a: List<Int>, b: List<Int>) -> lends(a) List<Int> = a   // borrows only a
```

- **Meaning.** The result is a lent value whose sources are the ones named
  in `lends(...)`. Unnamed, they are `self` in a method, and the one
  non-plain read parameter of a fn without `self`; a fn with several
  must name them (decision 770). A `mut` or
  `var` parameter is never a source of a read `lends`, and `lends mut`
  lends from `mut` parameters only. The body is
  checked against that: lending from `b` in `pick` is an error in `pick`. (R05.6.1)
- **Desugaring.** A call passes the rest of the caller's block as a
  callback: `let w = window(a, l); use(w)` is `window(a, l, w => use(w))`.
  That is why no lifetime is needed: the lent value never outlives the
  caller's block. `return` and `break` in that rest-of-block act on the
  caller, because it is the caller's code. (R05.6.2, permits)
- **`lends mut T`** is a place: the caller can assign through it,
  `a[i] = 5` is `a.at(i) = 5`. A field or element under it is a place too,
  for `=` and every compound op: `a.at(i).v += 1` and `a[i].kids[0] = 7`
  write into the lent slot with no copy of it. A one-expression body
  lends that expression; a block body lends with `lend mut place`, which
  every path through it reaches once, so a block that ends in a plain
  place lends nothing and is E0604. Code after the `lend` runs when the
  caller is done (write-back: a `SegTree` repairs ancestors). (R05.6.3)
- **Place pairs.** One name may have a read form and a `mut` form, both
  returning places: `fn last(self) -> lends T` and
  `fn last(mut self) -> lends mut T`. The call picks the form from syntax
  alone: the `mut` form where the call is assigned (`=`, `+=`), passed to
  a `mut` param or is the receiver of a `mut` method, the read form
  elsewhere. `xs[i]` is this rule over `at`, so `xs.last() += 5` and
  `print(xs.last())` both work on one name and std has no `_mut` twins.
  Forms that differ in anything but read versus `mut` take two names
  (`each` / `drain`). (R05.6.5)
- **Indexing, slicing, `.rev`, `.map`, `.filter` are all `lends` fns.** So
  `let row = rows[i]` and `let w = a[l..r]` are lent values by this rule,
  with nothing special about `[]`. (R05.6.4)

## 7. Lent values (R6 to R8)

**R6. What is lent.** A value is lent when any part of it is lent:
- a parameter (R4), and anything a `lends` fn returns (§6); (R05.7.1)
- a struct, tuple or enum with a lent field (`Filter(self, keep)`); (R05.7.2)
- a struct, tuple or enum built as an argument a read parameter takes: what
  it wraps is lent for the call, not moved, so `B(3, xs).m()` leaves `xs`; (R05.7.11)
- a generator value with a lent argument (`dfs(g, from: [s])`, `dfs(g, from: [s], seen: mut seen)`); (R05.7.3)
- a loop item, for the iteration (§9); (R05.7.4)
- a closure or nested fn that captures a local `var`, a local heap value or
  a parameter (§10). (R05.7.5)

It is a `mut` lend when any part is a `mut` lend. Its **sources** are the
variables its parts borrow, transitively. Everything else is owned.

**R7. While a lent value is alive, its sources are lent.** Alive means from
where it was made to its last use (not to the end of the block).
- **Read lend:** the sources can be read, but not written, resized or moved. (R05.7.6)
- **`mut` lend:** the sources can't be touched at all except through it. (R05.7.7)

<!-- given:
  domain V = 0..8
  let l = V(2)
  let r = V(5) -->
<!-- rejects: E0602 -->
```python
var a: [V]Int = 0
let w = a[l..r]
a[l] = 5                    // error: a is lent to w until line 4
print(w.sum())
```
Swap lines 3 and 4 and it compiles: `w` is dead before the write.

**Binding a lent value.** `let ys = xs` and `var ys = xs` with `xs` lent
re-lend it: same sources, no copy (R05.3.6). Writing through `ys` is an
error suggesting `xs.clone()`, since `ys` owns nothing (R05.3.8). Plain
values copy either way.

**R8. Where a lent value may be kept.** A lent value may be bound by `let`, put in a field, or pushed into a container, **if that storage dies
no later than every source**: it is declared in the same block as the
sources or a block nested inside it, in either order (decision 760). It
may never be:
- returned, except from a fn declared `lends` (§6); (R05.7.8)
- stored into anything reached through a parameter (a `mut` parameter's
  storage belongs to the caller); (R05.7.9)
- stored in a top-level `var` by a fn. The file body is itself a fn
  (§11), so its own statements treat a top-level `var` as a local, under
  the block rule above. (R05.7.10)

<!-- given:
  domain V = 0..8 -->
```python
let ws = read<[V]Int>()
let pick = (i: V, j: V) => if ws[i] <= ws[j]: i else: j
var st = SegTree(pick.opt(), [V] v => Some(v))   // fine: st dies before ws
```
<!-- given:
  var rows = [[1, 2], [3]]
  let i = 0 -->
<!-- rejects: E0602 -->
```python
var best = List<Int>()
for r in rows:
    if r.len > best.len: best = r      // fine: best is now lent from rows
rows.push([4])                         // error: rows is lent to best until its last use
print(best)
```
<!-- rejects: E0603 -->
```python
fn keep(mut out: List<Str>, s: Str): out.push(s)
// error: out belongs to the caller; push s.clone()
```

## 8. Overlap and order (R9 to R11)

**R9. Two live lends of overlapping places, one of them `mut`, are an
error unless the compiler proves them apart.**
- Different fields never overlap: `f(mut s.left, mut s.right)` is fine. (R05.8.1)
- Two elements need the projection's `disjoint` law proven from facts at
  that point (`if i != j`, `assert`, `i < j`, value ranges, distinct
  literals). Two slices need the ranges proven apart:
  `solve(mut a[l..m], mut a[m..r])` is fine. (R05.8.2)
- Different projections of one receiver always conflict
  (`g[r]` and `g[.., c]` of one grid). (R05.8.3)
- A container's length can't change while any place in it is lent:
  `let x = mut xs[i]` then `xs.push(..)` is an error. (R05.8.4)

<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let i = V(1)
  let j = V(3) -->
<!-- rejects: E0601 -->
```python
swap(mut a[i], mut a[j])                // error: a[i] and a[j] may be the same element
if i != j: swap(mut a[i], mut a[j])     // fine
```

**R10. A call is one access to everything it touches:** its arguments, the
variables the called fn or nested fn captures, and the captures of every
closure argument, all for the duration of the call. Those accesses must not
conflict with each other (R9) or with live lends (R7). A capture is borrowed
at each call, not for the closure's whole life, so a closure that writes
`cnt` can be called, then `cnt` read, then the closure called again.

<!-- given:
  var xs = [3, 1, 2] -->
<!-- rejects: E0602 -->
```python
xs.sort(by: x => xs.len - x)
// error: sort holds xs `mut` for the call, and the closure reads xs
```
<!-- given:
  domain V = 0..8
  let l = V(2)
  let r = V(5) -->
<!-- rejects: E0602 -->
```python
var a: [V]Int = 0
fn clobber(): a[V.first!] = 0
let part = a[l..r]
clobber()                   // error: clobber writes a, and a is lent to part until line 5
print(part.sum())
```
The effect is computed through any depth of calls (`outer` calling
`clobber` is the same error), in one linear pass over the call graph.

**R11. Evaluation order.** Operands run left to right. An assignment or
compound assignment runs its right side first, then the target's index
expressions, then lends the target for the write, so each lend ends
before the next starts. `a.push(a.len)`, `a[i] = a[j] + 1` and
`cnt[a[i]] += 1` are fine. `xs[0] = xs.pop()!` and `a[l] += inc(mut a[l])`
also compile, with a lint: a right side that writes the target's container
is legal but easy to misread (`inc` runs first, then the new `a[l]` gets
its result added).

## 9. Generators and views (R12)

A **view** is a lent value that is a sequence (`a[l..r]`, `a.filter(p)`,
`a.map(f)`): an ordinary struct whose `src` field holds a lent source, so
R6 to R8 cover it with nothing extra. The same struct built from an owned
value owns it (`Filter(xs, p)` moves `xs`).

A **generator value** is a generator fn with its arguments filled in:
`let g = dfs(graph, from: [s])` runs nothing. It holds its arguments like a struct
holds fields, so `divisors(12)` is owned (it can be stored or returned),
`dfs(graph, from: [s])` is lent from `graph`, and `dfs(graph, from: [s], seen: mut seen)` is a
`mut` lend of `seen`.

**R12. Walking.** `for x in g: B` calls the generator with `B` as its loop
body; every walk reruns it from the top, with fresh locals and the current
state of its arguments.
- The generator's lends are live for the walk, so `B` may read a
  read-lent source but not write it, and may not touch a `mut`-lent one.
  A closure argument the generator keeps uses its captures only while the
  generator runs (R05.10.14), so `B` may write them between items. (R05.9.1)
- The item `x` takes the yield's kind: plain items copy; owned items
  (`yields T`: computed values, `drain`) move into `x`; lent items
  (`yields lends T`: a collection's elements) borrow what the walk lends,
  not the iteration, so `best = x` keeps a list element after its
  iteration while the list is unwritten (R7). A generator may not yield a
  lend of its own locals. (R05.9.2)
- `break`, `continue` and `return` in `B` act on the loop and the
  enclosing fn, through recursive generators too. (`x?` never transfers
  control: it propagates `None` within its expression, chapter 2.) (R05.9.3, permits)
- Walking a `mut`-lent generator value twice is legal and linted: the
  second walk sees what the first changed. (R05.9.4)

<!-- given:
  domain V = 0..8
  let g: [V]List<V> = [[1], [2], [], [], [], [], [], []]
  let s = V(0) -->
<!-- rejects: E0602 -->
```python
var seen: [V]Bool = false
for step in dfs(g, from: [s], seen: mut seen):
    seen[s] = true          // error: seen is lent `mut` to the dfs for the whole loop
```
<!-- given:
  var xs = [3, 1, 2] -->
<!-- rejects: E0602 -->
```python
for x in xs: xs.push(x)          // error: xs is read-lent to the loop
for i in xs.keys: xs.push(xs[i]) // fine: xs.keys is a plain range, fixed before the loop
```

## 10. Closures and nested fns

A lambda (`x => ...`, block lambdas included) and a nested `fn` are the
same thing: a fn value with captures. There is no `mut fn` (decision 5.10):
a nested fn declared after a `var` may read and write it.

The model (decision 768): a closure uses outer variables in place, as if its
body were written at each call. It can't outlive them; `move` makes a closure
that takes them and can go anywhere.

- **What is captured.** Plain `let`s are copied in, and so are parameters
  with no heap part (an `Int`, a domain value, a tuple of them), which can't
  change during the call, so copying them is never observable. Local `var`s,
  local heap values and heap parameters are captured in place (decision
  471). A `var` is never snapshotted. Top-level names
  are not captures; any fn may use them (a fn that writes a top-level
  `var` has that effect at every call, R10). (R05.10.1)
- **In place.** A closure without `move` holds its captured variables, not
  their values: each call reads and writes them as they are then. It is lent
  (R6) with those variables as sources, but it doesn't freeze them: between
  calls the owner may read, write and reassign them. A captured variable
  can't move while the closure is alive, and the closure, or any value
  holding it, can't be returned or stored past those variables (R8). (R05.10.2)
- **Calls.** Captures are borrowed per call (R10), and `mut` captures are
  exclusive for that call: passing `mut a[l]` to a fn that also writes the
  captured `a` is an error. (R05.10.3)
- **Borrowed results.** A fn type may say its result borrows:
  `Int -> lends List<Int>`. A call through such a value returns a read lend
  from what the call read: the fn value's captures (for a `move` closure, the
  closure itself) and the call's read arguments. Holding the result freezes
  them (R7), and it can't outlive them (R8). A fn type at a boundary (a
  parameter, a field, a fn's result) promises an owned result without
  `lends`, so a lambda returning a lend where one is expected is E0603:
  write `.clone()`. A fn with an owned result fits a `lends` fn type, not
  the reverse. A written `let` annotation is a fn type the program writes
  too, so it promises an owned result; only a fn type nobody writes (a
  binding without one, a join of closures, R05.10.17) lends if any fn put in
  it does (decision 782). Fn types carry read lends only, never `lends mut` (decision 772).
  (R05.10.18)
- **Arguments.** A closure passed to a fn is a parameter there (R4): the
  callee can call it, and keeps it only when its result says `lends` naming
  that parameter (`fn filter(self, p: T -> Bool) -> lends(self, p) ..`).
  A fn copied out of a parameter, such as a field of `self`, borrows what
  the closure captures, not the parameter: a result built from it needs no
  `lends`, the parameter stays free to change, and at the call the result
  holds what the closures among the lent arguments capture, so it can't
  outlive those (decision 784).
  The callee reaches a closure argument's captures only by calling it, so
  closure arguments of one call don't conflict with each other, only with
  the call's other arguments, unless one can be handed another: a closure
  argument whose type takes a fn (`h => for x in a: h(x)`) is checked
  against the call's other closure arguments, since the callee may pass
  them to it. (R05.10.4)
- **Holders.** A value holding a closure (a struct field, a `lends` result
  such as a view, a generator value) uses the closure's captures at each
  use, as if that use called it: a method call on a `SegTree` holding
  `d => turn[d]` reads `turn` for that call, and `turn` may be written
  between calls. (R05.10.14)
- **`move`.** `move x => ...` and `move fn f()` take every variable they
  capture when made: plain values are copied and owned values move in. A
  `move` closure owns them, so it may be returned or stored anywhere, and it
  moves as a whole. It only reads what it owns: a fn type doesn't say
  whether a call writes, so a callee could re-enter it mid-write. State that
  changes across calls is a struct with a `mut` method (E0609). (R05.10.15)
- **No `Clone`.** Fn values don't implement `Clone`. A closure with no heap
  captures copies implicitly; one that owns heap values only moves. A struct
  holding a copyable closure clones normally. (R05.10.16)
- **One type for several closures.** Where closures meet in one fn type
  (`if c: f else: g`, a field, a list element), the type stands for exactly
  the closures that flow there: an enum of them with a switch at each call,
  never an allocation (decision 769). (R05.10.17, permits)
- **Recursion.** Nested fns and `let`-bound lambdas may call themselves. (R05.10.5, permits)
- **Spelling differences only.** A nested `fn` can take explicit type
  parameters (`fn go<T>(..)`), attributes (`@memo`) and sibling fns in
  the same block, so mutual recursion works. A lambda infers its
  parameter types from where it is used, and its `let` name is visible
  only from its own body on. Both can be generators (`-> yields T`). (R05.10.6)
- **`return`** inside a lambda returns from the lambda. (Non-local exit
  from closures is deferred, decision 126; use a `for` over a generator.) (R05.10.7)
- **`@memo`** fns may not capture a `var` they could see change. (R05.10.8)

```python
var cnt = 0
let inc = () => cnt += 1
inc()
print(cnt)                  // fine: inc uses cnt only during each call
inc()
```
```python
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    move x => x + base[0]   // fine: base moves into the closure
```
<!-- rejects: E0603 -->
```python
fn counter() -> (() -> Int):
    var c = 0
    fn next() -> Int:
        c += 1
        c
    next                    // error: next uses local c in place; write `move fn next()`
```

## 10a. Caches: `@cache` fields

A method that is logically a read can write a field marked `@cache`
through a read `self`: path compression in `Dsu.find`, lazy tables in
`Comb`, tag pushes in a lazy segment tree query, splay-tree reads.

```python
pub struct Dsu<V>:
    @cache parent: [V]V
    size: [V]Int

    pub fn find(self, x: V) -> V:
        let p = self.parent[x]
        if p == x: return x
        let r = self.find(p)
        self.parent[x] = r
        r
```

Checked by the compiler (these make it memory-safe):

- **C1. No lend escapes.** No `lends` result, projection or stored value
  borrows the field, so no outside view can see it change (as with Rust's
  `Cell`). (R05.10.9)
- **C2. Only the struct's own methods write it.** Outside code can't, even
  through `mut` (E0610). (R05.10.10)
- **C3. Inside the struct, a cache write is a `mut` access to the field.**
  A method walking `self.parent` can't call `self.find` partway through.
  Only callers are relaxed. (R05.10.11)
- **C4. No unknown calls while the field is lent.** A method holding a
  lend into the field may not call a closure or fn parameter: it could
  capture the struct and call `find`, writing under the method's view. (R05.10.12)
- **C5. Derived `==`, `hash`, `Ord` and `print` skip `@cache` fields.**
  Otherwise `d1 == d2` could flip after a `find`; a struct that needs them
  compared writes the impl by hand. (R05.10.13, permits)

Promised by the author (this makes it correct):

- **P1. Cache writes change no answer.** Every sequence of public calls
  gives the same results as if each cache write through a read `self` were
  undone at method exit. Equivalently, the abstract value (the partition,
  the factorials) never changes. (R05.10.14, permits)

Stress runs check P1 with a cold mode that undoes those writes at method
exit and compares output with a normal run; P1 is exactly what makes the
two comparable, so no struct needs its own checker.
- Shared ownership (two owners of one mutable value) stays out: pass
  `mut x` to each call, or capture `x`.

<!-- given:
  domain V = 0..3
  let edges = [(V(0), V(1))]
  fn build_dsu(es: List<(V, V)>) -> Dsu<V> = Dsu<V>() -->
```python
let d = build_dsu(edges)            // a let
for v in V: print(d.find(v))        // fine: find takes read self
```

## 10b. Bit rows: `@bits` fields

A struct over a domain parameter can mark one `List<U64>` field `@bits`:
the field holds one bit per position of the domain, 64 to a word, and
every bit past the domain's count is zero. std's `Bitset<D>` is declared
this way; a user struct gets the same treatment from the same attribute.
(R05.10.15)

Promised by the author:

- **P2. The words are the set.** `count`/`len` is the words' popcount,
  `is_empty` is every word zero, and `bitand`/`bitor`/`bitxor` combine the
  words of both operands one by one. (R05.10.16, permits)

P2 lets the build keep the words inline when the domain has a small static
bound and compute a chain like `(a & b & c).len` in one popcount loop over
the words, with no set built in between. Only `@bits` licenses this; the
struct's name never does.

## 11. Top-level state

A top-level `var` is allowed only in the program's main file; a module
that declares one is an error (E0611), so a library fn touches only its arguments,
its captures and top-level `let`s (decision 761). (R05.11.2)

The file body is a fn (decision 6.1). Top-level `let`s are visible to
every fn; a top-level `var` is visible to fns declared after it, which may
write it. R10 treats such a fn's use of a top-level `var` as part of every
call to it. No fn may store anything lent in a top-level `var` (R8); the file
body's own statements may, under R8's block rule, since it is their block.

A fn reads top-level state lent, as it reads a parameter: `let b = g` and
`var b = g` lend `g` (R05.3.6), and writing through `b` is E0403, since it
owns nothing; `var b = g.clone()` is the copy. (R05.11.1)

Passing `g` to a fn that writes `g` is two accesses in one call, one of
them a write (R10), so `f(g)` is E0602 there and `f(g.clone())` passes
a copy (decision 783). (R05.11.1)

## 12. How to evaluate a snippet

1. **Mark each binding** owned or lent (R6). For lent ones, note the
   sources and the line of last use.
2. **Moves:** any use of a heap variable after it moved (R2)?
3. **Mutation:** is every write, `mut` argument and `mut self` call on a
   mutable place (R3)?
4. **Live lends:** between each lent value's creation and last use, does
   anything write, resize or move a source, or touch a `mut`-lent source
   (R7)? Include writes done by called fns and closures (R10).
5. **Keeping:** is a lent value returned without `lends`, stored through a
   parameter or globally, or stored somewhere that outlives a source (R8)?
6. **Overlap:** does any call or statement hold two overlapping places with
   one `mut`, without a proof they differ (R9)?
7. **Order:** evaluate right side, then target indices, then the write
   (R11); only lends alive at the same moment can conflict.

If every step passes, it compiles.

## 13. What this page settles

Earlier documents disagree with each other in places. This page picks:

| Topic | Earlier text | Now | Why |
|---|---|---|---|
| Copy spelling | `.copy()` (5.2, plan/14) | `.clone()` | 128, 141 and `std.seq` already say `clone` |
| Mutating nested fns | `mut fn` (plan/14, plan/15) | any nested fn after a `var` | 5.10 deleted `mut fn` |
| Stored pull iterators | `Iterator<T>`, pull for `zip` (4.2, 4.4) | push only; lockstep is `List(g)` | 126, 141 |
| Plain vs heap | "≤ 16 bytes copies" (3.5) | "no heap part" copies | size must not change meaning |
| Read-lent sources | "none changes length" (W4) | no writes at all | plan/14's exclusive-mutation rule; red-team case 1 |
| Lent values in `var`s, fields, containers | never (5.14, 141 rule 3) | allowed when the storage dies no later than its sources | `var st = SegTree(V, op: closure over ws)` must work |
| Lent struct construction | only inside projection bodies (plan/19 §5.1) | anywhere | 141 makes view structs plain |
| Closure captures | held for the closure's life (implied by 141 rule 4) | borrowed per call | calling a counter closure, reading the counter, calling it again must work |
| Inline closures reusing the callee's `mut` borrow | allowed (5.4) | withdrawn | its client (`undo`/`with`) was deleted (5.8); it was the one unsound corner |
| Mutable `let` aliases | left out of the first version (plan/19 §5.3) | `let p = mut a[i]` allowed | implemented and used by ports |
| `let row = rows[i]` on a heap element | unclear (move? copy?) | a read lend | `at` is a `lends` fn; no special case for `[]` |
| `var ys = xs` on a lent parameter | an error | a lent `var`; writing through it is the error | 757: the right side decides the kind |
| `let p = a.at(i)` with `at` lending `mut` | a `mut` lend | a read; `let p = mut a.at(i)` lends | 757: every `mut` lend is written `mut` |
| Generic results | lend every heap argument holding `T` | lend only where `T` is not plain at the call | 758 |
| Returning a closure over a local | never | a `move` closure, which owns what it captures | 768 |
| Lent storage declared before its source | an error | allowed in the same block | 760: no destructors |
| Top-level `var` in a module | allowed | main file only | 761 |
| Interior mutability | `Comb` alone had it (19.10) | `@cache` fields, for any struct | no stdlib privilege; `Dsu.find` needs it too |

## 13a. Why, compared with Rust, and limits

**Why mutation XOR access.** Every aliasing bug needs a writer and another
live view of the same data at once; the rule forbids exactly that pair.
It removes four classes:

1. **Invalidation:** a view depends on length or storage and a write
   moves it (`for x in v: v.push(x)`, holding `v[0]` across a push).
2. **Stale reads:** a reader assumes the data holds still (a comparator
   reading the array being sorted, a slice summed while a callee writes).
3. **Self-aliasing:** two names for one thing where code assumed two
   (`merge(mut a, mut b)` that clears `b` when `a` is `b`).
4. **Lost locality:** without it, "nothing here touched `x`" needs
   whole-program knowledge, for the reader and the optimizer.

Two `mut` lends are banned because every `mut` lend also reads. Values,
not objects, already removes most aliasing; XOR is checked only on lends.

**Compared with Rust.** Our lends are second-class: never in a type,
never past their sources' block. A signature names what it borrows by
place (`lends(xs)`), never by a lifetime variable, and generic code that
keeps borrowed items clones them.

- No `&T`, `&mut T` or lifetime variables; a fn says `lends` / `lends(x)`
  instead.
- Parameters are lent or `mut`, or `var` to take ownership (R05.2.3).
- Plain values copy and heap values move by rule (no `derive(Copy)`).
- One closure kind; captures are borrowed per call, not for the closure's
  life, so `let inc = () => cnt += 1; inc(); print(cnt); inc()` compiles.
- Projections are inline callbacks, so they can repair after a write.
- `if i != j` proves disjoint `mut` places; no `split_at_mut`.
- Push generators, so no lending-iterator problem.

Closest relatives: Hylo (mutable value semantics, `inout`, yield
subscripts), Swift (non-escaping closures, exclusivity, `_modify`), Mojo
(`read`/`mut`/`owned`), and second-class values (Osvald et al., 2016).

**Not expressible, on purpose:** closures without `move` that outlive
the variables they use (callbacks stored past their sources); two owners of one mutable value
(pass `mut x` per call); a paused generator (use `List(g)` for lockstep);
a callee that takes ownership (`mut xs` plus `xs.take()`); pointers
between nodes (domain indices). Closures of different types share a fn
type as an enum of exactly those closures, never a `std::function` (see
R05.10.17).

**Sharp edges** (errors and hovers must carry these):

1. `let` copies a plain element, lends a heap element, moves a variable.
   The lend covers that element only: `let r = m[0]` leaves `m[1].push(3)`
   legal, since constant indices are proved apart (R9).
2. Whether a value is lent follows how it was made: `xs.filter(p)` is
   lent, `Filter(xs, p)` owned; hover shows which.
3. Passing `mut seen` freezes it for the value's life; capturing it
   freezes it per walk.
4. A later use extends a lend, so an added `print` can break a write
   between; a nested fn that writes `a` conflicts at its calls.
5. Declaration order matters for R8.
6. A record gaining a heap field stops copying and starts moving; a lint
   or hover badge for plain-ness is open.
7. Re-walking a `mut`-lent generator reruns it against changed state
   (linted).

**Lowering, in one line** (the companion doc is paused): a struct's code
is written once; in C++ each mix of owned and lent fields the program
actually builds is one template instantiation (owned by value, lent by
reference or span), so usually one or two per struct.

## 14. Exercises

Does each snippet compile? `V`, `a: [V]Int`, `g: Graph<V, E>`, `rows:
List<List<Int>>` and `i, j, l, r: V` are in scope unless the snippet
declares them; `a` and `rows` are `var`s. Answers follow each one.

**1.**
```python
var xs = [1, 2]
let ys = xs
print(ys.len)
```
<details><summary>Answer</summary>Yes. <code>xs</code> moves into <code>ys</code> (R2); <code>xs</code> is never used again.</details>

**2.**
<!-- rejects: E0608 -->
```python
var xs = [1, 2]
let ys = xs
print(xs.len + ys.len)
```
<details><summary>Answer</summary>No. <code>xs</code> is used after it moved (R2). Fix: <code>let ys = xs.clone()</code>.</details>

**3.**
```python
let p = (x: 3, y: 4)
let q = p
print(p.x + q.y)
```
<details><summary>Answer</summary>Yes. A record of <code>Int</code>s is plain and copies (R1).</details>

**4.**
<!-- rejects: E0608 -->
```python
fn twice(xs: List<Int>) -> List<Int>:
    var ys = xs
    ys.extend(xs)
    ys
```
<details><summary>Answer</summary>No. <code>xs</code> is a lent parameter; <code>var ys = xs</code> would take ownership of a lent heap value ("Binding a lent value", before R8). Fix: <code>var ys = xs.clone()</code>.</details>

**5.**
<!-- rejects: E0403 -->
```python
fn grow(mut xs: List<Int>): xs.push(0)
let b = List<Int>()
grow(mut b)
```
<details><summary>Answer</summary>No. <code>b</code> is a <code>let</code>, not a mutable place (R3).</details>

**6.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
```python
let w = a[l..r]
print(w.sum())
a[l] = 5
```
<details><summary>Answer</summary>Yes. <code>w</code>'s last use is before the write (R7).</details>

**7.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
<!-- rejects: E0602 -->
```python
let w = a[l..r]
a[l] = 5
print(w.sum())
```
<details><summary>Answer</summary>No. <code>a</code> is read-lent to <code>w</code> until line 3 (R7).</details>

**8.**
<!-- given:
  var rows = [[1, 2], [3]]
  let i = 0 -->
<!-- rejects: E0602 -->
```python
let row = rows[i]
rows.push(List())
print(row.len)
```
<details><summary>Answer</summary>No. <code>row</code> is a lend of <code>rows</code> (§6), and pushing resizes a source (R7). Fix: <code>rows[i].clone()</code>, or print first.</details>

**9.**
<!-- given:
  var rows = [[1, 2], [3]]
  let i = 0 -->
<!-- rejects: E0603 -->
```python
var longest = List<Int>()
for row in rows:
    if row.len > longest.len: longest = row
```
<details><summary>Answer</summary>Yes. <code>row</code> is lent from <code>rows</code>, not from the iteration, so <code>longest</code> becomes lent from <code>rows</code> and stays valid while <code>rows</code> is unwritten (R7, R12). Writing <code>rows</code> while <code>longest</code> is still used is the error; <code>longest = row.clone()</code> owns a copy instead.</details>

**10.**
<!-- given:
  var rows = [[1, 2], [3]]
  let i = 0 -->
<!-- rejects: E0602 -->
```python
for x in rows[i]: rows[i].push(x)
```
<details><summary>Answer</summary>No. <code>rows[i]</code> is read-lent to the loop (R12).</details>

**11.**
<!-- given:
  var rows = [[1, 2], [3]]
  let i = 0 -->
```python
for k in rows[i].keys: rows[i].push(rows[i][k])
```
<details><summary>Answer</summary>Yes. <code>.keys</code> is a plain range taken before the loop; each statement's lends end with it (R11).</details>

**12.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let i = V(1)
  let j = V(3) -->
<!-- rejects: E0601 -->
```python
swap(mut a[i], mut a[j])
```
<details><summary>Answer</summary>No. Nothing proves <code>i != j</code> (R9). Fix: <code>if i != j:</code> or <code>a.swap_at(i, j)</code>.</details>

**13.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(7) -->
```python
fn solve(mut lo: [V]Int, mut hi: [V]Int) = todo
let m = l.next(5)!
solve(mut a[l..m], mut a[m..r])
```
<details><summary>Answer</summary>Yes. The ranges meet at <code>m</code> and can't overlap (R9).</details>

**14.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let i = V(1)
  let j = V(3) -->
<!-- rejects: E0602 -->
```python
let p = mut a[i]
p += 1
a[j] = 0
p += 1
```
<details><summary>Answer</summary>No. <code>a</code> is <code>mut</code>-lent to <code>p</code> until line 4 (R7). Without line 4 it compiles.</details>

**15.**
<!-- given:
  var a = [1, 2]
  var cnt = List(0, 0, 0)
  let i = 0 -->
```python
a.push(a.len)
cnt[a[i]] += 1
```
<details><summary>Answer</summary>Yes. Arguments and indices are evaluated before the target is lent (R11). (Assume <code>a</code> is a <code>List&lt;Int&gt;</code> here and <code>cnt</code> a <code>var</code> map.)</details>

**16.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
```python
fn inc(mut x: Int) -> Int:
    x += 1
    x
a[l] += inc(mut a[l])
```
<details><summary>Answer</summary>Yes, with a lint. The right side runs first, so <code>a[l]</code> is incremented, then <code>inc</code>'s result is added to the new value (R11).</details>

**17.**
```python
var cnt = 0
let bump = () => cnt += 1
bump()
print(cnt)
bump()
```
<details><summary>Answer</summary>Yes. Captures are borrowed per call (R10).</details>

**18.**
<!-- rejects: E0603 -->
```python
fn counter() -> (() -> Int):
    var c = 0
    fn next() -> Int:
        c += 1
        c
    next
```
<details><summary>Answer</summary>No. <code>next</code> writes local <code>c</code>, so it captures <code>c</code> by reference, is lent and can't be returned (R05.10.2, R8). Written <code>() => c</code>, it only reads <code>c</code> at its last use, so <code>c</code> moves in and it compiles.</details>

**19.**
```python
fn adder(k: Int) -> (Int -> Int) = x => x + k
```
<details><summary>Answer</summary>Yes. <code>k</code> is plain, so it is copied in; the lambda is owned (§10).</details>

**20.**
<!-- given:
  domain V = 0..8
  let i = V(1) -->
```python
let ws = read<[V]Int>()
let pick = (x: V, y: V) => if ws[x] <= ws[y]: x else: y
var st = SegTree(pick.opt(), [V] v => Some(v))
st[i] = Some(i)
```
<details><summary>Answer</summary>Yes. <code>st</code> is lent from <code>ws</code> and lives in the same block (R8). (<code>SegTree</code>'s element type here is <code>V</code>.)</details>

**21.**
<!-- rejects: E0602 -->
```python
var xs = [3, 1, 2]
xs.sort(by: x => xs.len - x)
```
<details><summary>Answer</summary>No. <code>sort</code> holds <code>xs</code> <code>mut</code> for the call, and the closure argument reads <code>xs</code> (R10).</details>

**22.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
<!-- rejects: E0602 -->
```python
fn clobber(): a[l] = 0
let part = a[l..r]
clobber()
print(part.sum())
```
<details><summary>Answer</summary>No. <code>clobber</code> writes <code>a</code> while it is lent to <code>part</code> (R7, R10).</details>

**23.**
<!-- given:
  domain V = 0..8
  let g: [V]List<V> = [[1], [2], [], [], [], [], [], []]
  let s = V(0) -->
<!-- rejects: E0602 -->
```python
var seen: [V]Bool = false
for step in dfs(g, from: [s], seen: mut seen):
    if seen[s]: print(s)
```
<details><summary>Answer</summary>No. <code>seen</code> is <code>mut</code>-lent to the generator for the whole walk, so even reading it is excluded (R12). Fix: let the generator report it, or materialize the walk with <code>List(...)</code> first.</details>

**24.**
<!-- given:
  domain V = 0..8
  let g: [V]List<V> = [[1], [2], [], [], [], [], [], []]
  let s = V(0) -->
```python
var seen: [V]Bool = false
let walk = dfs(g, from: [s], seen: mut seen)
let n1 = walk.count()
let n2 = walk.count()
```
<details><summary>Answer</summary>Yes, with a lint: the second walk reruns the DFS against the <code>seen</code> the first one filled, so <code>n2</code> is 0 (R12).</details>

**25.**
<!-- given: use std.math.{divisors} -->
```python
let gs = List(divisors(12), divisors(30))
for d in gs[0]: print(d)
```
<details><summary>Answer</summary>Yes. <code>divisors(12)</code> captures only an <code>Int</code>, so it is owned and can live in a list (§9).</details>

**26.**
<!-- rejects: E0603 -->
```python
fn tail(xs: [V]Int, l: V) -> [V]Int = xs[l..]
```
<details><summary>Answer</summary>No. It returns a lent slice without <code>lends</code> (R5). Fix: <code>lends [V]Int</code>, or return the range <code>l..</code> and slice at the caller.</details>

**27.**
<!-- rejects: E0603 -->
```python
fn pick(x: List<Int>, y: List<Int>) -> lends(x) List<Int> = y[..]
```
<details><summary>Answer</summary>No. The body lends from <code>y</code> but the signature says only <code>x</code> (§6).</details>

**28.**
<!-- rejects: E0603 -->
```python
fn keep(mut out: List<Str>, s: Str): out.push(s)
```
<details><summary>Answer</summary>No. <code>s</code> is lent, and <code>out</code> belongs to the caller (R8). Fix: <code>out.push(s.clone())</code>.</details>

**29.**
<!-- rejects: E0601 -->
```python
struct Pair: left: List<Int>, right: List<Int>
fn both(mut x: List<Int>, mut y: List<Int>) = todo
var p = Pair(List(), List())
both(mut p.left, mut p.right)
both(mut p.left, mut p.left)
```
<details><summary>Answer</summary>Line 4 compiles (different fields, R9); line 5 doesn't (the same place twice).</details>

**30.**
<!-- given:
  domain V = 0..4
  let g: [V]List<(to: V, w: Int)> = [[(to: V(1), w: 1)], [], [], []] -->
```python
var depth: [V]Int = 0
fn visit(v: V, from: ?V):
    for (to: u, ..) in g[v]:
        if u != from:
            depth[u] = depth[v] + 1
            visit(u, v)
visit(V.first!, None)
print(depth.max()!)
visit(V.first!, None)
```
<details><summary>Answer</summary>Yes. A nested fn after a <code>var</code> may write it; the capture is borrowed only during each call (§10, R10).</details>

**31.**
<!-- rejects: E0607 -->
```python
var xs = [1, 2]
let f = () => xs.len
let ys = xs
print(f())
```
<details><summary>Answer</summary>No. <code>xs</code> is captured by <code>f</code>, which is alive until line 4, so it can't move (§10).</details>

**32.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
```python
let evens = a.filter(x => x % 2 == 0)
let total = evens.sum()
let best = evens.max()!.key
a[l] = 0
```
<details><summary>Answer</summary>Yes. Two walks of a read-lent view are fine; <code>evens</code> is dead before the write (R7).</details>

**33.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2) -->
<!-- rejects: E0602 -->
```python
fn evens(xs: [V]Int) -> lends Seq<Int> = xs.filter(x => x % 2 == 0)
for x in evens(a): a[l] += x
```
<details><summary>Answer</summary>No. The result borrows <code>a</code> for the loop, and the body writes <code>a</code> (R12).</details>

**34.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5) -->
```python
var a2 = a.clone()
for x in a.filter(x => x > 0): a2[l] += x
```
<details><summary>Answer</summary>Yes. The loop lends <code>a</code>; the body writes the separate <code>a2</code>.</details>

**35.**
<!-- given:
  domain V = 0..8
  var a: [V]Int = 0
  let l = V(2)
  let r = V(5)
  let queries = [(V(0), V(2))] -->
```python
var best: ?Slice<[V]Int> = None
for (l2, r2) in queries:
    best = a[l2..r2]
print(best!.sum())
```
<details><summary>Answer</summary>Yes: <code>best</code> lives in the same block as <code>a</code> or one nested in it, so it dies no later (R8), and <code>a</code> stays read-lent until line 4. The idiomatic version keeps the range (<code>var best: ?Range&lt;V&gt;</code>) so <code>a</code> isn't frozen meanwhile.</details>
