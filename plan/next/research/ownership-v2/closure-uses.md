# Closures: what people want to do with them

> Superseded as the inventory by [closure-enumeration.md](closure-enumeration.md).

Status: 2026-12-01. This is step 1 of the closure design: the uses a good design must serve,
listed before any model is chosen. Models are scored against this list afterwards
([closure-model.md](closure-model.md) was written before it and gets redone).

Each use gives the code it should look like, where it comes from (a corpus file, std, or a
contest technique the corpus doesn't have yet), and tags for what it asks of the language:

- **lives:** where the closure ends up: `call` (passed down), `scope` (kept in a value in the
  same scope), `out` (returned or stored past its variables), or `list` (kept in a container)
- **writes:** the closure writes a captured variable
- **shared:** several closures in one call or value use the same variable, and at least one of
  them writes it
- **between:** the owner reads or writes a captured variable while the closure is still alive
- **owns:** the closure needs a heap value of its own
- **error:** the program must be rejected

## A. Passed down, read only

1. **Sort indices by a derived key.** `idx.sort(by: i => (a[i], -b[i]))`. Corpus, everywhere.
   lives: call.
2. **Binary search on the answer with a helper.** `(lo..hi).first_true(m => feasible(m, k))`,
   where `feasible` builds scratch arrays. `cpc21c1p5`. lives: call.
3. **Greedy argmax over state the loop changes.**
   `let low = i => if raised.bit(i): 0 else: top[i] & mask`, then
   `argmax(by: low)`, then `raised |= ..`, in a loop. `cf2165c`. lives: scope, between.
4. **Nested lambdas.** `xs.map(x => ys.count(y => y < x))`. Common. lives: call.
5. **Capturing the loop variable.** `for k in 1..=K: cnt[k] = xs.count(x => x % k == 0)`.
   Common. lives: call.
6. **Implicit graph.** `reachable(v => ahead[v], [start])`, or a BFS over a grid with a
   neighbour fn. `noi21p3`. lives: call.

## B. Passed down, writing

7. **DFS that writes outer state.** A nested `dfs` writes `seen` and `order`, and the owner
   reads `order` between calls. About 220 corpus files. lives: call, writes, between.
8. **Memoized recursion.** A nested fn fills `memo` and recurses. `n24_memo_table`.
   lives: call, writes.
9. **Recursive descent parser.** `expr`, `term` and `factor` are mutually recursive and advance
   a shared cursor `pos`. A contest technique. lives: call, writes, shared.
10. **Traversal with an early-exit flag.**
    `for_each_subset(mask, s => if good(s): found = true)`. Common. lives: call, writes.
11. **Euler tour with enter/exit hooks.**
    `tree.walk(root, enter: v => { tin[v] = t; t += 1 }, exit: v => tout[v] = t)`.
    A std API we'd want. lives: call, writes, shared.
12. **Mo's algorithm.** `mo(qs, add: i => s += a[i], remove: i => s -= a[i], answer: _ => s)`.
    std's own doc example. lives: call, writes, shared.
13. **Parallel binary search.** `parallel_bsearch(.., reset: () => bigs.clear(),
    apply: t => bigs.add(..), ok: j => is_big(..))`. `dmopc21c2p6`. lives: call, writes, shared.
14. **Offline dynamic connectivity.** `offline_over(.., mark: () => (a.mark(), ab.mark()),
    apply: add, undo: m => .., answer: _ => a.components - ab.components)`, with four closures
    over two DSUs. `cf2069f`. lives: call, writes, shared.
15. **Interactive grader callback.** `find_location(n, at, get_distance)`, where
    `get_distance` counts `asked += 1`. `ioi14p1`. lives: call, writes.
16. **Random generator callback.** `read(gen: random_tree)`, where the generator advances the
    rng. `joi16fp2`, `noi21p1`. lives: call, writes.
17. **Conflicts that must be errors.** `go(mut a, () => a[0] += 1)`, and a `dfs` that
    pushes to `order` while its caller loops over `order`. lives: call, error.

## C. Kept in a value in the same scope

18. **Segment tree with a capture-free op.** `SegTree(Monoid(Run(0, 0, 0), join))`.
    `cco23p6`. lives: scope.
19. **Op over a plain constant.** `Monoid(id, (x, y) => mul(x, y, md))`. Common. lives: scope.
20. **RMQ ordered by a fixed array.** `LinearRmq(before: (i, j) => h[i] < h[j])`, where `h` is
    a `let`. std shape. lives: scope.
21. **Live formula.** `var st = SegTree.of(min, d => turn[d])`, then
    `turn[i] = ..; st.refresh(i)`. `btoi19p3` and std's `of_and_refresh` test.
    lives: scope, between.
22. **DSU with a per-set aggregate.** `DsuOf<Node, Int>(v => if v.ord < n: 1 else: 0, +)`.
    `wtf26a`. lives: scope.
23. **Sliding-window sweep over custom state.**
    ```python
    var inside: [Value]Int = 0
    var pairs = 0
    var w = Sweep(track(add: x => { pairs += inside[a[x]]; inside[a[x]] += 1 },
                        remove: x => { inside[a[x]] -= 1; pairs -= inside[a[x]] }))
    fn cost(r: Range<Pos>) -> Int:
        w.move(to: r)
        pairs
    ```
    `cf868f` (gold), with the nice API. lives: scope, writes, shared, between.
24. **The same sweep with explicit state.**
    `var w = Sweep(track(Pairs(inside, 0), add: (mut s, x) => s.add(a[x]), ..))`, then
    `cost(r) = { w.move(to: r); w.state.pairs }`. The current std form. lives: scope.
25. **Undoable tracker.** `undoing(ParityDsu(), add: (mut d, e) => d.unite(e.u, e.v))`.
    `btoi20p3`. lives: scope.
26. **Two pointers with a tracker.** `longest(xs, track(add: .., remove: ..),
    ok: () => distinct <= k)`. Contest technique. lives: call, writes, shared.
27. **D&C DP over a sweep.** `dc_opt(layers, cost: (j, i) => cost(j..i))`, where `cost` moves
    the sweep from 23. `cf868f`. lives: call, writes.
28. **Heap ordered by a key array.** `Heap(by: v => key[v])` with `key` a `let` is fine;
    `Heap(by: v => dist[v])` followed by `dist[v] = d` is Dijkstra written wrong.
    0 corpus instances. lives: scope, between (the bug).
29. **Method sorting one field by another.** `self.order.sort(by: i => self.key[i])`: the sort
    writes `self.order` while the lambda reads `self.key`. Contest structs. lives: call.
30. **Lazy segment tree action.** `Action(id: None, compose: then, apply: set_slowest)`.
    `ccc02s4hard`. lives: scope.

## D. Returned or stored past its variables

31. **Hash fn over plain parameters.** `fn hasher(base: Int, md: Int) -> (Str -> Int)`.
    Contest technique. lives: out.
32. **Lookup built inside a helper.** `fn rank_of(xs: List<Int>) -> (Int -> Int)` sorts and
    dedupes a copy, then returns `v => sorted.index_of(v)`. Contest technique.
    lives: out, owns.
33. **Composition.** `fn compose<A, B, C>(f: A -> B, g: B -> C) -> (A -> C) = x => g(f(x))`.
    Library. lives: out.
34. **Comparator factory.** `fn by_key<T, K: Ord>(f: T -> K) -> ((T, T) -> Bool)`. std shape.
    lives: out.
35. **Helper returning a built structure.**
    `fn tree_over(a: List<Int>) -> SegTree<..> = SegTree.of(min, i => a[i])`, with `a` moved
    in. Contest technique. lives: out, owns.

## E. Containers and owned state

36. **Undo log of closures.** `undo.push(() => a[i] = old)`, and later
    `while undo.len > m: undo.pop()!()`. Rollback technique; std does it today with the
    `Undo` trait. lives: list, writes, shared.
37. **Deferred events.** `events.push((t, () => fire(v)))` in a simulation. Not in the corpus.
    lives: list, writes.
38. **Table of operators.** `let ops = [(a, b) => a + b, (a, b) => a * b, (a, b) => a - b]`,
    indexed by query type. Expression problems. lives: list.
39. **Memoizing wrapper.** `fn memo(f: Int -> Int) -> (Int -> Int)`, which owns and fills a
    cache. Library. lives: out, writes, owns.
40. **Counter or generator closure.** `fn counter() -> (() -> Int)`, which owns `var n`.
    Library. lives: out, writes, owns.

## What the list asks for

| Need | Uses | In the corpus |
|---|---|---|
| Passed down, read only | 1, 2, 4, 5, 6, 29 | most lambdas |
| Writes outer state from a passed-down closure | 7–16, 26, 27 | ~300 nested fns |
| Several closures share written state in one call | 9, 11–14, 26 | std `mo`, `parallel_bsearch`, `offline_over` |
| Kept in a same-scope value while the owner keeps using its variables | 3, 21, 23 | `cf2165c`, `btoi19p3`, `cf868f` |
| Kept in a same-scope value, and writing | 23, 36 | `cf868f` |
| Returned or outliving its variables | 31–35, 39, 40 | 0 |
| In a container | 36–38 | 0 |
| Owned state that it mutates | 39, 40 | 0 |
| Errors at a conflicting call or loop | 17, 28 (bug, not an unsoundness) | 0 |

Next: derive requirements from this list, then score each candidate model (A, B, Rust-style
`Fn`/`FnMut`/`FnOnce`, Swift-style escaping) against all 40 uses.
