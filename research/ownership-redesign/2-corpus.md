# Ownership redesign, step 2: idiom corpus

Draft, 2026-11-30. Each idiom is labeled **accept** or **reject** from the requirements
(step 1), not from today's spec. "Spec" is what chapter 5 says today; "impl" is what
`cpl-next` on main did (measured once, before we moved to text only). The 306 cases in
`spec/conformance/core-05` are the second half of the corpus: they already carry labels.

## A. Must accept

| # | Idiom | Spec | Impl | Rules that decide it |
|---|---|---|---|---|
| A1.1 | `dp[i] = dp[i - 1] + dp[i - 2]` | accept | accept | R11 |
| A1.2 | `z[i, j] min= x[i, s] + y[s, j]` (Floyd, 2-D DP) | accept | ? | R11 |
| A2.1 | `swap(mut a[0], mut a[1])` (distinct literals) | accept | accept | R9 |
| A2.2 | `if i != j: swap(mut a[i], mut a[j])` | accept | ? | R9 facts |
| A2.3 | `a[0] += a[2]` | accept | accept | R11 |
| A2.4 | `a[1] min= a[0]` | accept | **reject E0602** | R11 |
| A2.5 | `swap(mut cols[j], mut empty)` (noip20p3) | accept | ? | R9 |
| A3.1 | nested `dfs` writing enclosing `low`, `seen`: `low[p] min= low[u]` | accept | **reject E0602** | R10, R11 |
| A3.2 | nested `dfs` recursion with captured `order.push(u)` | accept | ? | R10 |
| A4.1 | `idx.sort(by: i => key[i])` | accept | accept | R10 |
| A4.2 | `I.sort(by: i => iv[i].l)` (apio09p2) | accept | ? | R10 |
| A5.1 | `let w = a[1..3]; print(w.sum()); a[1] = 9` | accept | accept | R7 last use |
| A5.2 | `people[c..e].map(p => p.t).max()!` (ccc02s4) | accept | ? | R6, R12 |
| A5.3 | `for i in xs.keys: xs.push(xs[i])` | accept | ? | R12 |
| A6.1 | `for v in g[0]: dist[v] = dist[0] + 1` | accept | accept | R9 (different vars) |
| A6.2 | `for x in a: b.push(x * 2)` | accept | accept | R12 |
| A6.3 | `ds.pop_while(b => b >= m - i)` (aac4p6) | accept | ? | R10 |
| A7.1 | `Heap<List<Int>>` push and pop | accept | **reject in std.heap** | R05.5.3, std |
| A7.2 | `m[1].push(5)` on `Map<Int, List<Int>>` | accept | accept | R6.4 |
| A7.3 | `var moved = out[v].take()` (cco19p5) | accept | ? | R3 |
| A8.1 | `let p = mut m[k]; p += d; let gone = p == 0; if gone: m.remove(k)` | accept | **reject E0601** | R7 last use |
| A8.2 | `Counter.add` (same shape, in std) | accept | accept on main | R7 |
| A8.3 | `cnt[a[i]] += 1` | accept | ? | R11 |
| A9.1 | `P(xs, s)` from local parts, returned | accept | accept | R05.4.4, R5 |
| A9.2 | custom ctor storing an array param (decision 91) | accept | ? | R05.5.2 exception |
| A10.1 | multitest: fresh `seen` per test, shared `total` | accept | accept | R1 |
| A11.1 | top-level `var cnt`, `fn bump(): cnt += 1` | accept | accept | R10, §11 |
| A11.2 | `let part = a[l..r]; print(part.sum()); clobber()` | accept | ? | R10 |
| A12.1 | generic `rot<T: Copy>`: `let x = xs[0]; xs[0] = xs[1]; xs[1] = x` | accept | (needs `Copy`) | decision 755 |
| A12.2 | generic `rot<T>` with `xs.swap(0, 1)` at `List<List<Int>>` | accept | accept | R3 |
| A12.3 | generic `pop0<T>` via `swap` then `pop()!` | accept | accept | R5 |
| A12.4 | generic method `top(self) -> T = v[0] + v[0]`, then `v.push(t)` | accept | accept | **R05.5.3 says lent** |
| A12.5 | `fn adder(xs) -> (Int -> Int)`: `let base = xs.clone(); x => x + base[0]` | accept | **reject E0603** | **R05.10.2 rejects** |
| A12.6 | ctor `-> lends H` keeping a closure arg (std `Heap.new(by:)`) | accept | **reject E0603** | R05.6.1 |
| A12.7 | `Comb.choose(n, k)` result used, then `self` written | accept | reject in std | **R05.5.3 says lent** |
| A12.8 | `Dsu.find` path compression through read `self` | accept | ? | §10a `@cache` |
| A12.9 | lazy segtree: query pushes tags through read `self` | accept | ? | §10a |
| A12.10 | `fn counter() -> (() -> Int)` returning a closure over its own `var c` | **open** | reject | R05.10.2 |

## R. Must reject

| # | Idiom | Spec | Impl | Rule |
|---|---|---|---|---|
| R1.1 | `for x in a: a.push(x)` | reject | E0602 | R12 |
| R1.2 | `for c in a.chunks(k): a.push(..)` | reject | E0602 (wrong line) | R12 |
| R2.1 | `let r = rows[0]; rows.push([3]); print(r)` | reject | E0602 | R7 |
| R2.2 | `let w = a[0..2]; a[0] = 5; print(w.sum())` | reject | E0602 | R7 |
| R2.3 | `let x = mut xs[i]; xs.push(..)` | reject | E0601, wants E0602 | R05.8.4 |
| R3.1 | `swap(mut a[i], mut a[j])` with nothing known about `i`, `j` | reject | E0601 | R9 |
| R3.2 | `f(mut g[r], g[.., c])` (two projections of one grid) | reject | ? | R05.8.3 |
| R4.1 | `let ys = xs; print(xs)` | reject | E0608 | R2 |
| R4.2 | move inside a loop body, used next iteration | reject | E0608 (wrong line) | R2 |
| R5.1 | `fn same(xs: List<Int>) -> List<Int> = xs` | reject | E0603 | R5 |
| R5.2 | `best = r` with `r` a loop item | reject | ? | R8 |
| R5.3 | `fn keep(mut out: List<Str>, s: Str): out.push(s)` | reject | ? | R05.7.9 |
| R5.4 | a ctor keeping a closure arg without `lends` | reject | E0603 | R05.6.1 |
| R6.1 | `xs.sort(by: x => xs.len - x)` | reject | E0602 | R10 |
| R6.2 | `let part = a[l..r]; clobber(); print(part.sum())` | reject | ? | R10 |
| R6.3 | `for s in dfs(g, from: [s], seen: mut seen): seen[s] = true` | reject | ? | R05.9.1 |
| R6.4 | passing `mut a[l]` to a fn that writes captured `a` | reject | ? | R05.10.3 |

## Not yet covered (add before step 4 is final)

Persistent and shared-node structures (decision 519), `@bits`, `lends mut` block bodies with
write-back (`SegTree` repair), interactive I/O, generators returned from fns, `?mut` params.
