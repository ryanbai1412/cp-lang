# Sequences, iterators and generators: a proposal

Status: accepted 2026-11-30. In the spec as decisions 749-752 (R07.9.7-R07.9.13, R06.4.12, R02.5.5, R13.2.14); the engines are not implemented yet (gap cases).
> Names in this doc are superseded by `sequences-api.md`: the result type is `Entry<K, T>` with `.key` and `.val` (was `Found` / `.idx`).


## Summary

We read the whole sequence surface (701 public functions across 17 std
modules), measured how 6,996 `.cp` files in `corpus/`, `examples/` and
`spec/` actually use it, wrote down 300 journeys, and spelled each one
today. Most of the design holds up: 230 of 300 journeys need no change.
The other 70 come from six questions (axes). Recommendations:

1. **Index vs value: found elements remember where they were.** `a.max()!`
   reads as the value; `a.max()!.idx` is its key in the source, through
   slices, filters, `rev` and maps. This removes `argmax`/`argmin`, the
   `a.keys.find(i => a[i] ...)` idiom, and the three different return
   shapes of `first_ge`.
2. **Keys, never bare `Int`.** Anything naming an element answers with the
   source key type; anything naming a gap answers a `Cut`.
3. **Variants: a different question gets a different name; flags are
   named and only tune.** Drop `bsearch(last:)`; make `Bool` and enum
   options named-only.
4. **One name, one meaning across std.** One way to materialize, no
   `reversed`, DSU `find` becomes `root`, string `distinct` becomes
   `distinct_count`.
5. **Optional results stay `?T` with `!`.** Merge `index_of`/`try_index_of`
   into one `?D` form.
6. **Generators stay push recipes.** Lockstep keeps `List(g)` as the
   explicit escape hatch until ports show it hurts.

```mermaid
flowchart LR
  S["keyed source<br/>array, List, Str, Map"] --> V["views keep keys<br/>slice, filter, map, rev, zip"]
  V --> Op["max / min / find / first_ge ..."]
  Op --> F["Found&lt;K, T&gt;"]
  F -->|reads as| T["value T"]
  F -->|.idx| K["key K in the source"]
  G["generator (walk-only)"] --> Op2["same ops"] --> T2["value T"]
```

## Process

The order we followed. Steps 1–8 are in this doc. Step 9 is aligning on
it before anything changes in handbook, spec or std.

1. Frame: goals, non-goals, open questions.
2. Inventory std: signatures, return shapes, optional params, names.
3. Collect journeys: corpus usage plus gaps by contest category.
4. Spell each journey today and mark the friction.
5. Cluster the frictions into decision axes.
6. Options and prior art per axis.
7. Score options against the journeys.
8. Coherence check: state the model in five sentences, rewrite real code.
9. Align, then change handbook, spec, std, `cpl fix`, tests.

## 1. Frame

**Goals.**
- One obvious spelling per journey.
- Revision is a small edit: "now I need the index too" should not rewrite
  the call.
- A wrong index space is a type error.
- Costs stay visible: views are \(O(1)\) to create, and allocation is named.

**Non-goals.**
- Renaming things that work, whether by taste or to match another language.
- Replacing push generators with pull iterators.
- Changing the six capability traits (`Seq`, `Keyed`, `Sized`, `Bidir`,
  `Positional`, `Indexed`) unless an axis needs it.

**Questions Ryan raised.**
- Index vs value.
- Where things are optional.
- Naming.
- Whether a general `.idx` could give "all the things you want".

## 2. Frictions and axes

Each changed journey in the reference has one of these frictions:
- **Twin**: two names for one idea.
- **Repeat**: the receiver is named twice (`a.keys.find(i => a[i] ...)`).
- **Shape**: the same op answers differently by receiver.
- **Int**: a bare `Int` where a key or cut belongs.
- **Missing**: no spelling at all.

They cluster into six axes (journeys affected in brackets):

- **A1** Does a found element answer with its value, its key, or both? (46)
- **A2** What type names a location: key, position, `Int`, cut? (4)
- **A3** Is a variant a new name or a flag? (2)
- **A4** Does one name mean one thing across std? (8)
- **A5** Optional results: `?T` + `!`, trap, or `try_` twins? (3)
- **A6** Generators: push only, or also pull/lockstep? (7, none changed)

## 3. Options, prior art, recommendation

### A1. Value, key, or both

