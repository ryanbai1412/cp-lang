# Closure ownership: four proposals

Status: drafts for discussion, 2026-12-01. No proposal is chosen. Each one is scored against every
use and error case in [closure-enumeration.md](closure-enumeration.md). This supersedes the
scoring in [closure-scoring.md](closure-scoring.md).

## The principles

1. **Simple:** the whole model fits in one or two sentences. There are no closure kinds to learn
   and nothing to annotate, and you can tell what a closure does from the code in front of you.
2. **It just works:** natural code compiles and does what it looks like it does. You only get an
   error when there's a real bug, and the error tells you how to fix it.
3. **No surprises:** nothing happens that you can't see. No silent snapshots, no hidden copies or
   allocations, no run-time cost.

When they conflict, simple wins: if supporting a rare pattern would make the model harder to
explain, that pattern needs a bit of extra code instead.

**Ruled out before drafting:**
- **Swift-style boxing:** escaping closures share their variables through reference-counted
  boxes. That's a run-time cost you can't see, so it breaks 3.
- **Rust's `Fn`/`FnMut`/`FnOnce`:** three closure kinds plus `move` and capture modes break 1.
  Rust also rejects the shared-state uses (P6, C6) and the owner using a variable between calls,
  which breaks 2.
- **Snapshot by default:** C++ `[=]` and Python's late binding are the source of the stale-value
  bug (E9), which breaks 3.

## What all four share

These follow from the principles whichever proposal we pick:

- **No snapshots:** a `let` capture can be copied, since nobody can tell the difference. A `var`
  is always read in place.
- **Field-precise captures:** `self.order.sort(by: i => self.key[i])` captures only `self.key`
  (P13).
- **Calling a closure is a call:** its captured variables act as extra arguments. Conflicts are
  checked like any call's, so `xs.each(x => xs.push(x))` is an error (E1), and so are E2, E3 and
  E8. E8 needs no special rule: the outer closure's call conflicts with the inner closure
  passed to it.
- **Passing a closure:** the callee may call it at any point during the call, so it can't also
  get a conflicting borrow. Closures passed to the same call don't conflict with each other: the
  callee can only reach their variables by calling them, one at a time.
- **Kept closures:** a callee that keeps a closure says so in its signature with the existing
  `lends`: `fn filter(self, p: T -> Bool) -> lends(self, p) Filtered<..>`. No new syntax.
- **No `Clone` on fn values:** closures that hold no heap data copy implicitly. A struct holding
  one (a `SegTree` with its op) clones normally (K14).
- **Effectful lazy views:** `(0..n).map(_ => read())` compiles, and a lint warns when such a
  view is read twice (K13, E11).
- **Not supported in any proposal:**
  - **`return` from inside a callback (P15):** use `all`, `find` or a flag.
  - **Recursive lambdas (P17):** use a nested `fn`.
  - **One lambda used at two types (P18):** use a generic nested `fn`.
  - **Closures that move a capture out (P23, C5):** they could only run once, and no signature
    says "called at most once". Restructure, or clone.

The proposals differ on two questions:
- Does a closure that's kept alive lock the variables it uses?
- How does a closure outlive its variables?

## Proposal A: in place, and escaping takes the variable

> A closure uses outer variables in place, as if its body were written at each call. It can't
> outlive them, unless it leaves their scope at their last use, in which case it takes them.

The precise form:
1. A closure uses outer variables in place: reads see the current value, writes change the
   variable.
2. A closure, and anything holding it, stays within those variables' scope.
3. Each call, and each use of something holding the closure, uses those variables at that
   moment. Between uses the owner can do anything with them.
4. A closure that leaves a variable's scope at that variable's last use takes the variable (a
   move). It then owns it and can only be moved. If it writes what it owns, it must be in a `var`
   to be called, like a struct with a `mut` method.

The mental shortcut is "a closure holds variables, not values: it reads them again on every
call". So nothing it holds can dangle or go stale, and there's no reason to lock them.

```
var turn = [D] d => 0
var st = SegTree<D, Int>.of(min, d => turn[d])   # st holds a closure using turn
turn[d] = 5                                       # ok: no use of st is running
st.refresh(d)                                     # uses turn now

var pairs = 0
var sw = Sweep(track(add: enter, remove: leave))  # enter and leave write pairs
sw.move_to(r)
print(pairs)                                      # ok: between uses

fn rank_of(xs: List<Int>) -> (Int -> Int):
    let s = xs.sorted()
    x => s.lower_bound(x)                         # last use of s: the closure takes it
```

**Costs:**
- `Heap(by: v => dist[v])` followed by writing `dist` compiles, and so does an ordered set keyed
  by data that changes (K8, E10). A lint catches both.
- Whether a closure owns `s` depends on whether `s` is used later. Adding a later use turns
  rule 4 into an error, "closure outlives `s`", whose fix is to clone `s` or move that use
  earlier.
- Closures don't lock their variables, but borrowed values (`let x = xs[0]`) still do. The
  difference is explained by "variables, not values".

## Proposal B: in place, and escaping is written `move`

Same as A, except that rule 4 is explicit:

> 4. `move x => ...` takes everything it uses at creation: it copies plain values and moves
>    owned ones. It owns them, can go anywhere, and moves as a whole.

```
fn rank_of(xs: List<Int>) -> (Int -> Int):
    let s = xs.sorted()
    move x => s.lower_bound(x)
```

Without `move`, the error on `rank_of` says "this closure outlives `s`; write `move` to give it
`s`".

**Compared with A:**
- **Better:** ownership is visible where the closure is written, and adding a later use of `s`
  can't change what the closure means. `move` also gives an explicit snapshot when you want one.
