# RFC 0005: Found elements remember where they were

| | |
|---|---|
| Owner | stdlib (sequences) |
| Status | Draft |
| Ryan to review | yes |
| Changes | `handbook/language/sequences.md`, `spec/core/07-sequences.md`, `spec/lib/sequence-patterns.md`, `std/seq.cp`, `std/strings.cp`, `std/map.cp` |

## Summary

Today every operation that finds an element has to decide, once and for
everyone, whether it answers with the **value** or the **key**. The
library decided differently each time, so the contestant has to remember
which is which, and changing their mind ("I need the index too") means
rewriting the call.

Proposal: an operation that finds one element of a keyed sequence answers
with a **found element**, `Found<K, T>`. It reads as the value, and
`.idx` gives the key in the source. Nothing to choose at the call site;
the index is one suffix away.

```cp
let a = [5, 9, 2, 9]
a.max()!            // 9            reads as the value
a.max()!.idx        // 1            where it was
a.find(x => x < 5)!.idx         // 2
a.filter(x => x > 4).max()!.idx // 1: still a key of a, through the filter
a[3..].max()!.idx               // 3: still a key of a, through the slice
```

`argmax`, `argmin`, the `a.keys.find(i => a[i] ...)` idiom and the
value-vs-key split in the sorted lookups all go away.

## The problem

Same question ("find an element"), five answers:

| Call | Answers | Why |
|---|---|---|
| `a.max()`, `a.min()`, `a.find(p)`, `a.rfind(p)`, `a.first`, `a.last` | value `?T` | fold |
| `a.argmax()`, `a.argmin()` | key `?K` | twin name |
| `a.keys.find(i => p(a[i]))` | key `?K` | idiom, repeats `a` |
| `a.first_ge(x)` on a list; on a `Set`; on a `Map` | key `?K`; value `?T`; pair `?(K, V)` | three receivers, three shapes |
| `s.search(c)`, `find_all`, `prev_smaller`, `record_highs` | key | "positions" by nature |

Corpus counts (`corpus/`, `examples/`, conformance): `.find(` 259,
`.argmax(`/`.argmin(` 68, `.keys.find/filter/max/min/count(` 17. The
common shape in ports is `a[a.argmax(by: f)!]`: the contestant wanted both,
and paid for it twice.

Three costs, each against a goal in `principles.md`:

1. **Express and revise.** "Find the best, then also print its index" is a
   rewrite from `max` to `argmax` plus `a[...]` at every use of the value.
2. **Coherent stdlib.** One idea, several names (`max`/`argmax`) and
   several shapes (`first_ge` per receiver). Not guessable from
   neighbours.
3. **Hard to get wrong.** `keys.find(i => a[i] ...)` names `a` twice; on a
   slice or filter the contestant writes `w.keys.find(i => w[i])` and must
   remember which views are `Indexed` (filter is not).

## The model

One sentence: **an element found in a keyed sequence remembers where it
was.**

```mermaid
flowchart LR
  S["keyed source a: [K]T<br/>(array, List, Str, Map, slice, filter, rev)"] --> Op["max / min / find / rfind / first / last / nth / first_ge ..."]
  Op --> F["Found&lt;K, T&gt;"]
  F -->|"reads as"| V["T (the value)"]
  F -->|".idx"| K["K (key in the source)"]
  G["walk-only source (generator)"] --> Op2["same ops"] --> V2["T (no key to remember)"]
```

- `Found<K, T>` is a std struct `(idx: K, val: T)`. It is plain when `T`
  is plain, and a lent value of the source otherwise (the rules of
  `a[i]`), so `ps.max(by: .w)!` does not copy a `List`.
- **Reads as the value.** Where a `T` is expected, a `Found<K, T>` gives
  its `val`, by the same rule that lets a `Slice<S>` read as an `S`
  (R07.4.17). Arithmetic, comparison, printing, field access and method
  calls all see `T`. `let m = a.max()!` keeps the `Found`; `let m: Int =
  ...` keeps the value.
