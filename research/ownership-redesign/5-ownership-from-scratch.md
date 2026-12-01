# Ownership in CP Lang, from scratch

Draft, 2026-11-30. This is the complete ownership model under proposal A: today's model,
tightened. It is written to be read start to finish by a person. Every rule is here, with
the syntax and sugar that go with it. The changes from today's chapter 5 are listed at the
end.

---

## Part 1. Why there is an ownership model at all

Contest code mutates all the time: a DP table filled in a loop, a DSU compressed while it is
read, a vector pushed to while it is walked. In C++, the bugs that come from this are
silent:

```cpp
for (int x : v) v.push_back(x);       // iterator invalidation: undefined behaviour
int &first = v[0]; v.push_back(4);    // `first` may now dangle
sort(v.begin(), v.end(), [&](int a, int b) { return v.size() - a < b; });
                                      // the comparator reads the array being sorted
vector<int> best = rows[i];           // a silent O(n) copy hidden in `=`
```

Python removes undefined behaviour but adds the opposite bug, sharing:

```python
dp = [[0] * m] * n    # n names for one row: dp[0][0] = 1 sets every row
b = a                 # b.append(x) also changes a
```

C++ copies silently and aliases through references; Python never copies and aliases
everything. Rust fixes both, at the price of `&`, `&mut`, lifetimes and `split_at_mut` in a
twenty-minute program.

CP Lang wants Rust's guarantees with Python's surface:

- **No undefined behaviour** from memory: nothing is used after it moves, and nothing
  dangles.
- **No aliasing bug:** nobody can change data while someone else is looking at it.
- **No hidden copies:** the only deep copy is `.clone()`, which you write.
- **No sharing through two names:** `b = a` never makes two names for one list.
- **No run-time cost:** every rule is checked at compile time and generates no code.
- **No ceremony in contest code:** a typical solution writes `mut` at a few call sites and
  nothing else. Annotations such as `lends` and `T: Copy` appear in library signatures.

And two principles about the rules themselves:

- **A signature says everything a caller needs.** Whether your call is accepted, and what it
  borrows, follows from the callee's signature and your own code. Changing a function's body
  without changing its signature never breaks a caller.
- **Each function body is checked once,** on its own, as you type. No error ever appears
  only in a full build, and no error points into code you didn't write because of the types
  you used.

---

## Part 2. The whole model in six sentences

1. **A variable owns its value.** `let` can't change it; `var` can.
2. **Small values copy; heap values move.** Copying a heap value is `.clone()`.
3. **A parameter is a lend of the caller's value.** The callee may use it but never keep it.
   `mut`, written at both ends, lets the callee change it.
4. **A value built from a lend is itself lent.** That includes slices, views, loop items,
   and closures over local state.
5. **While a lent value is alive (until its last use), its sources hold still.** Nobody
   writes them, and a `mut` lend's sources aren't touched at all except through it. A lent
   value can never be kept anywhere that outlives its sources.
6. **Each call is one access to everything it touches:** its arguments, plus whatever the
   called function and its closure arguments capture.

There is one picture behind all of it. Every live lent value holds an arrow to the variables
it borrows from. A variable with an arrow pointing at it is frozen: no writes under a read
lend, no access at all under a `mut` lend. The arrow disappears at the lent value's last use,
and it may never outlive the variable it points at.

Every check asks the same question: **does anyone hold a live view that this write would
break or change underneath them?**

The rest of this document is those six sentences in detail.

---

## Part 2a. The formal core: three kinds, ten rules

Every heap value you can name is one of three **kinds**. Plain values copy, so their kind never
matters.

| Kind | What it is | You may | Made by |
|---|---|---|---|
| **owned** | the value itself, yours alone | read; write it if the name is a `var`; move it; keep it anywhere | a fresh value, an owned result, `.clone()`, moving a variable |
| **read lend** | a view of someone else's value | read it | reading a heap place (`rows[i]`, `s.f`), a parameter, a view (`a[l..r]`), a `lends` result |
| **`mut` lend** | a handle on someone else's place | read it and write the place | `mut place`, always written |

Expressions are either **places** (a variable, a field, an element, a slice, a `lends mut`
result) or **values** (everything else). That one split, plus the kind, decides every binding:

| Right side | `let x = ...` / `var x = ...` gives |
|---|---|
| a fresh or owned value: `[1, 2]`, `make(n)`, `ys.clone()` | owned |
| an owned variable `b` | owned: `b` moves into `x` (copies if plain) |
| any other heap place: `b[i]`, `b.f`, `b[l..r]`, `a.at(i)` | read lend of `b` / `a` (copy if plain) |
| a lent value: a parameter, a view, a `lends` result, another lend | the same kind, same sources |
| `mut place`: `mut b[i]`, `mut a.at(i)`, `mut q` | `mut` lend (only with `let`) |

**The ten rules:**