- **Worse:** one more thing to learn, a keyword at each escaping closure, and `move` takes every
  capture. A closure that should own `s` but write the caller's `out` can't be written; use a
  struct.

## Proposal C: closures never outlive their variables

Rules 1–3 of A, and no rule 4:

> A closure uses outer variables in place, as if its body were written at each call, and it can't
> outlive them.

Returning a closure or keeping one past its variables needs a small struct with a method:

```
struct RankOf(s: List<Int>)
impl RankOf: fn call(self, x: Int) -> Int = self.s.lower_bound(x)
```

**Compared with A:**
- **Better:** the shortest model, one sentence, and every closure is cheap to copy.
- **Worse:** returned closures, factories, combinators and closure-owned counters (R1–R4, C4) all
  become structs. The corpus has none of these and std has no factory, but they're the textbook
  closure uses, and someone coming from C++ or Python will try them.

## Proposal D: a kept closure locks what it uses

This is the earlier four-line model:

> A closure borrows what it uses for as long as it lives. While it's alive, what it reads can't
> change. A closure that writes can only be called or passed, never kept.

Rule 4 of A carries over. A closure passed to one call lives only during that call, so passed-down
uses work exactly as in A.

**Compared with A:**
- **Better:** the Dijkstra heap bug and the corrupt ordered set are errors (K8, E10), and kept
  closures behave like ordinary borrows.
- **Worse:**
  - the live segment-tree formula (`turn[d] = 5` while `st` holds `d => turn[d]`);
  - the sweep/tracker with writing callbacks;
  - Mo's and annealing closures sharing one written variable;
  - a generator holding `prune` while the loop writes `blocked`;
  - undo logs and deferred events.

  These all fail, and the fixes are restructures: pass state explicitly, or recompute.

## Scoring

✓ works as written · ~ needs a small change (one word, or a nested `fn`) · ✗ needs restructuring
(a struct, or explicit state) · **err** rejected, which is the right answer · lint compiles with a
warning.

| Use | A | B | C | D |
|---|---|---|---|---|
| P1–P14, P16, P19–P22, P24 (passed down) | ✓ | ✓ | ✓ | ✓ except P6 ✗ |
| P15, P17, P18, P23 | same in all (see above) | | | |
| K1–K4, K7, K9–K12, K14 | ✓ | ✓ | ✓ | ✓ |
| K5 live segment-tree formula | ✓ | ✓ | ✓ | ✗ |
| K6 sweep/tracker writing shared state | ✓ | ✓ | ✓ | ✗ |
| K8 heap comparator over changing `dist` | lint | lint | lint | **err** |
| K13 lazy view whose closure writes | ✓ + lint | ✓ + lint | ✓ + lint | ✗ |
| G1 generic struct keeps an opaque fn | ✓ | ✓ | ✓ | ✓ |
| G2 generator holds `prune` while loop writes | ✓ | ✓ | ✓ | ✗ |
| R1–R4 returned, factory, combinator, returned struct | ✓ | ~ (`move`) | ✗ | ✓ |
| R5–R7 | ✓ | ✓ | ✓ | ✓ |
| R8 closure escapes a lambda into a view | ✓ | ✓ | ✓ when it captures plain values | ✓ |
| C1, C2 undo log, deferred events (same scope) | ✓ | ✓ | ✓ | ✗ |
| C3, C7, C8 | ✓ | ✓ | ✓ | ✓ |
| C4 closure owning a counter | ✓ | ~ (`move`) | ✗ | ✗ |
| C5 | same in all | | | |
| C6 shared RNG across closures | ✓ | ✓ | ✓ | ✗ |
| E1–E9 | **err** | **err** | **err** | **err** |
| E10 ordered set over changing keys | lint | lint | lint | **err** |
| E11 effectful view read twice | lint | lint | lint | lint |

**Totals over the 55 uses (K8 counts as an error case, not a use):**

| | A | B | C | D |
|---|---|---|---|---|
| ✓ as written | 50 | 45 | 45 | 41 |
| ~ small change | 4 | 9 | 4 | 4 |
| ✗ restructure | 1 | 1 | 6 | 10 |
| Errors caught (of 12, E1–E11 plus K8) | 9 + 3 lints | 9 + 3 lints | 9 + 3 lints | 11 + 1 lint |
| Lines in the model | 4 | 4 | 3 | 4 |

The shared non-✓ rows are counted in every column: P15 is ✗; P17, P18 and P23 are ~; C5 is ~.

**Against the principles:**

| | Simple | Just works | No surprises |
|---|---|---|---|
| A | one idea ("variables, not values") plus the move rule | best: every corpus shape and every textbook escape | the move at last use is inferred |
| B | the same plus a keyword | escapes need `move`; the error says so | best: ownership is written down |
| C | simplest | textbook escapes need a struct | no inference at all |
| D | locking is familiar from borrows | breaks K5, K6, G2 and shared state, which real programs use | catches the heap bug |

## Where I lean

A or B, and they differ only in how a closure escapes. Both keep the core idea, "a closure uses
its variables in place, and they're re-read every call", which makes every shape the corpus uses
work without annotations and is checked locally.

- **A** if you count the inferred move as harmless. An escape is the end of the variable's use
  anyway, and a later use gets a clear error.
- **B** if you count it as a surprise. One keyword makes ownership visible.

My slight preference is A. Escaping closures are rare (none in the corpus), and when one
happens, the variable is almost always dead afterwards, so the inference matches what you meant.
C is the fallback if we want the smallest possible model, and D is here mainly to show what
locking costs.