- **`.idx`** is the key in the *source the chain started from*, because
  views keep keys (decision 143). `.val` names the value explicitly.
- **Keyless sources answer `T`.** A generator has no keys, so `gen().max()`
  is `?T` exactly as today; `gen().keyed().max()!.idx` is the walk number.
- **Many results are many `Found`s.** `a.items` yields `Found<K, T>`
  (still destructures as `(i, x)`), so `a.items.sorted(by: .val).map(.idx)`
  is argsort and `a.min_k(3)` gives three `Found`s.
- **A found element in an `Indexed` source is a place**: `a.min()! += 1`
  writes `a[k]` (today `vals[vals.argmin()!] += 1`). Only through a `var`
  source, like any place.

What stays a key: operations whose answer is a *place, not an element*:
`s.search(pat)` (a substring has no single value), `r.first_true(ok)`
(the range's element is the key), `bsearch` (a cut), `prev_smaller` (a
table of keys). Rule of thumb: if the answer could be "the gap before
element 3", it is a cut or key; if it is "element 3", it is a `Found`.

## Options

**A. Keep values by default, fix the names.** Keep `argmax`/`argmin`, add
`find_key`/`rfind_key`, make `first_ge` answer keys everywhere.
Familiar (NumPy, Rust `position`). Still two names per idea, and revision
still rewrites the call.

**B. `.items` prefix, no new rule.** Values by default; put `.items` in
front to get `Found`s: `a.items.max(by: .val)!.idx`. Zero implicit
reads, one mechanism, deletes `argmax`. Cost: every positional query
grows `.items` and `by: .val`; revision still edits the call.

**C. Found elements (recommended).** As in the model. One rule to learn
("found elements read as their value"), shortest spelling for both
needs, and revision is appending `.idx`. Cost: an implicit read, which
needs care (below).

| | A | B | C |
|---|---|---|---|
| Names to learn for value + key | 2 per op | 1 + `.items` | 1 |
| "Need the index too" edit | rewrite call | rewrite call | append `.idx` |
| New language rule | none | none | "reads as" (precedent: slices) |
| Argmax on a filtered slice | `w.argmax()!` | `w.items.max(by: .val)!.idx` | `w.max()!.idx` |
| Hidden cost | none | none | none: key is already in the loop |

## Why C is safe

- **Nothing secret, costs visible.** The fold already tracks the key to
  stay \(O(n)\) on `Keyed`; returning it is free. On plain `T` the struct
  is two registers; codegen drops `idx` when unused.
- **No implicit conversion between index spaces** (decision 2.8 stands):
  `Found<K, T>` reads only as `T`, never as `K`. `a[a.max()!]` is a type
  error unless `T` is `K`, and its fix names `.idx`.
- **Name clash.** If `T` has its own field `idx` or `val`, the `Found`'s
  member wins and lint L06xx suggests `.val.idx`. (Alternative spellings
  if this bites: `.at`, `.key`; `.idx` matches decisions.md usage.)
- **Optionality unchanged.** Empty input is still `None`, so the result is
  `?Found<K, T>` and `!`/`??`/`else` work as today. No sentinels.

## Pseudodiff (std)

```diff
 trait Seq<T>:
-    fn max<K: Ord>(self, by: T -> K = x => x, ties: Ties = Ties.First) -> ?T
+    fn max<K: Ord>(self, by: T -> K = x => x, ties: Ties = Ties.First) -> ?Self.Hit
     // Self.Hit = T for walk-only; Found<D, T> for Keyed<D, T>
 trait Keyed<D, T>: Seq<T>:
-    fn items(self) -> yields (D, T)
+    fn items(self) -> yields Found<D, T>   // destructures as (i, x)
+    type Hit = Found<D, T>
+struct Found<K, T>:
+    idx: K
+    val: T
+    @reads_as fn read(self) -> T = self.val   // the slice mechanism, made public
-pub fn argmax(...) -> ?D        // cpl fix: a.argmax(by: f) -> a.max(by: f).map(.idx)
-pub fn argmin(...) -> ?D
 pub fn first_ge(self: S, target: J, by: T -> J) -> ?Found<K, T>   // was ?K; Set/Map the same
```