1. **Three kinds.** Every heap value is owned, a read lend or a `mut` lend. Plain values are
   always copies.
2. **The right side decides the kind; the keyword never does.** Read the right side with the
   table above.
3. **The keyword decides only rebinding.** `let x` can never be reassigned. `var x` can.
4. **Writing through a name needs an owned `var` or a `mut` lend.** An owned `var` writes its
   own value. A `mut` lend writes the place it came from. A read lend or an owned `let` is
   read-only all the way down.
5. **A `mut` lend is always written `mut`,** at the call (`f(mut a)`) and at the binding
   (`let p = mut a[i]`). Without `mut`, a place is read: `let x = a.at(i)` is a read lend
   even though `at` lends `mut`.
6. **A lend lives until its last use,** counting every re-lend made from it. While it lives,
   its sources hold still: no writes under a read lend, no access at all under a `mut` lend,
   except through the lend.
7. **Re-lending.** From a lend you can lend again. `let b = a` where `a` is a `mut` lend gives
   a read lend, and `a` can't write while `b` lives. `let b = mut a` gives a `mut` lend of the
   same place, and `a` can't be used while `b` lives. When the last of them is done, `a` is
   usable again, and any `lends mut` write-back code runs.
8. **A `var` holds what was last assigned.** While that is a lent value, such as
   `var rest = a[..]`, the `var` is lent: it can be read and reassigned
   (`rest = rest.drop(1)`), but not written through. A `mut` lend
   can't be a `var`: on a `mut` lend, `p = 5` writes the place, so rebinding it would make `=`
   ambiguous. Keep the position in a plain `var i` and take `mut a[i]` where needed.
9. **Where each kind may go.** Owned values go anywhere. Lent values stay in their sources'
   block: never returned except by a `lends` function, never stored through a parameter or in
   a top-level `var`. A plain parameter accepts any kind; a `mut` parameter needs an owned
   `var` or a `mut` lend; a `var` parameter takes an owned value, which moves in.
10. **Changing kind.** Owned becomes lent only by being read or lent (`b[i]`, `mut b`). Lent
    becomes owned only by `.clone()`, or for a place, `take()` / `replace(v)`.

The answers to the questions that come up most:

- **"Is this `let` owned or lent?"** Look at the right side (rule 2). Hover always shows it.
- **"Does `var` mean owned?"** It means rebindable (rule 3). In practice a `var` is almost
  always owned. The one exception is a lent view consumed from the front (rule 8).
- **"Can I lend a lend?"** Yes (rule 7). The original is frozen until the new lend is done.
- **"When does `lends mut` write-back run?"** After the last use of the lend and every
  re-lend of it (rules 6 and 7).

---

## Part 3. Values

### 3.1 Plain values and heap values

A value is **plain** when no part of it lives on the heap:

- `Int`, `Bool`, `Char`, `F64`, `Mod<P>` and the other numbers;
- domain values, positions, cuts and ranges;
- optionals, tuples, records and enums made only of plain values;
- functions and closures that capture only plain values.

Everything else is a **heap value**: `List`, `Map`, `Set`, `Str`, `[D]T` arrays, `Graph`,
`SegTree`, and any struct, tuple or enum that holds one anywhere inside it.

Plainness is decided by shape, never declared. A struct of two `Int`s is plain; give it a
`List` field and it becomes a heap value.

### 3.2 Plain values copy

Using a plain value never affects the original:

```cp
let p = (x: 3, y: 4)
let q = p          // a copy
print(p.x + q.y)   // both usable
```

### 3.3 Heap values move

Binding a heap value, passing it to a constructor, putting it in a container or returning
it **moves** it. A move costs a few machine words, never a deep copy. After a move, the old
variable can't be used:

```cp
var xs = [1, 2]
let ys = xs       // xs moves into ys: O(1)
print(xs.len)     // error: xs moved on the line above; write xs.clone() there
```

The check follows every path. A move in one branch of an `if`, or in an earlier pass of a
loop, makes later uses errors too.

`let b = a` is never a silent copy. Copying a heap value costs O(n), and an O(n) step must
look like one.

### 3.4 `.clone()` is the only deep copy

```cp
let ys = xs.clone()   // O(n), and you can see it
```

### 3.5 Last use moves for free

When a variable is read for the last time, it moves into wherever it goes, with no
`.clone()` needed:

```cp
var dp = [0 for _ in 0..n]
for _ in 0..k:
    var next = [0 for _ in 0..n]
    ...
    dp = next          // next is never used again: it moves, no copy
```

This applies anywhere the rest of the block never names the variable again: no read, no
store, no `mut` argument. It includes closures, which can take a variable at its last use
(Part 10.4).

### 3.6 Moving out of a place that stays alive: `take`, `replace`, `swap`

An element of a list can't simply move out, because the list still exists and needs
something in that slot. Three operations handle this:

- `xs[i].take()` moves the value out and leaves the type's empty value behind: `None` for a
  `?T`, an empty `List`, `Str`, map or set. It exists only where such an empty value exists.
- `xs[i].replace(x)` puts `x` in and returns the old value.
- `swap(mut a[i], mut a[j])` and `xs.swap(i, j)` exchange two places.

```cp
var moved = out[v].take()   // out[v] is now empty
```

---

## Part 4. Bindings, places and mutation

### 4.1 `let` and `var`

- `let x = e` binds `x`. It can't be reassigned or changed, all the way down.
- `var x = e` binds a mutable variable: `x = e2`, `x.push(..)` and `x[i] = ..` are allowed.

### 4.2 Places

A **place** is something that can be written or lent `mut`:

- a variable;
- a field: `s.f`;
- an element: `a[i]`, `g[u, v]`;
- a slice: `a[l..r]`;
- the result of any projection (Part 6.4).

### 4.3 Mutation needs a mutable place

Writing, pushing, calling a `mut self` method or passing `mut x` requires `x` to be one of:

- a `var`;
- a `mut` parameter;
- a `mut` lend (`let p = mut ...`).

`let` bindings and plain parameters are read-only all the way down. Struct fields not
declared `var` are fixed; rebuild the struct with `e with w: x` instead of assigning `e.w`.

### 4.4 Reading an element: copy if plain, lend if heap

```cp
let x = a[i]       // a: List<Int>. x is a copy
let row = rows[i]  // rows: List<List<Int>>. row is a read lend of rows, not a copy
```

`row` behaves like a view into `rows`. While `row` is alive, `rows` can't be written
(Part 7). If you want to keep the row, write `rows[i].clone()`.

The lend covers only that element as far as the checker can prove it. `let r = m[0]` still
leaves `m[1].push(3)` legal, because constant indices are provably apart (Part 8).

### 4.5 Naming a place: `let p = mut a[i]`

```cp
let p = mut cnt[k]
p += delta          // writes cnt[k]
if p == 0: cnt.remove(k)   // fine: p is no longer used, so cnt is free again
```

`p` is a `mut` lend of `cnt`. It lasts until `p`'s last use, not to the end of the block.

---

## Part 5. Functions: parameters and results

### 5.1 The three parameter modes

| Written | Mode | At the call | In the body |
|---|---|---|---|
| `xs: List<Int>` | lent (read) | `f(a)` | read-only; can't be kept |
| `mut xs: List<Int>` | lent (`mut`) | `f(mut a)` | may write, even replace whole: `xs = List()` |
| `var xs: List<Int>` | owned | `f(a)` (a heap `a` moves in) | the function's own value, mutable |

The modes don't combine, and there is no other: no `&T`, no `&mut T`, no lifetimes.

```cp
fn grow(mut xs: List<Int>): xs.push(1)
var a = List<Int>()
grow(mut a)        // fine: you see who writes a
grow(a)            // error: grow takes `mut xs`; write grow(mut a)

fn split(var xs: List<Int>) -> Int:   // xs is split's own
    xs.push(0)
    xs.len
let ys = [1, 2]
print(split(ys))   // ys moves in; ys can't be used after
```

Writing `mut` at the call is required. It makes every write visible where it happens.

### 5.2 Method receivers

A receiver is a parameter with no marker at the call:

```cp
struct Acc:
    var total: Int
    fn add(mut self, x: Int): total += x
var acc = Acc(0)
acc.add(3)         // needs acc to be a mutable place
```

A method call resolves to the receiver type's own method first. So a type's own non-`mut`
`swap`, or a field holding a function named `add`, is called like any other method and needs
no mutable place.

### 5.3 Optional `mut` parameters

`seen: ?mut [V]Bool = None` takes either `mut x` or nothing. In the body,
`if let s = seen:` binds `s` to the caller's place, so `s[v] = true` writes the caller's
array. When the call leaves it out, the `if let` is skipped. This is how
`dfs(g, from: [s], seen: mut seen)` shares one table across several walks.

### 5.4 Results are owned unless declared `lends`

A function returns an owned value. Returning moves, which is O(1):

```cp
fn make(n: Int) -> List<Int>:
    var xs = List<Int>()
    for i in 0..n: xs.push(i)
    xs                      // moves out
```

Returning a parameter, part of one, or anything built from one is returning a lent value.
That needs `lends` in the signature, or a `.clone()`:

```cp
fn same(xs: List<Int>) -> List<Int> = xs
// error: returns the lent parameter xs; return xs.clone(), or declare `-> lends List<Int>`
```

### 5.5 How std decides between owning and lending

One rule: **a result owns its data when copying what it needs fits within the cost the
function already documents. It lends only when copying would cost more than building.**

So O(n) builds own their result: `Graph.directed`, `Rooted`, `LcaTable`, `SegTree`. O(1)
views and adapters lend: `a[l..r]`, `.filter`, `.map`, `g.weighted(f)`. In a signature,
`lends` always means "O(1), and borrows".

