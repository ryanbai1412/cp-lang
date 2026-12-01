# Ownership v2: evidence (stage 2)

Source: the parked p1.7 tree (local branch `wip/p1.7-park`, 2026-12-01), which rewrote std and
tests to pass the current model (spec ch. 5 + decisions 755-761) under definition-time checking.
Every site is in `std-sites.tsv` (category, file:line, enclosing fn, line).

## What the current model cost std

Added to std (48 files): 138 `.clone()`, 107 `Clone` bounds, 67 `var` params, 13 swap/take
rewrites, 4 `Copy` bounds. Classified (heuristic by enclosing construct, then checked by hand):

| Count | Category | Typical site | Root cause |
|---|---|---|---|
| 53 | loop item kept | `for a in g.out(u): back[v] = Some((from: u, via: a.clone()))`; `min/max`: `best = Some(x.clone())`; `partition`, `unzip`, `deduped` | loop items are lent for one iteration (R05.9.2), even when the generator computes them or the walked value is owned |
| 49 | `var` param on a method | `push(mut self, var x: T)`, `set(mut self, var k: K, var v: V)` | storing a param needs ownership; the old checker inferred it from the body |
| 47 | read param kept or returned | `extend(mut self, xs: List<T>)`: `for x in xs: self.push(x.clone())`; `first`, `find`, `collect` returning an item | no way to take a whole collection by value and move its elements; results out of read params must copy |
| 11 | `var` param in a trait impl | `MemoTable.set` impls | trait signature fixes modes; impls can't take ownership |
| 6 | element moved out of `mut self` | `pop`, `pop_front`, `erase_at` | no move-out-of-place operation in the model; `pop` returning a `T` was read as lending `self` (758 applied to `mut` params) |
| 6 | trait impl fixed param mode | `impl Add for W<T>`: `W(a.v.clone())` | trait methods take read params; a heap impl can't consume its operand |
| 5 | seed/identity copied | `var acc = m.id.clone()` | a field read out of a read param is a lend |

Side effect: every `.clone()` on a type parameter instantiates a `clone` per element type, so
plain-`T` instances grew (`std-heap` 88 -> 105 instances; most `std-seq` rows +1 to +5 fns).

## What it cost user code (tests and conformance cases changed to pass)

`T: Clone` + `.clone()` in 9 cases, `var` params in 7, `T: Copy` in 2; mostly `MemoTable` impls
and generic helpers that keep a loop item.

## Corpus baseline (user code as written today)

1,488 `.cp` files (58k lines) under `corpus/`: 44 `.clone()`, 6 `var` params, 3,582 `for` loops,
0 `-> lends`. Contest code almost never clones or annotates; the cost above lands on library and
generic code. Any v2 design must keep corpus code this clean.

## Checker failures the model caused (not implementation bugs)

- 28 `std.seq` wrong rejects: a loop item stored past its iteration (`best = Some(x)`).
- `a_own_22`: `heads<T: Clone>(xs) -> List<T>` lends `xs` at `List<Str>` though the body clones:
  the signature can't say "fresh".
- `n_memo_*`: `MemoTable.set(k, v)` impls store their read params.
- `a_esc_03`, `t21`: a closure yielded or passed as a fn value escapes its captures (fn values
  are "plain" yet carry lends).
- Mutable `last` needs a special case: no general `-> mut T` on a method returning a place
  other than `lends mut` with one-expression bodies.
- Soundness hole found: `b[0] = x` (index assignment lowers to a `lends mut` region) stored a
  borrowed `x` into a longer-lived `b` unchecked.

## Implementation-level problems (independent of the model)

- One 1,800-line walk ran in two modes (generic and per instance); fixes for one missed the other.
- Implicit invariants across several state sets (borrowed, pending, held, sums).
- Nested-fn closures crash the interpreter (6 cases).