`@reads_as` must be a public std mechanism, not a checker special case
(no privileged std): a user type gets it the same way.

## Migration

`cpl fix` rewrites `a.argmax(args)` to `a.max(args).map(.idx)` and
`a.keys.find(i => p(a[i]))` to `a.find(p).map(.idx)`; `a[a.argmax()!]`
becomes `a.max()!`. `first_ge` callers that used the key append `.idx`
(type errors point at each one).

## Open questions

1. `.idx` vs `.at` vs `.key` for the key member. Recommend `.idx`.
2. Should `Found` in an `Indexed` source be a writable place
   (`a.min()! += 1`)? Recommend yes; it is the same lend as `a[k]`.
3. Ryan's message mentioned something optional "like name" not mattering;
   read here as `None`. This RFC keeps `?` results (no sentinels); say if
   you meant labels/names instead.

# Reference: journeys

Each journey with today's spelling and the proposed one. `a: [K]T` or
`List<T>`, `w` a slice, `g` a generator. `=` means unchanged.

## Extremes

1. Max value: `a.max()!` = 
2. Index of max: `a.argmax()!` -> `a.max()!.idx`
3. Value and index: `let i = a.argmax()!; a[i]` -> `let m = a.max()!` (`m`, `m.idx`)
4. Last index of max: `a.argmax(ties: Ties.Last)!` -> `a.max(ties: Ties.Last)!.idx`
5. Argmax by key: `a.argmax(by: f)!` -> `a.max(by: f)!.idx`
6. Argmax in a slice, as source index: `a[l..r].argmax()!` -> `a[l..r].max()!.idx`
7. Argmax among elements passing `p`: `a.filter(p).argmax()!` -> `a.filter(p).max()!.idx`
8. Argmax over a domain by a fn: `V.argmax(by: f)!` -> `V.max(by: f)!` (the element is the key) =
9. Best record by field, then its field: `ps[ps.argmax(by: .w)!].to` -> `ps.max(by: .w)!.to`
10. Increment the min: `vals[vals.argmin()!] += 1` -> `vals.min()! += 1`
11. k smallest with indices: none -> `a.min_k(k)` (each `.idx`)
12. Argmax of a generator: n/a -> `g.keyed().max()!.idx` (walk number)
13. Max of map values with its key: `m.items.max(by: .1)!.0` -> `m.max()!.idx`
14. Second max: `a.max_k(2)` = (each `.idx`)
15. Argmax of a 2D grid: `Cell.argmax(by: c => g[c])!` -> `g.max()!.idx` (a `Cell`)

## Linear search

16. First value with `p`: `a.find(p)` =
17. First index with `p`: `a.keys.find(i => p(a[i]))` -> `a.find(p)!.idx`
18. Last index with `p`: `a.keys.rev.find(...)` -> `a.rfind(p)!.idx`
19. First index after `i` with `p`: `a[i.next!..].keys.find(...)` -> `a[i.next!..].find(p)!.idx`
20. Index of value `x`: `a.keys.find(i => a[i] == x)` -> `a.find(x ==)!.idx` (or `a.find(y => y == x)`)
21. All indices with `p`: `a.keys.filter(i => p(a[i]))` -> `a.filter(p).items.map(.idx)`
22. Count with `p`: `a.count(p)` =
23. Any / all: `a.any(p)`, `a.all(p)` =
24. Does `x` occur: `x in a` / `a.contains(x)` =
25. First index where neighbours differ: `a.adjacent...` -> `a.items.adjacent.find(((p, q)) => p != q)!.1.idx`
26. Find in a row of a grid, column index: `g[r].keys.find(...)` -> `g[r].find(p)!.idx`
27. First vertex with property: `V.find(p)` = (key is the element)
28. Find in a `Map` by value: `m.items.find(kv => p(kv.1))!.0` -> `m.find(p)!.idx`
29. Find from the right in a slice: `w.rfind(p)` = , `.idx` for where
30. Find on a generator: `g.find(p)` = (value only)