Sharing a domain is not a lend. Domains are types, so a table indexed by `t.Pre` holds
nothing of `t`.

---

## Part 6. `lends`: functions that return borrowed values

### 6.1 The three spellings

```cp
fn window(xs: [V]Int, l: V) -> lends [V]Int = xs[l..]                // read lend
fn pick(a: List<Int>, b: List<Int>) -> lends(a) List<Int> = a        // borrows only a
struct Cell<D, T>:
    var a: [D]T
    pub fn at(mut self, i: D) -> lends mut T = self.a[i]             // a writable place
```

- `-> lends T`: the result borrows from every non-plain parameter.
- `-> lends(a, b) T`: the result borrows only from the named parameters. The body is checked
  against this, so borrowing from `b` in `pick` is an error inside `pick`.
- `-> lends mut T`: the result is a place the caller can write through.

A `lends` result whose value turns out to be plain at a call borrows nothing: a lend of a
plain value is just a copy.

### 6.2 Why no lifetimes are needed

A call to a `lends` function passes the rest of the caller's block as a callback:

```cp
let w = window(a, l)
use(w)
// means: window(a, l, w => use(w))
```

So a lent result can never outlive the caller's block, and nothing needs a lifetime.
`return` and `break` in that rest-of-block act on the caller, because it is the caller's
code.

### 6.3 `lends mut` and write-back

A `lends mut` result is a place: `a.at(i) = 5` writes into the slot. Fields and elements
under it are places too, for `=` and every compound operator: `a.at(i).v += 1`.

A one-expression body lends that expression. A block body lends with `lend mut place`, and
every path through the block must reach exactly one `lend`. Code after the `lend` runs when
the caller is done with the place. That is how a segment tree repairs its ancestors after
you write a leaf:

```cp
pub fn at(mut self, i: D) -> lends mut T:
    let k = leaf(i)
    lend mut tree[k]
    repair_up(k)       // runs after the caller's write
```

### 6.4 Indexing is just a `lends` function

Indexing, slicing, `.rev`, `.map` and `.filter` are all `lends` functions, called
projections. `a[i]` calls the type's `at`, `a[l..r]` its slice projection. So
`let row = rows[i]` and `let w = a[l..r]` are lent values by the ordinary rule, with nothing
special about `[]`. A user type gets indexing by declaring the same projections.

---

## Part 7. Lent values

### 7.1 What is lent

A value is **lent** when any part of it is lent:

1. a parameter, or anything a `lends` function returns;
2. a struct, tuple or enum with a lent field: `Filter(self, keep)` when `self` is lent;
3. a generator value with a lent argument: `dfs(g, from: [s])`;
4. a loop item, for one iteration;
5. a closure or nested function that captures a local `var`, a local heap value or a heap
   parameter by reference (Part 10).

A value is a **`mut` lend** when any part is a `mut` lend. Its **sources** are the variables
its parts borrow, followed through every step. Everything else is owned.

Lent or owned is a mode, not part of the type. `xs.filter(p)` is a lent `Filter`;
`Filter(xs, p)` built from an owned `xs` is an owned `Filter` (it moves `xs` in). Hover
shows which one you have.

### 7.2 A live lend freezes its sources

A lent value is **alive** from where it was made to its last use, not to the end of the
block.

- **Read lend:** its sources can be read, but not written, resized or moved.
- **`mut` lend:** its sources can't be touched at all, except through the lend.

```cp
var a: [V]Int = 0
let w = a[l..r]
a[l] = 5            // error: a is lent to w until the next line
print(w.sum())
```

Swap the last two lines and it compiles: `w` is dead before the write.

Because "alive" means "until last use", adding a later use extends a lend. An added `print`
can break a write in between. The error says which use kept the lend alive.

### 7.3 Binding a lent value

Part 2a's table and rules 2, 3 and 8 cover it:

- `let ys = xs` where `xs` is lent re-lends it: same sources, no copy.
- `var ys = xs` is the same lend, rebindable. Writing through it is an error that suggests
  `xs.clone()`, since `ys` doesn't own anything.
- Plain values copy either way.

---

## Part 8. Storing lent values (structs, containers, closures)

### 8.1 The storage rule

A lent value may be bound by `let`, put in a struct field, or pushed into a container,
**if that storage is in the same block as every source, or a block nested inside it.** Lends
already end at their last use, and nothing has a destructor, so storage in the same block can
never observe a source after it changes.

```cp
let ws = read<[V]Int>()
let pick = (i: V, j: V) => if ws[i] <= ws[j]: i else: j
var st = SegTree(pick.opt(), [V] v => Some(v))   // fine: st lives in ws's block
```

Here `st` holds `pick`, which borrows `ws`. So `ws` holds still while `st` is alive, and
`st` can't leave the block.

### 8.2 Where a lent value may never go

