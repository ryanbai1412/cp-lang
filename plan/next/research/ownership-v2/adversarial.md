# Ownership v2: adversarial pass (stage 7, first pass)

| # | Attack | Result | Fix |
|---|---|---|---|
| A1 | `fn mix<T>(a: List<T>, mut b: List<T>)`: `b.push(a[0])` | rejected in `mix`: `a[0]` is lent and `push` takes `var v: T` | none: the fix is `a[0].clone()` (no marks, decision 766) |
| A2 | a list of borrowed items | inexpressible: lends never appear in a type | none |
| A3 | generic takes `var s: S` and keeps items of `s` | items through the bound are lent per iteration, so keeping one is a clone | none |
| A4 | adapter temporary: `xs.filter(p).collect()` | ok: `collect` clones the items it keeps; free at plain types | none |
| A5 | generator yields a lend of its local buffer | rejected (design 5) | none |
| A6 | closure yielded or passed as fn value (`a_esc_03`, `t21`) | lent closure, so an owned `yields`/result rejects it | none |
| A7 | write-capturing closure stored in a list | rejected: second class | none |
| A8 | two `lends mut` of one list via `at(i)`, `at(j)` | rejected: one `mut` lend per place | disjoint `swap(i, j)` in std |
| A9 | body edit changes what a call lends | impossible: lends come from callee signatures | callee-edit test |
| A10 | moving a generic `T` twice where `T = Int` | rejected at definition (heap-like `T`) | `T: Copy` |
| A11 | `b[0] = x` with `x` lent and `b` longer-lived | must be rejected: index store is a store into `b` | store rule targets the container root, not the place temporary |
| A12 | trait `Seq.iter` yields owned `T`, List's impl yields lends; `fn f<S: Seq<T>, T>(mut s: S) -> List<T>` collects `s`'s items, then writes `s` | hole: the body sees owned `T` and can write or drop the source under the items | solving a bound through a lending impl binds `T` lent from the arguments whose types mention `S`; a `mut` or `var` such argument is a call error (design 4) |
| A13 | `let m = xs.filter(p).map(f)`: `map` lends its receiver, a `Filtered` temporary | would reject: lends a temporary that dies at the statement's end | a temporary lent by a `let` initializer lives as long as the binding (as in C++ and Rust) |
| A14 | place pair `last(self) -> lends T` / `last(mut self) -> lends mut T`: `xs.last() += xs.last()`, `f(xs.last())` with `f(mut a)`, `let r = xs.last(); r += 1` | ok: the form follows syntax (written, `mut` param, `mut` receiver); the first is checked as `xs[i] += xs[j]` is; `r` is a read lend, so `r += 1` is the usual write-through-read error | none; one form per call, picked without types or bodies |

| A15 | `fn evens(xs: List<Str>) -> lends(xs) List<Str>`: a view of `xs` or a new list of pointers into it? | a view: a new container of borrowed items is inexpressible | none (design 4) |
| A16 | `var out = []; for x in xs: out.push(x)` over `List<Str>` | rejected at `push`: `x` is lent and `push` takes `var`; plain items copy | none: the fix is `x.clone()` or `xs.drain()` |
Open: A1 needs a grid row (mut arg x lent type argument); A2 needs a lowering design note
and an instance-count estimate. A12-A16 need grid rows (lending impl x `mut`/`var` source;
let-extended temporary; place pair x each context).