## Sorted lookup

31. Lower bound index: `a.first_ge(x)!` -> `a.first_ge(x)!.idx`
32. Lower bound value: `a[a.first_ge(x)!]` -> `a.first_ge(x)!`
33. Upper bound: `a.first_gt(x)` -> same, `.idx` for index
34. Predecessor value: `a[a.last_lt(x)!]` -> `a.last_lt(x)!`
35. Set successor: `s.first_ge(x)!` = (Set key = value; `.idx` is the value)
36. Map floor entry: `m.last_le(k)!` pair -> `Found` (`.idx` key, value reads)
37. Count `<= x` in sorted: `a.count_in(..=x)` =
38. Equal range: `a.equal_range(x)` = (a range of keys)
39. Lower bound in a slice, source index: `a[l..].first_ge(x)` -> `.idx` is `a`'s key
40. Lower bound by key: `a.first_ge(x, by: .0)` -> same, `.idx`
41. Insertion cut: `a.keys.bsearch(i => a[i] >= x)` = (a cut, not an element)
42. Compressed id of `x`: `c.index_of(x)` = (an id is a key of `C`)

## Answer-space search

43. First `t` with `ok(t)`: `(lo..=hi).first_true(ok)` =
44. Last `t`: `last_true` =
45. Cut where `ok` flips: `r.bsearch(ok)` =
46. Real-valued: `RealRange.bsearch` =
47. Peak of unimodal: `r.peak(by: f)` = (key is the element)
48. Gallop from a guess: `first_true(ok, near: c)` =

## Strings

49. Index of char: `s.search('a')` =
50. Index of substring: `s.search("ab")` = (a place, not an element)
51. All occurrences: `s.find_all(p)` =
52. Last occurrence: `s.rsearch(p)` =
53. First vowel's index: `s.keys.find(i => vowel(s[i]))` -> `s.find(vowel)!.idx`
54. Max char and where: `s.argmax()` -> `s.max()!` / `.idx`
55. Min rotation start: `s.min_rotation()` = (a key)
56. Split at first `:`: `s.split_once(':')` =

## Iterating with indices

57. Index and value: `for (i, x) in a.items` =
58. Index and value of a filter, source index: `for (i, x) in a.filter(p).items` =
59. Walk number of a generator: `g.keyed().items` =
60. Reverse with source index: `a.rev.items` =
61. Pairs `i < j`: `a.keys.index_pairs()` / `a.pairs()` =
62. Adjacent with index: `a.items.adjacent` (now yields `Found` pairs)
63. Windows with start index: `for w in a.windows(k): w.keys.first!` =
64. Runs with start and length: `r.keys.first!, r.len` =
65. Chunk index: `a.chunks(k).keyed().items` =
66. Zip with index: `zip(a, b).items` = (keys of `a`)

## Sorting and order

67. Sort values: `a.sorted()` =
68. Argsort: `a.keys.sorted(by: i => a[i])` -> `a.items.sorted(by: .val).map(.idx)` (or keep =)
69. Sort indices descending: `... by: i => desc(a[i])` -> `a.items.sorted(by: x => desc(x.val))`
70. Rank of each element: `[K]` from argsort =
71. Inverse permutation: `p.inverse()` =
72. Stable sort pairs by value then index: `a.items.sorted()` (Found orders by `(val, idx)`? open) 
73. Order statistic value: `a.select(k)` then `a.nth(k)` =
74. Order statistic with original index: `a.items.sorted(by: .val).nth(k).idx`
75. Is sorted: `a.is_sorted()` =
76. First unsorted index: `a.items.adjacent.find(((x, y)) => x > y)!.1.idx`

## Scans and pieces

