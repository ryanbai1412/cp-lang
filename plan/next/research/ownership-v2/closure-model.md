# Closures: the model, its edge cases, and the corpus

Status: superseded for the recommendation by [closure-scoring.md](closure-scoring.md); the edge-case table holds. It works through the four-line model at the top of
[closures.md](closures.md), checks every edge case against the corpus (1,570 files) and std, and
finds two real programs the four lines reject. The fix is a simpler model (B below), which
needs Ryan's call.

## Model A: the four lines as agreed

1. A closure uses outer variables in place, as if its body were written inline at each call.
2. It can't outlive what it uses; a closure that reads a variable freezes it while it lives.
3. A closure that writes a variable can only be called or passed, never stored.
4. A closure that leaves a variable's scope at its last use moves the variable in; it is
   then owned and move-only.

## What the corpus does

These counts come from a source scan (`scratch/closures_scan.py`) and are approximate. Every
row that decides a verdict below was read by hand.

| Shape | Count | Notes |
|---|---|---|
| Lambdas | ~2,650 | ~1,030 capture nothing; ~480 read a `var` |
| Lambdas that write a capture | 2 real | `dmopc21c2p6`: `reset: () => bigs.clear()`, `apply: t => bigs.add(..)`, passed to one call with `ok`, which reads `bigs` (the ~40 the scan flags are match arms) |
| Named lambdas (`let f = x => ..`) | 40 | none write; 2 read a `var` that is written between calls (`cf2165c` `low`, `shoi16p1` `need`) |
| Nested fns that capture | ~1,090 | includes main-file fns that read globals |
| ... that write a capture | ~300 | DFS, memo tables, counters |
| ... whose owner uses the written variable between calls | ~220 | the C1 shape |
| ... recursive | ~130 | |
| ... recursive while iterating a capture they write | 0 | |
| Fns passed as values | ~74 | sort keys, `apply:`/`on_old:` callbacks, `read(gen:)` |
| Fns stored by a constructor | 47 | all capture-free or read-only ops (`Monoid(.., join)`, `Lift`, `Action`), except `cf868f` |
| Stored closures read live by design | 1 corpus, std | `SegTree.of(min, d => turn[d])` keeps the formula; the program writes `turn[i]`, then calls `refresh(i)` (`btoi19p3`, std's `of_and_refresh` test) |
| Stored closures that write | 1 | `cf868f` (gold): `Sweep(track(add: enter, remove: leave))`, where `enter`/`leave` write `pairs` and `inside`, and `cost()` reads `pairs` between moves |
| Returned closures, closures in containers, heaps with a closure comparator | 0 | heaps hold `(dist, v)` tuples |

## Edge cases under Model A

| # | Case | A says | Corpus |
|---|---|---|---|
| E1 | `let k` captured, read | copy, invisible | thousands |
| E2 | `var k` read, owner writes `k` between calls | live read; closure becomes local | `cf2165c`, `shoi16p1`: fine |
| E3 | Nested fn writes `cnt`; owner reads `cnt` between calls | per-call access: fine | ~220 |
| E4 | Recursion: `dfs` calls `dfs` while holding its access | inner call borrows from the outer one, like passing `mut` on | ~130: fine |
| E5 | Recursion inside `for w in order:` when `dfs` pushes to `order` | error: iterating `order` while a call writes it | 0; it's a real bug |
| E6 | `go(mut a, () => a[0] += 1)` | error at the call: two writers | 0 |
| E7 | Two closures share a written capture and go to one call | **error**: closures.md says write captures are exclusive for the whole call | **`dmopc21c2p6` rejected** (`reset`/`apply` write `bigs`, `ok` reads it) |
| E8 | A stored closure reads a `var`; the owner writes it, then tells the structure | **error**: the source is frozen | **`btoi19p3` and std's `SegTree.of` design rejected** |
| E9 | A stored closure writes state | **error** by line 3 | **`cf868f` rejected** |
| E10 | `Heap(by: v => dist[v])`, then `dist[3] = 0` (Dijkstra bug) | error, which catches the bug | 0 |
| E11 | `let g = f` for a plain or lent `f` | copy | 40 named lambdas |
| E12 | `let g = f` for an owned `f`, then `f(1)` | use after move | 0 |
| E13 | A closure uses `base` after building another closure that moves it | not a last use, so a lend; returning it errors with "clone `base`" | 0 |
| E14 | A closure captures the loop variable | per-iteration `let`, copied | common: fine |
| E15 | A method closure writes `self` (a `mut self` param) | same as any write capture | rare: fine |
| E16 | Main-file top-level fns read and write globals | they are nested fns of the file body | most nested-fn rows |
| E17 | A lambda nested in a lambda | the inner one's captures become the outer one's | common: fine |
| E18 | An owned closure writes its moved-in variable (Rust `FnMut`) | open; lean error | 0 |
| E19 | A callee passes closure `a` into closure `b`, and `b`'s body calls it while iterating a capture `a` writes | **unsound in A and B**: the callee can't see either closure's captures | 0; needs the rule below |

So Model A rejects three real programs (E7, E8, E9). The only bug it catches that B misses is
E10, which has 0 corpus instances.

## Why A is stricter than it needs to be

A closure captures whole variables, never elements. `v => dist[v]` holds a pointer to the
variable `dist`, and the variable outlives the closure, so it re-reads `dist[v]` at each call.
Nothing it holds can dangle when `dist` changes: the freeze in line 2 and the never-stored rule
in line 3 protect against persistent pointers that the closure doesn't have. What safety
needs is only:

- **Lifetime:** a closure doesn't outlive the variables it uses.
- **No overlap:** no call of the closure overlaps a conflicting borrow of those variables.

Both are checkable in the frame that owns the variables, as long as the closure (or anything
holding it) stays in that frame.

## Model B: proposed

1. **A closure uses outer variables in place**, as if its body were written inline at each call.
2. **It, and anything holding it, stays in the scope of those variables.** You can call, copy
   and pass it, and keep it in locals and structs, but not return it or store it anywhere that
   outlives them.
3. **Each call uses those variables right then.** Each use of a value holding it does too.
   That call or use must not overlap a conflicting borrow, e.g. `go(mut a, () => a[0] += 1)`.
4. **A closure that leaves a variable's scope at its last use takes the variable with it.**
   It is then owned and move-only.

What disappears: freezing, the "local" kind, and the read/write split. Writing only matters at
the moment of a call, where it is checked like any other write.

| Case | B says |
|---|---|
| E7 | fine: the callee runs one closure at a time, and each call takes access for itself |
| E8 | fine: `refresh` after writing `turn` is exactly the in-place reading |
| E9 | fine: `window` stays in the frame; each `window.move` counts as a write of `pairs` and `inside` |
| E10 | compiles; this is the bug B no longer catches |
| E1–E6, E11–E17 | unchanged |

**Checking B:**
- **A value holding a closure** carries the closure's variables as sources, the same per-value
  fact `keep.rs` already tracks for lends. A call whose kept parameter (a constructor field or
  a `var` param) receives a closure returns a result with those sources. This reads only the
  signature, so no marks are needed.
- **Each use of such a value** is an access of its sources at that statement: a read for a
  read param or receiver, a write for a `mut` one.
- **E19 rule:** inside a closure body, calling an opaque fn value (a fn-typed param) counts as a
  write of all of the closure's own captures. So `for x in bigs: a(x)` inside `b` is an error,
  and calling `a(x)` between statements is fine. Named fns need no such rule, because their
  callers already check a fn argument's captures against the other arguments.

**What B costs:**
- **E10 compiles.** It is the same silent bug C++ has. A lint can flag "a structure keeps a
  closure that reads `dist`, and `dist` is written while it lives, with no call on the
  structure between them". A warning doesn't change what compiles, so it fits decision 767.
- **No other loss.** All four uses in `closures.md` still work.

## Recommendation

Adopt B. It's one line shorter, it accepts the three real programs A rejects (one of them a
gold solution, plus a std API), and it costs a lint for a bug the corpus never writes.
Still open from both models: E18 (owned mutable state), where the lean is an error until a
program needs it.
