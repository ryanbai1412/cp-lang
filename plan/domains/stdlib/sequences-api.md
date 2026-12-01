# Sequences: the proposed interface

Read this first. It is the concrete proposal: what CP Lang code looks like
if we adopt it. The evidence, the alternatives and the 300 journeys are in
`sequences-proposal.md`. Status: draft to align on; nothing is implemented,
and the examples are not checker-run.

## The model

1. A sequence is anything you can walk. Some can do more in \(O(1)\):
   length, reverse walk, `nth`, indexing by key.
2. Views (`a[l..r]`, `filter`, `map`, `rev`, `zip`, `take`) are free to make
   and keep the keys of their source. Allocation is always named:
   `collect()`, `List(x)`, `sorted()`.
3. **An element you find in a keyed sequence remembers where it was.** It
   reads as its value; `.idx` is its key in the source.
4. A gap between elements is a `Cut`. A walk number is an `Int`. Nothing
   converts between index spaces silently.
5. An empty answer is `None`; you consume it with `!`, `??` or `else`.

```mermaid
flowchart LR
  S["a: [K]T, List, Str, Map"] --> V["views keep keys"]
  V --> Op["max, min, find, rfind, first, last, first_ge ..."]
  Op --> F["Found&lt;K, T&gt;"]
  F -->|reads as| T["the value"]
  F -->|.idx| K["the key in a"]
```

## Finding things

The change from today is one rule: there is no longer a separate "index"
version of each operation.

```cp
let a = [5, 9, 2, 9]

a.max()!                     // 9
a.max()!.idx                 // 1
a.max(ties: Ties.Last)!.idx  // 3
a.find(x => x < 5)!.idx      // 2
a.rfind(x => x > 4)!.idx     // 3

// Keys survive views, so .idx is always a key of `a`
a[2..].max()!.idx                  // 3
a.filter(x => x != 9).max()!.idx   // 0

// Value and key together, no double indexing
let best = ps.max(by: .w)!
print(best.to, best.idx)

// A found element in a var source is a place
vals.min()! += 1             // was vals[vals.argmin()!] += 1

// Sorted lookups: same shape on every receiver
a.first_ge(x)!               // the value
a.first_ge(x)!.idx           // its key
m.last_le(k)!                // Map: the value; .idx is the map key
s.first_ge(x)!               // Set: the element (its own key)
```

Many results work the same way. `items` yields found elements, which still
destructure as `(i, x)`:

```cp
for (i, x) in a.items: ...                       // unchanged
let order = a.items.sorted(by: .val).map(.idx)   // argsort
for f in a.min_k(3): print(f, f.idx)
```

The key is the source's own key type: `Int` for a list, `V` for a
`[V]T` array, `Cell` for a grid, `K` for a `Map`.

```cp
let c = grid.find(x => x == 'S')!.idx      // a Cell
let far = dist.max()!.idx                  // a vertex
```

Generators have no keys, so finding in one gives the value. Add walk
numbers with `keyed()` when you want them:

```cp
divisors(n).max()!                 // value
divisors(n).keyed().max()!.idx     // which yield it was
```

Some answers are places, not elements, and they stay keys or cuts:
- `s.search("ab")` is where a substring starts.
- `(lo..=hi).first_true(ok)` is a number in the range.
- `a.bsearch(ok)` is a `Cut`.
- `a.prev_smaller()` is a table of keys.

`a.keys.filter(e => low[e])` stays the right spelling when the predicate is
about the key rather than the value.

## Options and names

- `by:` is the ordering or equality key and always defaults to identity.
  `of:` is a value projection (`sum(of:)`, `group(of:)`).
- A different question gets a different name: `find`/`rfind`,
  `first_true`/`last_true`, `first_ge`/`last_le`, `min`/`max`.
- A flag only tunes the answer: `ties:`, `strict:`. Flags are named-only,
  so `a.lis(false)` cannot be written.
- One name means one thing across std: `find` is "first element with
  `p`", `distinct` returns the distinct elements, and there is one way to
  materialize.

## Optional results

They are unchanged. `a.max()!` traps on empty, `a.max() ?? 0` gives a
default, and `let x = a.find(p) else: continue` skips. One twin pair goes
away: `index_of`/`try_index_of` becomes one `?` form.

## Generators

Generators are unchanged: `fn f() -> yields T`, push-style, rerun on each
walk, and `break`/`return` work inside the consumer's loop. To walk two of
them in lockstep, you still materialize one: `zip(List(g), h)`.

## What changes in std

```diff
+struct Found<K, T>: idx: K, val: T        // reads as T; destructures as (idx, val)
 max, min, find, rfind, first, last, nth,
 first_ge, first_gt, last_le, last_lt, min_k, max_k
-    -> ?T  (or ?K, ?(K, V), by receiver)
+    -> ?Found<K, T> on keyed sources, ?T on generators
 items: yields (K, T) -> yields Found<K, T>
-argmax, argmin                            // a.max()!.idx
-to_list, reversed                         // collect(), rev.collect()
-swap_idx                                  // swap_at
-try_index_of                              // index_of -> ?D
-bsearch(ok, last: Bool)                   // bsearch(ok)
 lcs -> List<(KA, KB)>                      // was (Int, Int)
 partition_in_place -> Cut<D>              // was Int
 Dsu.find -> Dsu.root
 SuffixArray.distinct -> distinct_count
```

`cpl fix` rewrites the old spellings, for example `a.argmax(by: f)!` to
`a.max(by: f)!.idx` and `a.keys.find(i => p(a[i]))` to `a.find(p).map(.idx)`.

## Decisions for you

1. **Found elements** (the core of this): yes or no.
2. **Name of the key**: `.idx` (recommended), `.at` or `.key`.
3. **Optional keys**: `t.max().map(.idx)` is longer than `t.argmax()`.
   Recommended fix: general `?.` chaining, so `t.max()?.idx`.
4. **Writable found elements**: allow `vals.min()! += 1`? Recommended yes.