77. Prefix sums: `a.scan(+)` =
78. Range sum: `pre[r.r] - pre[l.l]` =
79. Index of max prefix: `a.scan(+)` then `.max()!.idx` (a cut)
80. Longest window with `ok`: `a.maximal(...).max(by: .len)!` = ; `.idx` would be the window's key in the `maximal` table
81. Best window's start: `w.keys.first!` =
82. Sliding window max with position: `a.windows(k).map(w => w.max()!)` -> each `.idx`
83. Run with max length, its start: `a.runs().max(by: .len)!.keys.first!` =
84. Split on separator, piece index: `a.split(sep).keyed().items` =
85. Kadane best subarray range: `MaxSub` fold = 
86. Nearest smaller to the left: `a.prev_smaller()` = (table of keys)
87. Next greater: `a.next_smaller(by: desc)` =
88. Record highs: `a.record_highs()` = (keys)

## Containers

89. Map max value with key: `m.items.max(by: .1)` -> `m.max()!` (`.idx` key)
90. Map min key: `m.first!` -> `Found` (`.idx` key, reads as value)
91. Heap top: `h.top` = (no keys)
92. Deque front: `dq.first` =
93. Set min: `s.first!` =
94. Counter most common: `c.max()!.idx` (was `c.items.max(by: .1)!.0`)
95. Multiset count of `x`: `b.count(x)` =
96. DSU representative: `d.find(v)` = (different `find`: conflicts with `Seq.find`; out of scope)

## Graphs and trees

97. Farthest vertex: `V.max(by: v => dist[v])!` -> `dist.max()!.idx`
98. Deepest node: `t.depth.max()!.idx`
99. Vertex with max degree: `V.max(by: g.deg)!` =
100. Reachable vertex with min cost: `dist.filter(present).min()!.idx`
101. Edge with max weight: `es.max(by: .w)!` (`.idx` is the edge id)
102. First vertex unvisited: `seen.find(not)!.idx` (was `V.find(v => not seen[v])`)
103. DFS order position: `t.tin[v]` =
104. Path vertex with max weight: `path.max(by: w)!.idx` (key along the path)

## DP and tables

105. Best final state: `dp[n].max()!` = ; which state: `.idx`
106. Argmin transition: `(0..i).min(by: j => dp[j] + c(j, i))!` = (element is key)
107. Reconstruct: store `.idx` per cell `par[i] = best.idx`
108. Best over 2D table: `dp.max()!.idx` (a `(R, C)`)
109. Memo table min with state: same as 105

## Revision journeys (the reason for C)

110. Max, then need index: `a.max()!` -> append `.idx`, no rewrite
111. Index, then need value: `a[a.argmax()!]` -> drop `.idx`
112. Whole array, then a slice: `a.max()!.idx` -> `a[l..r].max()!.idx`, key still `a`'s
113. Then only some elements: add `.filter(p)`, `.idx` unchanged
114. List becomes a domain array: `.idx` type follows, `Int` -> `V`
115. Array becomes a Map: `m.max()!.idx` still works (key type `K`)
116. Value becomes a record: `ps.max(by: .w)!` then `.to`, `.idx`
117. Generator becomes a list: `g.max()!` gains `.idx`
118. Single answer becomes top-k: `max()` -> `max_k(k)`, each `.idx`
119. First match becomes last: `find` -> `rfind`, `.idx` same
120. Linear find becomes sorted lookup: `find(x <=)` -> `first_ge(x)`, `.idx` same

## Edge cases to test

121. Empty: `[].max()` is `None`; `.idx` needs `!` first
122. Ties first/last: `ties:` decides which `.idx`
123. `T` is a record with an `idx` field: `Found`'s wins, lint
124. `T = K` (`[V]V`, a permutation): `p.max()!` reads as `V`; `.idx` is the key; both `V`, so lint when `a[p.max()!]` might mean `.idx`
125. Big `T` (List rows): `rows.max(by: .len)!` lends, no copy
126. Stored past the source's life: same error as storing `a[i]` lent
127. In a `var` source, write through: `a.min()! = 0`
128. On `.rev`: `.idx` is the source key, not walk position
129. On `zip(a, b)`: `.idx` is `a`'s key
130. On `a.map(f)`: `.idx` is `a`'s key, value `f(a[k])`