Prior art:
- **C++**: `max_element`, `find_if` and `lower_bound` return an iterator,
  which is both value (`*it`) and position (`it - begin`).
- **Julia**: `findmax` returns `(value, index)`; `argmax` and `findfirst`
  return the index.
- **Rust**: `max()`/`find()` return the value; `position()` returns the
  index; `enumerate().max_by_key(..)` returns both.
- **Python**: `max(range(n), key=a.__getitem__)`, `enumerate`.
- **NumPy**: `argmax`, `argsort`, `nonzero` return indices.
- **Swift and Kotlin**: `firstIndex(where:)`, `indexOfFirst`,
  `withIndex()`. Swift's opaque `Index` is the closest cousin of our
  source keys.

Only C++ and Julia avoid twin names, and both do it by returning both.

Options for "index of max", and the edit when you later need the index too:

- **A. Keep values, fix names** (`argmax`, add `find_key`): `a.argmax()!`. Twins stay; revision rewrites the call.
- **B. `.items` prefix**: `a.items.max(by: .val)!.idx`. No twins; longer; revision rewrites the call.
- **C. Found elements**: `a.max()!.idx`. No twins; revision appends `.idx`.

**Recommend C.** An element found in a keyed sequence answers
`Found<K, T>`.
- **It reads as `T`**, by the rule that already lets a `Slice<S>` read as
  `S` (R07.4.17), made a public mechanism. It never reads as `K`, so no
  index-space conversion sneaks in.
- **`.idx` is the key in the source the chain started from**, because
  views keep keys (decision 143).
- **Keyless walks still answer `T`.** `g.keyed()` adds walk numbers.
- **`.items` yields `Found`**, which still destructures as `(i, x)`.
- **In an `Indexed` `var` source a `Found` is a place**, like `a[k]`:
  `vals.min()! += 1`.
- **Cost:** the fold already tracks the key on a `Keyed` walk, and an unused
  `idx` is dead code. When `T` is not plain, `Found` lends like `a[k]`, so
  nothing big is copied.
- **When a key stays a key:** if the answer is a place rather than an
  element (`search` for a substring, `first_true` over a range, `bsearch`,
  `prev_smaller`), it stays a key or cut. Test: if the answer could be "the
  gap before element 3", it is a cut or key; if it is "element 3", it is a
  `Found`.

### A2. Location types

**Rule:**
- An element's location is the source key type.
- A gap is `Cut<D>`.
- A walk number is `Int`, only from `.keyed()` or `.nth`.

Changes:
- `lcs(a, b) -> List<(KA, KB)>`.
- `partition_in_place -> Cut<D>`.
- `lis -> List<D>` stays.
- `buckets -> [K]List<D>` stays.

Prior art: Swift's typed `Index`; our own domains.

### A3. Names vs flags

**Rule:**
- A different question gets a different name: `find`/`rfind`,
  `first_true`/`last_true`, `first_ge`/`last_le`, `min`/`max`.
- A flag only tunes the same question: `ties:`, `strict:`.
- Flags are named-only: the `;` separator already exists (`keyed(self; by:)`),
  so `a.lis(false)` cannot be written.

Changes:
- `bsearch(ok, last: true)`: drop `last:`. The last cut is
  `bsearch(not ok)` on the flipped predicate, or add a named pair if ports
  want it.
- `keyed(by:)` becomes `key_by(f)`.

### A4. One name, one meaning

Renames are in Reference R3. In short: drop `to_list` and `reversed`, merge `swap_idx` into `swap_at`, DSU `find` becomes `root`, string `distinct` becomes `distinct_count`, and `count` stays.

### A5. Optional results and parameters

Options: (a) `?T` with `!`, `??` and `else` (today); (b) trap by default
plus `try_max` twins; (c) non-empty proofs in types.

**Recommend (a).**
- `!` is one visible character and is already 77% of use.
- (b) doubles every name.
- (c) is a larger type-system change for a one-character win.

Changes:
- Merge `index_of`/`try_index_of` into one `?D`.
- Defaults stay "the common contest choice": `by` = identity,
  `ties` = `First`, `strict` = `true`.

### A6. Generators

Options:
- (a) Push recipes plus `List(g)` for lockstep (today).
- (b) Compile non-recursive generators to pull state machines so `zip(g, h)`
  works.
- (c) A separate pull `Stream` type.