- **Returned,** unless the function is declared `lends`.
- **Stored into anything reached through a parameter.** A `mut` parameter's storage belongs
  to the caller, and might outlive the source.
- **Stored in a top-level `var` by a function.** The main program's own top-level statements
  may, because the file body is their block (Part 12).

```cp
var best = List<Int>()
for r in rows:
    if r.len > best.len: best = r      // error: r is lent for one iteration; write r.clone()

fn keep(mut out: List<Str>, s: Str): out.push(s)
// error: out belongs to the caller; push s.clone()
```

### 8.3 Structs that hold lends

There is one kind of struct. Whether a particular value is owned or lent depends on what
built it:

- **Generated constructors** (`S(a, b)`, struct literals) take their arguments by value. An
  owned argument moves in. A lent argument makes the whole struct lent, with that argument's
  sources. That is how a library struct holds a source or a closure: `Filter(self, keep)`.
- **Custom constructors** (`SegTree(max, a)`, `Heap.new(by: f)`) are ordinary static
  functions. Their parameters are lent for the call, and their result is owned unless the
  signature says `lends`. A custom constructor that keeps a closure or source argument must
  declare `-> lends Heap<T>`. An owned result never keeps its source busy.

```cp
struct Holder: xs: List<Int>
var a = [1, 2]
let h = Holder(a)          // a moves into h
print(a.len)               // error: a was moved into h; write Holder(a.clone())
```

### 8.4 Generic results

A generic function whose result type holds one of its type parameters, directly or through
a struct field (`MinCount<T>`, `Filtered<S, T>`), needs no `lends`. At each call, the result
borrows every argument that carries that type parameter, **if the type the call picks for it
holds storage.**

- `filter(xs, p)` with `xs: List<Int>` returns a `Filtered` whose `src` is `xs`, so it
  borrows `xs`.
- `MinCount(5)` picks `T = Int`, which is plain, so it borrows nothing.
- `acc.top()` on an `Acc<Int>` returns an `Int`, so it borrows nothing from `acc`, even
  though `acc` itself holds a list.
- `h.top()` on a `Heap<List<Int>>` borrows `h`, because `T = List<Int>` holds storage.

This needs only the signature and the caller's own types, never the body. An owned binding
passed where it is read for the last time, as in `return Some(out)`, moves into the result
and borrows nothing.

---

## Part 9. Overlap: when two lends may coexist

### 9.1 The rule

**Two live lends of overlapping places, one of them `mut`, are an error unless the compiler
proves them apart.** Two `mut` lends always count, because every `mut` lend also reads.

### 9.2 What counts as proved apart

- **Different fields** never overlap: `f(mut s.left, mut s.right)` is fine.
- **Two elements** are apart when the facts at that point prove the indices differ:
  `if i != j`, an `assert`, `i < j`, value ranges, distinct literals.
- **Two slices** are apart when their ranges are proved disjoint:
  `solve(mut a[l..m], mut a[m..r])` is fine.
- **Different projections of one receiver** always conflict: `g[r]` and `g[.., c]` of one
  grid.
- **A container's length** can't change while any place in it is lent:
  `let x = mut xs[i]` then `xs.push(..)` is an error.

```cp
swap(mut a[i], mut a[j])                // error: a[i] and a[j] may be the same element
if i != j: swap(mut a[i], mut a[j])     // fine
swap(mut a[0], mut a[1])                // fine: distinct literals
```

There is no `split_at_mut`. The proof comes from facts you already wrote.

---

## Part 10. Calls, closures and nested functions

### 10.1 A call is one access to everything it touches

A call touches:

- its arguments;
- the variables the called function or nested function captures;
- the captures of every closure argument.

It touches all of them for the duration of the call. Those accesses must not conflict with
each other (Part 9) or with live lends (Part 7):

```cp
var xs = [3, 1, 2]
xs.sort(by: x => xs.len - x)
// error: sort holds xs `mut` for the call, and the closure reads xs
```

Inside the main program, a function that writes a top-level `var` touches that `var` at
every call, through any depth of calls:

```cp
var a: [V]Int = 0
fn clobber(): a[V.first!] = 0
let part = a[l..r]
clobber()                   // error: clobber writes a, and a is lent to part
print(part.sum())
```

A library function can't touch top-level state (Part 12). What it touches is exactly its
arguments and its closure arguments' captures, all visible at the call.

### 10.2 Closures and nested functions are one thing

A lambda (`x => ...`, block lambdas included) and a nested `fn` are both function values with
captures. They differ only in spelling:

- A nested `fn` can take explicit type parameters and attributes (`@memo`), and sibling
  nested `fn`s see each other, so mutual recursion works.
- A lambda infers its parameter types from where it is used, and its `let` name is visible
  only inside its own body.
- Both may call themselves, and both can be generators (`-> yields T`).
- `return` inside a lambda returns from the lambda.

### 10.3 What is captured, and how