**Recommend (a) for now.**
- Lockstep is rare: 16 materializations against 143 generator declarations.
- (b) adds a second execution model and a rule about which generators
  qualify.

Revisit if ports report it. Found integrates through `g.keyed()`.

## 4. Scoring

Of 300 journeys, 230 are unchanged and 70 change. Of the 70: 6 had no spelling before, 38 get shorter, 3 stay the same length and 23 get longer.

The 23 "longer" are mostly `a.argmax()!` → `a.max()!.idx` (+2 characters
in exchange for one fewer name). The two real regressions are optional
keys kept optional:
- `t.argmax()` → `t.max().map(.idx)`.
- `g.argmin() != want` → `g.min().map(.idx) != want`.

See open question 3.

Option A changes only 8 journeys, but keeps every twin and the rewrite on
revision. Option B changes the same 46 A1 journeys as C, and every one gets
longer.

## 5. The model in five sentences

1. A sequence is anything you can walk; capabilities say what else it can
   do in \(O(1)\).
2. Views keep the keys of their source; materializing is always named.
3. An element found in a keyed sequence remembers where it was: it reads as
   its value and `.idx` is its key.
4. A gap is a `Cut`, a walk number is an `Int`, and nothing converts
   between index spaces.
5. Empty answers are `None`, consumed with `!`, `??` or `else`.

Rewriting 11 real corpus lines on paper (Reference R4) turned up two things:

- `.keys.filter` stays the right spelling when the predicate is about the
  key, not the value.
- A range or domain's element is its own key, so `.idx == .val` there. The
  spec should say so (open question 4).

## 6. If we agree: the changes

```diff
 trait Seq<T>:
-    fn max<K: Ord>(self, by: T -> K = x => x, ties: Ties = Ties.First) -> ?T
+    type Hit = T                                   // walk-only
+    fn max<K: Ord>(self, by: T -> K = x => x; ties: Ties = Ties.First) -> ?Self.Hit
     // same for min, find, rfind, first, last, first_ge, last_le, first_gt, last_lt
 trait Keyed<D, T>: Seq<T>:
-    fn items(self) -> yields (D, T)
+    type Hit = Found<D, T>
+    fn items(self) -> yields Found<D, T>
+struct Found<K, T>:
+    idx: K
+    val: T
+    @reads_as fn read(self) -> T = self.val        // public; Slice uses it too
-pub fn argmax / argmin                            // cpl fix: .argmax(a) -> .max(a).map(.idx)
-pub fn to_list, reversed, swap_idx, try_index_of
-pub fn bsearch(self, ok, last: Bool = false) -> Cut<D>
+pub fn bsearch(self, ok) -> Cut<D>
-pub fn lcs(a, b) -> List<(Int, Int)>
+pub fn lcs(a, b) -> List<(KA, KB)>
-pub fn partition_in_place(mut self, keep) -> Int
+pub fn partition_in_place(mut self, keep) -> Cut<D>
 dsu: find -> root; strings: distinct -> distinct_count
```

Order of work:
1. Handbook and spec text (`sequences.md`, `07-sequences.md`).
2. `@reads_as` as a public mechanism (checker).
3. `Found` and the `Hit` type in std.
4. `cpl fix` rules.
5. Corpus migration.
6. Conformance cases for the edge cases (journeys 121–130).

## Open questions

1. **Name of the key member.** `.idx` (recommended; matches 41 existing
   corpus uses of `.idx` as a field name, so check clashes), `.at` or
   `.key`.
2. **Should `Found` be a writable place?** Should a `Found` in a `var`
   `Indexed` source be writable (`a.min()! += 1`)? Recommended yes.
3. **Optional keys.** `t.max().map(.idx)` is longer than `t.argmax()`.
   Options: accept it; add optional chaining `t.max()?.idx` (a general
   feature, not a twin); or keep `argmax` as sugar. Recommend optional
   chaining if the language wants it anyway.
4. **Ranges and domains as their own keys.** Confirm in the spec that
   `V.max(by: f)!.idx == V.max(by: f)!`.
5. **Should `Found` order by `.val` then `.idx`?** That would make
   `a.items.sorted()` a stable value sort and `a.items.min()` the first
   minimum.
6. **Your earlier note.** "where things are optional ... like name": this
   doc reads it as `None`/optional results. Say if you meant labels or
   names instead.

# Reference

## R1. Inventory

From a script over `std/` (`seq`, `window`, `strings`, `range`, `ranges`,
`search`, `map`, `list`, `optional`, `prefix`, `heap`, `deque`, `bag`,
`hashmap`, `domains`, `tuple`, `stream`):

| Return shape | Count | Examples |
|---|---|---|
| value `?T` / `T` | 58 | `max`, `min`, `find`, `rfind`, `first`, `last` |
| key `?D` / `D` | 112 | `argmax`, `argmin`, `first_ge` (lists), `search`, `first_true`, `index_of` |
| walk (`yields`) | 85 | `items`, `windows`, `runs`, `record_highs` (yields keys) |
| `List<..>` | 54 | `sorted`, `distinct`, `min_k` (values), `lis` (keys), `lcs` (`(Int, Int)`) |
| `Cut<D>` | 7 | `bsearch`, `cut_before` |
| other | 385 | containers, structs, `Map<..>`, tuples |

Optional parameters: `by: T -> K = x => x` (32 functions, consistent),
`ties: Ties = Ties.First` (4), `strict: Bool = true` (`lis`),
`last: Bool = false` (`bsearch`, two places), `of: T -> U = x => x`
(projection: `sum`, `group`). `by:` is a required (non-defaulted) parameter
only on `group` and `counting_sort`.

Inconsistencies found, each a fact from the source:

| Where | What |
|---|---|
| `first_ge`/`last_le` | `?K` on `Indexed` (seq.cp:1095), `?D` on `Compressed` (seq.cp:949), `?T` on `Set` (map.cp:272), `?(K, V)` on `Map` (map.cp:355) |
| `max`/`argmax` | same question, two names; `find` has no key twin, so `a.keys.find(i => a[i] ...)` |
| `bsearch(last: Bool)` | a flag, while `first_true`/`last_true`, `find`/`rfind`, `first_ge`/`last_le` are name pairs |
| `index_of` / `try_index_of` | trap / `?` twin (Compressed), while `max`, `find`, `first_ge` are `?` with `!` |
| `lcs(a, b) -> List<(Int, Int)>` | bare `Int`, not the source keys `KA`, `KB` |
| `partition_in_place -> Int` | a split point as `Int`, not `Cut<D>` |
| `collect()`, `to_list()`, `List(x)` | three spellings to materialize (`to_list` only on slices) |
| `rev`, `reverse()`, `reversed()` | view / in place / copy; `reversed()` = `rev.collect()` |
| `swap_at(i, j)` / `swap_idx(i, j)` | by key / by position, two names for one swap |
| `keyed(keys)` / `keyed(by:)` | one name, two meanings (attach keys / key function) |
| `find` | first element with `p` on sequences; root on DSU (`dsu.cp:69`); `?Int` on automata |
| `distinct` | `List<T>` on sequences; `Int` count on suffix structures |
| `lcs` | subsequence pairs on sequences; `Int` on string structures (`strings.cp:1660`) |
| `count` | `count(p)` on sequences, `count(x)` on bags, `.count` property on bitsets and domains |

## R2. Usage evidence

Counts over 6,996 files (`grep` patterns; approximate):

| Pattern | Count |
|---|---|
| `for (i, x) in ... .items` | 259 |
| `.max(`/`.min(` | 453, of which `!` right after: 266; `??`/`else`: 79 |
| `.find(...)!` | 111 |
| `.argmax(`/`.argmin(` | 68 |
| `.keys.<fold>` (`find`, `filter`, `max`, `min`, `count`, ...) | 54 |
| `first_ge`/`first_gt`/`last_le`/`last_lt` | 115 |
| `first_true`/`last_true` | 167 |
| `by:` / `ties:` | 602 / 27 |
| `-> yields` declarations | 143 |
| `List(f(...))` materializing a call | 16 |
| `zip(` | 78 |
| `for i in 0..n:` index loops | 1,382 (lint already flags `search_loop`, `push_loop`) |

What it says:
- Contestants ask for keys often (68 `argmax` plus 54 `.keys.` folds plus
  259 `.items` loops).
- `!` is the normal way to consume an optional (77% of `max`/`min` uses).
- Lockstep generators are rare (16 materializations).

## R3. Renames (axis A4)