- **Plain `let`s and plain parameters are copied in.** They can't change during the call, so
  a copy behaves the same and costs nothing.
- **Local `var`s, local heap values and heap parameters are captured by reference.** The
  function value is then lent, with those variables as its sources.
- **Top-level names are not captures.** Any function in the main program may use them.

A nested function declared after a `var` may read and write it directly; there is no
`mut fn`:

```cp
fn bridges(n: Int, g: [V]List<V>) -> Int:
    var low = [0 for _ in 0..n]
    var seen = [false for _ in 0..n]
    fn dfs(p: Int, u: Int):
        seen[u] = true
        low[u] = u
        for v in g[u]:
            if not seen[v]: dfs(u, v)
            if p >= 0: low[p] min= low[u]
    dfs(-1, 0)
    low[0]
```

### 10.4 Captures are borrowed per call

A closure borrows its by-reference captures only while it runs, not for its whole life:

```cp
var cnt = 0
let inc = () => cnt += 1
inc()
print(cnt)        // fine: inc isn't running
inc()
```

A captured variable can't be moved while the closure is alive. A `mut` capture is exclusive
for each call, so passing `mut a[l]` to a function that also writes the captured `a` is an
error.

### 10.5 Keeping and returning closures

A closure that captures by reference is a lent value, so the storage rule applies. It can be
bound, passed, or stored in a local `var` or struct in its sources' block. It can't be
returned or stored past them.

**A capture at the variable's last use moves in instead.** The closure then owns that
value, so it is not lent by it and may be returned or stored anywhere:

```cp
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    return x => x + base[0]     // base is never used again: it moves into the closure
```

A closure may read a variable it moved in, but not write it. If you need state that changes
across calls, use a struct with a `mut self` method.

A closure passed as an argument is a parameter of the callee. The callee can call it but
never keep it, so every closure argument is inlined and costs nothing.

### 10.6 Memoized functions

A `@memo` function may not capture a `var` it could see change, since that would make the
memo table wrong.

---

## Part 11. Loops, generators and views

### 11.1 Views

A **view** is a lent value that is a sequence: `a[l..r]`, `a.filter(p)`, `a.map(f)`. It is
an ordinary struct whose `src` field holds a lent source, so Parts 7 and 8 cover it with
nothing extra.

### 11.2 Generator values

A generator value is a generator function with its arguments filled in:
`let walk = dfs(graph, from: [s])` runs nothing yet. It holds its arguments the way a struct
holds fields:

- `divisors(12)` is owned and can be stored or returned;
- `dfs(graph, from: [s])` is lent from `graph`;
- `dfs(graph, from: [s], seen: mut seen)` is a `mut` lend of `seen`.

### 11.3 Walking

`for x in g: body` calls the generator with `body` as its loop body. Every walk reruns the
generator from the top, with the current state of its arguments.

- The generator's lends are live for the whole walk. The body may read a read-lent source
  but not write it, and may not touch a `mut`-lent one.
- The item `x` is the body's parameter. Plain items copy; heap items are lent for one
  iteration, so keep one with `x.clone()`.
- `break`, `continue` and `return` in the body act on the loop and the enclosing function,
  even through recursive generators.
- Walking a `mut`-lent generator value twice is legal but linted: the second walk sees what
  the first changed.

```cp
for x in xs: xs.push(x)            // error: xs is read-lent to the loop
for i in xs.keys: xs.push(xs[i])   // fine: xs.keys is a plain range, fixed before the loop

var seen: [V]Bool = false
for step in dfs(g, from: [s], seen: mut seen):
    seen[s] = true                 // error: seen is lent `mut` to the dfs for the whole loop
```

Passing `mut seen` freezes `seen` for the generator value's whole life. A nested generator
that captures `seen` freezes it only during each walk.

---

## Part 12. Top-level state

- **The main program's file body is a function.** Its top-level `let`s are visible to every
  function in the file. A top-level `var` is visible to functions declared after it, which
  may read and write it.
- **A function reads top-level state as a lend,** as it reads a parameter. `let b = g` lends
  `g`; `var b = g` on a heap `g` is an error that suggests `g.clone()`.
- **No function may store a lent value in a top-level `var`.** The file body's own
  statements may, since it is their block.
- **Library modules have no top-level `var`.** A module may declare top-level `let`s
  (constants, tables computed once), but not mutable state. So a library function's effects
  are always visible in its signature and at its call.

---

## Part 13. Evaluation order

Operands run left to right. An assignment or compound assignment runs in three steps:

1. its right side;
2. then the target's index expressions;
3. then it lends the target for the write.

So each lend ends before the next starts, and all of these are fine:

```cp
a.push(a.len)
a[i] = a[j] + 1
a[1] min= a[0]
cnt[a[i]] += 1
low[p] min= low[u]
```

`xs[0] = xs.pop()!` and `a[l] += inc(mut a[l])` also compile, with a lint: a right side that
writes the target's container is legal but easy to misread.