| Today | Proposed |
|---|---|
| `collect()`, `to_list()`, `List(x)` | `collect()` (method) and `List(x)` (constructor) only; drop `to_list` |
| `reversed()` | drop; `rev.collect()` |
| `swap_at` / `swap_idx` | `swap_at` by key; by position via `a.keys.nth(k)` |
| DSU `find(v)` | `root(v)` (frees `find` for "first element with `p`") |
| string-structure `distinct()` (`Int`) | `distinct_count` |
| string-structure `lcs(a, b)` (`Int`) | name after what it computes (check: likely `lcp`) |
| `count` (`count(p)`, `count(x)`, `.count`) | keep: types tell them apart and all mean "how many" |

## R4. Coherence rewrites

On paper; no checker run.

| Today | Proposed |
|---|---|
| `print(Int(b[V(3)..=V(5)].argmax()!))` | `print(Int(b[V(3)..=V(5)].max()!.idx))` |
| `let idx = a.argmax(by: y => y & mask)!` | `let idx = a.max(by: y => y & mask)!.idx` |
| `vals[vals.argmin()!] += 1` | `vals.min()! += 1` |
| `options.keys.find(k => options[k] == ends or options[k] == (ends.1, ends.0))!` | `options.find(o => o == ends or o == (ends.1, ends.0))!.idx` |
| `let j = cols.keys.find(j => mergeable(a, cols[j])) else: continue` | `let c = cols.find(c => mergeable(a, c)) else: continue` (`c`, `c.idx`) |
| `path.rotated_left(path.keys.find(i => path[i] == s)!)` | `path.rotated_left(path.find(x => x == s)!.idx)` |
| `if let (_, w) = stairs.last_le(k), w <= v: return` | unchanged (`Found` destructures) or `if let w = stairs.last_le(k), w <= v` |
| `let gone = alive.first_ge(s + 2)!.left!` | unchanged |
| `let keep = edges.keys.filter(e => low[e] or high[e]).collect()` | unchanged: the predicate is about the key, so `.keys` is right |
| `let cut = I.argmin(i => pref.prefix(i.r))!` | `I.min(by: i => pref.prefix(i.r))!` (a domain's element is its own key) |
| `let i: ?R = t.argmax()` | `let i: ?R = t.max().map(.idx)` (longer) |

## R5. 300 journeys

Format: `today` -> `proposed` when it changes; `=` when today's spelling
stays. `a: [K]T` or `List<T>`, `w` a slice, `g` a generator, `m` a `Map`.
Spellings are on paper, not checker-verified.

### Extremes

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

### Linear search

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

### Sorted lookup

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

### Answer-space search

43. First `t` with `ok(t)`: `(lo..=hi).first_true(ok)` =
44. Last `t`: `last_true` =
45. Cut where `ok` flips: `r.bsearch(ok)` =
46. Real-valued: `RealRange.bsearch` =
47. Peak of unimodal: `r.peak(by: f)` = (key is the element)
48. Gallop from a guess: `first_true(ok, near: c)` =

### Strings

49. Index of char: `s.search('a')` =
50. Index of substring: `s.search("ab")` = (a place, not an element)
51. All occurrences: `s.find_all(p)` =
52. Last occurrence: `s.rsearch(p)` =
53. First vowel's index: `s.keys.find(i => vowel(s[i]))` -> `s.find(vowel)!.idx`
54. Max char and where: `s.argmax()` -> `s.max()!` / `.idx`
55. Min rotation start: `s.min_rotation()` = (a key)
56. Split at first `:`: `s.split_once(':')` =

### Iterating with indices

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

### Sorting and order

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

### Scans and pieces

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

### Containers

89. Map max value with key: `m.items.max(by: .1)` -> `m.max()!` (`.idx` key)
90. Map min key: `m.first!` -> `Found` (`.idx` key, reads as value)
91. Heap top: `h.top` = (no keys)
92. Deque front: `dq.first` =
93. Set min: `s.first!` =
94. Counter most common: `c.max()!.idx` (was `c.items.max(by: .1)!.0`)
95. Multiset count of `x`: `b.count(x)` =
96. DSU representative: `d.find(v)` = (different `find`: conflicts with `Seq.find`; out of scope)

### Graphs and trees

97. Farthest vertex: `V.max(by: v => dist[v])!` -> `dist.max()!.idx`
98. Deepest node: `t.depth.max()!.idx`
99. Vertex with max degree: `V.max(by: g.deg)!` =
100. Reachable vertex with min cost: `dist.filter(present).min()!.idx`
101. Edge with max weight: `es.max(by: .w)!` (`.idx` is the edge id)
102. First vertex unvisited: `seen.find(not)!.idx` (was `V.find(v => not seen[v])`)
103. DFS order position: `t.tin[v]` =
104. Path vertex with max weight: `path.max(by: w)!.idx` (key along the path)

### DP and tables

105. Best final state: `dp[n].max()!` = ; which state: `.idx`
106. Argmin transition: `(0..i).min(by: j => dp[j] + c(j, i))!` = (element is key)
107. Reconstruct: store `.idx` per cell `par[i] = best.idx`
108. Best over 2D table: `dp.max()!.idx` (a `(R, C)`)
109. Memo table min with state: same as 105

### Revision journeys (the reason for C)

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

### Edge cases to test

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
### Generators

131. Declare a generator: `fn f(n) -> yields T` =
132. Divisors with early stop: `for d in divisors(n): if d > lim: break` =
133. Recursive DFS order as a generator: `fn pre(v) -> yields V: yield v; for c in kids(v): for u in pre(c): yield u` =
134. Max of a generator: `g.max()!` = (value only)
135. Where in the walk the max was: `List(g).argmax()!` -> `g.keyed().max()!.idx`
136. First yielded with `p` and its walk number: none -> `g.keyed().find(p)!.idx`
137. Count yields: `g.count()` =
138. Collect a generator: `List(g)` / `g.collect()` = (pick one, axis A4)
139. Walk two generators in lockstep: `zip(List(g), h)` = (escape hatch, axis A6)
140. Zip generator with a list: `zip(g, a)` =
141. Take first k yields: `g.take(k)` = (walk-only view)
142. Skip while: `g.drop_while(p)` =
143. Rerun a generator twice: `g.sum(); g.max()` = (recipe reruns; cost is visible as two walks)
144. Steer a search generator: `for s in search(): s.prune()` =
145. Subsets of a mask: `for s in submasks(m)` =
146. Permutations: `for p in a.permutations()` =
147. Combinations of k: `a.combinations(k)` =
148. Infinite counter: `0..` / `iterate(x, f)` =
149. Generator of pairs to a map: `Map(g)` =
150. Yield from a nested generator: `yield from g` = (exists, sugar for `for x in g: yield x`)

### Views and walking

151. Reverse walk: `a.rev` =
152. Reverse walk with walk number: `a.rev.keyed()` =
153. Every other element: `a.step(2)` / `a.even` =
154. Suffix from k: `a[k..]` =
155. Last k: `a.take_last(k)` =
156. Prefix while `p`: `a.take_while(p)` =
157. Map then index: `a.map(f)[i]` = (indexed view)
158. Filter then nth: `List(a.filter(p)).nth(k)` = (filter is walk-only)
159. Slice of slice keeps source keys: `a[l..r][l2..r2]` =
160. Rebase a slice to 0-keys: `w.rebase` =
161. Chain two lists: `chain(a, b)` =
162. Cartesian product: `product(a, b)` =
163. Flatten list of lists: `xs.flatten()` =
164. Flat map: `a.flat_map(f)` =
165. Previous element alongside: `a.with_prev()` =
166. Next element alongside: `a.with_next()` =
167. Adjacent pairs: `a.adjacent` =
168. Cyclic pairs: `a.cyclic_pairs()` =
169. Windows of k: `a.windows(k)` =
170. Chunks of k: `a.chunks(k)` =

### Materialize and build

171. Copy to a list: `a.collect()` / `a.to_list()` / `List(a)` -> `a.collect()` or `List(a)` only
172. Comprehension: `[f(x) for x in a if p(x)]` =
173. Array over a domain: `[V] v => f(v)` =
174. Filled list: `List.filled(n, x)` =
175. Reversed copy: `a.reversed()` -> `a.rev.collect()` (drop twin, axis A4)
176. Sorted copy: `a.sorted()` =
177. Sort in place: `a.sort()` =
178. Reverse in place: `a.reverse()` =
179. Dedup sorted in place: `a.dedup()` =
180. Distinct values: `a.distinct()` =
181. Distinct values with first index: none -> `a.items.distinct(by: .val)` (each `.idx`)
182. Prefix sums list: `a.scan(+)` =
183. Running max: `a.scan(max)` =
184. Unzip pairs: `ps.unzip()` =
185. Zip exact length: `zip_exact(a, b)` =
186. Map to set: `Set(a)` =
187. Counter: `Bag(a)` =
188. Inverse index value->key: `[V] ...` / `a.buckets()` =
189. Positions of each value: `a.buckets()` = (keys)
190. Group by key: `a.group(by: f)` =

### Grouping and partition

191. Split into two by `p`: `a.partition(p)` =
192. Partition in place, get split point: `a.partition_in_place(p)` returns `Int` -> returns `Cut<D>` (axis A2)
193. Runs of equal values: `a.runs()` =
194. Longest run and its start: `a.runs().max(by: .len)!.keys.first!` = (a `Slice` keeps keys)
195. Runs by key: `a.runs(by: f)` =
196. Group consecutive by predicate: `a.split(sep)` =
197. Compress coordinates: `compress(a)` =
198. Compressed id: `c.index_of(x)` (traps) / `c.try_index_of(x)` (`?`) -> one `?D` form, `!` to trap (axis A5)
199. Lower bound in compressed: `c.first_ge(x)` (`?D` of `C`) =
200. Bucket by value range: `a.buckets()` =

### Pairs and combinatorics

201. All pairs `i < j` of values: `a.pairs()` =
202. All pairs of indices: `a.keys.index_pairs()` / `a.index_pairs()` =
203. Pair with max sum: `a.pairs().max(by: ((x, y)) => x + y)!` = ; indices: `a.items.pairs()...` (Found pairs)
204. Two-sum indices: hashmap loop = (loop is clearest)
205. Count inversions: `a.inversions()` / Fenwick =
206. Next permutation: `a.next_permutation()` =
207. Permutation inverse: `p.inverse()` =
208. Permutation cycles: `perm_cycles(p)` =
209. Is permutation: `a.is_permutation()` =
210. LIS values: `a.lis()` returns keys -> `List<D>` stays (a subsequence is keys); values `a.lis().map(a[_])`
211. LCS pairs: `lcs(a, b)` returns `List<(Int, Int)>` -> `List<(KA, KB)>` (axis A2)
212. Subsequence check: `a.is_subsequence(b)` =
213. Rank of permutation: `p.perm_rank()` =
214. k-th permutation: `perm_unrank(k)` =
215. Choose k with mask: `for s in subsets_of_size(n, k)` =

### Grids and 2D

216. Cell with max value: `Cell.argmax(by: c => g[c])!` -> `g.max()!.idx`
217. Row with max sum: `R.argmax(by: r => g[r].sum())!` -> `R.max(by: r => g[r].sum())!` (element is key)
218. First cell equal to `'S'`: `Cell.find(c => g[c] == 'S')!` -> `g.find(x => x == 'S')!.idx`
219. All cells with `'#'`: `Cell.filter(c => g[c] == '#')` = (predicate on key is fine)
220. Column max: `R.map(r => g[r][c]).max()!` =
221. Column argmax: `R.argmax(by: r => g[r][c])!` -> `R.max(by: r => g[r][c])!`
222. Transpose: `g.transpose()` =
223. Neighbours of a cell: `c.neighbours4` =
224. Row as a view: `g[r]` =
225. Column as a view: `g.col(c)` =
226. 2D prefix sums: `prefix2(g)` =
227. Flatten grid with cells: `g.items` = (`Found<Cell, T>`)
228. Count cells with `p`: `g.count(p)` =
229. Rotate grid: `g.rotated()` =
230. Find in sub-rectangle: `g[rect].find(p)!.idx` (if rect slices exist)

### Strings (more)

231. Char counts: `Bag(s)` =
232. First non-repeating char index: `s.keys.find(i => cnt[s[i]] == 1)` -> `s.find(c => cnt[c] == 1)!.idx`
233. Palindrome check: `s == s.rev` =
234. Longest palindrome substring: `manacher(s)` =
235. Prefix function: `s.prefix_function()` =
236. Z function: `s.z()` =
237. Occurrences of pattern: `s.find_all(p)` =
238. Count occurrences: `s.count(p)` =
239. Suffix array: `SuffixArray(s)` =
240. Distinct substrings: `sa.distinct()` returns Int -> rename `distinct_count` (`distinct` returns a list elsewhere, axis A4)
241. Split by spaces: `s.split(' ')` =
242. Split once: `s.split_once(':')` =
243. Char to digit: `c.digit` =
244. Join: `xs.join(" ")` =
245. Automaton search position: `ac.find(w)` returns `?Int` = (Int is `Str`'s key)

### Containers (more)

246. Map iterate entries: `for (k, v) in m.items` = (`Found` destructures)
247. Map keys sorted: `m.keys` =
248. Map value max: `m.max()!` =
249. Map key of max value: `m.items.max(by: .1)!.0` -> `m.max()!.idx`
250. Map floor key only: `m.last_le(k)!.0` -> `m.last_le(k)!.idx`
251. Map floor value: `m.last_le(k)!.1` -> `m.last_le(k)!`
252. Set floor: `s.last_le(x)!` =
253. Set k-th: `s.nth(k)` =
254. Set rank: `s.rank(x)` =
255. Interval set covering point: `iv.first_ge(p)!.left!` =
256. Deque max (monotonic): `MonoDeque` =
257. Heap pop all sorted: `while let x = h.pop()` =
258. Bag most common value: `b.max()!.idx` (was `b.items.max(by: .1)!.0`)
259. Hashmap get or default: `m[k] ?? 0` =
260. DSU root: `d.find(v)` -> `d.root(v)` (`find` means "first element with `p`" on sequences, axis A4)

### Optional results

261. Max or 0 when empty: `a.max() ?? 0` =
262. Max, trap when empty: `a.max()!` =
263. Find or skip loop iteration: `let x = a.find(p) else: continue` =
264. Find index or -1 for output: `a.find(p).map(.idx) ?? -1` (today `a.keys.find(...) ?? -1`) 
265. First element: `a.first!` =
266. Optional key, keep optional: `t.argmax()` -> `t.max().map(.idx)` (longer; see open question 3)
267. Compare optional keys: `g.argmin() != want` -> `g.min().map(.idx) != want` (longer)
268. Pop from empty: `a.pop()` returns `?T` =
269. Optional chain into field: `ps.max(by: .w)!.to` =
270. All present: `xs.all_some()` =

### Index arithmetic and keys

271. Next key: `i.next!` =
272. Previous key: `i.prev!` =
273. Key of position k: `a.keys.nth(k)` =
274. Position of key: `i.ord` / `w.pos(i)` =
275. Cut before key: `a.cut_before(i)` =
276. Range from cut to cut: `c1..c2` =
277. Distance between keys: `j.ord - i.ord` =
278. Slice by found index: `a[a.max()!.idx..]` (was `a[a.argmax()!..]`)
279. Swap by keys: `a.swap_at(i, j)` / by positions `a.swap_idx(i, j)` -> `swap_at` only; positions via `a.keys.nth`
280. Rotate so `s` is first: `path.rotated_left(path.keys.find(i => path[i] == s)!)` -> `path.rotated_left(path.find(x => x == s)!.idx)`

### Search over answers (more)

281. Min feasible k: `(1..=n).first_true(ok)!` =
282. Max feasible k: `(1..=n).last_true(ok)!` =
283. Cut in a sorted array by predicate: `a.bsearch(ok)` =
284. Last cut by predicate: `a.bsearch(ok, last: true)` -> `a.bsearch(ok)` with `ok` flipped, or a named twin (axis A3)
285. Search on reals with eps: `RealRange.bsearch` =
286. Ternary search max: `r.ternary_max(f)` =
287. Parallel binary search: `parallel_bsearch` =
288. Binary search on answer with index: `(0..n).first_true(i => a[i] >= x)` = (range's element is its key)
289. Exponential search: `gallop_first` =
290. Kth smallest via search: `select` =

### Monotonic structures and scans

291. Nearest smaller left: `a.prev_smaller()` =
292. Next greater right: `a.next_greater()` =
293. Record highs (keys): `a.record_highs()` =
294. Sliding window min values: `a.windows(k).map(w => w.min()!)` =
295. Sliding window min keys: `w.argmin()!` -> `w.min()!.idx` (source key through the slice)
296. Max subarray sum: `MaxSub` fold =
297. Max subarray range: `MaxSub` with keys =
298. Prefix minimum keys: `a.scan(min)` returns values; keys `a.items.scan(min by .val)` (open)
299. Two pointers maximal windows: `a.maximal(ok)` =
300. Minimal windows: `a.minimal(ok)` =