---

## Part 14. Generics

### 14.1 A generic body is checked once

A generic function is checked once, against its signature, never once per type it is used
with. Inside the body, a value of a type parameter `T` behaves like a **heap value**,
whatever type a caller picks:

- binding it where it is used again is a use-after-move;
- reading `self.a[i]` and then writing `self` while that read is used is a write under a
  live lend.

```cp
fn twice<T>(x: T) -> (T, T) = (x, x)   // fine: two read lends of the lent x
fn rot<T>(mut xs: List<T>):
    let x = xs[0]       // a lend of xs, since T may hold storage
    xs[0] = xs[1]       // error: xs is written while x still borrows it
    xs[1] = x
```

Write such bodies so they work for any `T`, with `swap`, `take`, `replace` or by returning
the removed value:

```cp
fn rot<T>(mut xs: List<T>): xs.swap(0, 1)
```

### 14.2 `T: Copy`

`T: Copy` makes `T` plain in the body, so values of type `T` copy:

```cp
fn rot<T: Copy>(mut xs: List<T>):
    let x = xs[0]       // a copy
    xs[0] = xs[1]
    xs[1] = x
var a = [1, 2]
rot(mut a)              // fine: Int is plain
var b = [[1], [2]]
rot(mut b)              // error at this call: List<Int> is not Copy
```

`Copy` holds for exactly the plain types, by shape. Nobody writes an impl of it.

Whether the program actually copies a value at run time is a separate question. That's code
generation: a `Copy` value may be passed by reference, and a move may be a memcpy. `Copy`
only decides what the body may do.

### 14.3 Requirements on fields go in the signature

A generic function that walks the fields of `T` (`fields(x)`) states what it needs from them
in its signature, such as `where fields(T): Eq`. A caller whose type doesn't meet it gets the
error at its own call, naming the field. A body that only moves, lends or counts fields needs
no bound.

### 14.4 What a caller can rely on

From a generic signature alone, a caller knows:

- whether each argument is read, written (`mut`) or taken (`var`);
- whether the result borrows its arguments, and which ones (`lends`, or Part 8.4 for type
  parameters);
- what each type parameter must satisfy (`T: Copy`, `T: Ord`, `fields(T): Eq`).

Nothing about the body changes any of these.

---

## Part 15. Interior caches: `@cache` fields

Some methods are logically reads but want to write: path compression in `Dsu.find`, lazy
factorial tables in `Comb`, tag pushes in a lazy segment-tree query, splay-tree reads. A
field marked `@cache` may be written through a read `self`:

```cp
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

**The compiler checks these, which keep it memory-safe:**

1. No `lends` result, projection or stored value borrows a `@cache` field, so no outside
   view can see it change.
2. Only the struct's own methods write it.
3. Inside the struct, a cache write is a `mut` access to the field. A method walking
   `self.parent` can't call `self.find` partway through.
4. A method holding a lend into the field may not call a closure or function parameter,
   since that could reach back into the struct.
5. Derived `==`, hashing, ordering and printing skip `@cache` fields.

**The author promises this, which keeps it correct:** cache writes change no answer. Every
sequence of public calls gives the same results as if the cache writes were undone. Stress
runs check the promise by undoing cache writes and comparing outputs.

---

## Part 16. Bit rows: `@bits` fields

A struct over a domain may mark one `List<U64>` field `@bits`. The field holds one bit per
position of the domain, and every bit past the domain's end is zero. The author promises that
the words are the set: the count is their popcount, empty means all words are zero, and
`&`, `|` and `^` combine them word by word. That lets the compiler fuse chains like
`(a & b & c).len` into one loop. `Bitset<D>` is declared this way.

---

## Part 17. How to check a snippet by hand

1. **Mark each binding** owned or lent. For lent ones, note the sources and the line of last
   use.
2. **Moves:** is any heap variable used after it moved, on any path?
3. **Mutation:** is every write, `mut` argument and `mut self` call on a mutable place?
4. **Live lends:** between each lent value's creation and last use, does anything write,
   resize or move a source, or touch a `mut`-lent source? Include what called functions and
   closures touch.
5. **Keeping:** is a lent value returned without `lends`, stored through a parameter or in a
   top-level `var` by a function, or stored outside its sources' block?
6. **Overlap:** does any call or statement hold two overlapping places, one `mut`, without a
   proof they differ?
7. **Order:** right side, then target indices, then the write. Only lends alive at the same
   moment can conflict.

If every step passes, it compiles.

The compiler does exactly this, once per function body, as you type. After the whole program
is assembled, a later step decides how to run it (which values move, which copy, where
storage is freed, what is passed by pointer), but it never rejects anything.

---

## Part 18. Syntax and sugar, all in one place

| You write | Meaning |
|---|---|
| `let x = e` / `var x = e` | immutable / mutable binding; heap `e` moves in, plain `e` copies |
| `e.clone()` | explicit O(n) deep copy |
| `xs[i].take()` / `xs[i].replace(v)` | move out, leaving empty / leaving `v` |
| `swap(mut a, mut b)`, `xs.swap(i, j)` | exchange two places |
| `fn f(x: T)` | `x` is a read lend |
| `fn f(mut x: T)`, called `f(mut a)` | `x` is a `mut` lend of the caller's place |
| `fn f(var x: T)`, called `f(a)` | `x` is owned; a heap `a` moves in |
| `fn m(mut self)` | method that writes its receiver; receiver must be a mutable place |
| `seen: ?mut [V]Bool = None` | optional `mut` parameter; `if let s = seen:` reaches the place |
| `-> T` | owned result |
| `-> lends T` | result borrows every non-plain parameter |
| `-> lends(a, b) T` | result borrows only `a` and `b` |
| `-> lends mut T` | result is a writable place |
| `lend mut place` (in a block body) | the place a `lends mut` block hands out; code after it runs after the caller's write |
| `let p = mut a[i]`, `let p = mut a.at(i)` | name a place; `p` is a `mut` lend of `a` |
| `let q = mut p`, `let r = p` | re-lend a lend; `p` is frozen until `q` / `r` is done |
| `var rest = a[..]; rest = rest.drop(1)` | a lent `var`: rebindable within the same sources |
| `let r = rows[i]` | heap element: read lend; plain element: copy |
| `a[l..r]`, `.filter`, `.map`, `.rev` | views: lent from their source |
| `T: Copy` | `T` is plain in the body |
| `where fields(T): Eq` | every field of `T` supports `==` |
| `@cache field` | writable through a read `self`, under the five checks |
| `@bits field` | a bit row over a domain |
| `S(a, b)` | generated constructor: moves owned arguments in; a lent argument makes it lent |

---

## Part 19. What happens in the generated C++

- An owned field is a C++ value. A lent field is a reference or a span.
- Each mix of owned and lent fields that a program builds is one template instantiation,
  usually one or two per struct.
- A move is `std::move`, a few words. A read lend is passed by reference with no copy.
- The C++ never aliases two `mut` places, so a `mut` parameter can be marked
  `__restrict`. It never keeps a reference past its source, so even with index checks
  compiled out there is no undefined behaviour from aliasing.
- A closure argument is inlined. Nothing lowers to `std::function`.

---

## Part 20. Sharp edges

These are the places the model can surprise you, so errors and hover explain them:

1. `let` copies a plain element, lends a heap element and moves a variable.
2. Lent or owned isn't part of the type: `xs.filter(p)` is lent, `Filter(xs, p)` owned.
   Hover shows which.
3. Passing `mut seen` to a generator freezes `seen` for the value's life; capturing it in a
   nested generator freezes it only per walk.
4. A later use extends a lend, so an added `print` can break a write in between.
5. A record that gains a heap field stops copying and starts moving. That is always a compile
   error, never a silent change in behaviour.
6. Re-walking a `mut`-lent generator reruns it against changed state (linted).

---

## Part 21. What you can't express, on purpose

- **Closures that write their own state after being returned.** Use a struct with a
  `mut self` method.
- **Two owners of one mutable value.** Pass `mut x` to each call, or capture `x`.
- **A paused generator.** Collect it with `List(g)` to walk two in lockstep.
- **Pointers between nodes.** Use domain indices, or an arena you hold.
- **A container of different closures.** Each closure has its own type; use an enum of the
  cases.

---

## Part 22. Changes from today's chapter 5

| Today | Now | Why |
|---|---|---|
| A generic instance silently copies a `T` where it must | A generic body is checked once; `T` is a heap value unless `T: Copy` | Signature says everything; errors in the editor |
| `fields` walks checked per concrete type | Requirements in the signature: `where fields(T): Eq` | Same |
| A generic result borrows every heap argument holding `T` | Only when the call's type for `T` holds storage | `acc.top()` on `Acc<Int>` no longer locks `acc` |
| A closure over a local heap value or `var` can never be returned | A capture at the variable's last use moves in; that closure is owned | Returning a closure over a cloned table works |
| Lent storage must be declared after its sources | Dropped; same block is enough | No destructors; lends end at last use |
| `var ys = xs` with a lent parameter is an error | Allowed as a lent `var`; writing through it is the error | One binding rule: the right side decides the kind |
| `let p = a.at(i)` with `at` lending `mut` was a `mut` lend | A `mut` lend is always written `mut`: `let p = mut a.at(i)` | You can see every `mut` lend |
| Any module may have top-level `var`s, and calls touch them at any depth | Only the main program has top-level `var`s | Library effects are visible in signatures |

Two current compiler bugs are not rule changes: the checker must end a lend at its last use
(today `let p = mut m[k]` stays lent to the end of the block) and must follow the evaluation
order (today `a[1] min= a[0]` is rejected).
