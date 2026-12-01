# Sequences: every planned method

This is the full surface after decisions 749–752, designed from the 300
journeys in `sequences-proposal.md`, with today's std as the starting
point. Status: plan; the engines are not implemented yet.

Legend:
- **new**: not in std today.
- **changed**: the signature or return changes.
- **renamed** / **removed**: an old spelling goes.
- Unmarked: kept as is.

Notation:
- `Hit` is `Entry<K, T>` on a keyed source and `T` on a walk-only one
  (R07.9.8).
- `by:` is an ordering or equality key and defaults to identity.
- `of:` is a value projection.
- Flags are named-only.

## Core types and capability traits

- `Entry<K, T>`: fields `key`, `val`. Reads as `T`, opens as `(k, x)`,
  orders by `val` then `key` (decision 753), and is a place on an
  `Indexed` source. **new**
- `Seq<T>`: `for x in s`, plus `type Hit = T`. **changed** (`Hit`)
- `Keyed<K, T>`: `s.items -> yields Entry<K, T>` and
  `type Hit = Entry<K, T>`. **changed** (was `(K, T)`)
- `Sized`: `s.len`, `s.is_empty`.
- `Bidir<T>`: `s.rev`, `s.last`.
- `Positional<T>`: `s.nth(k)`.
- `Indexed<K, T>`: `s[k]`, `s.keys -> Range<K>`, `s.cut_after(k)`,
  `s.cut_before(k)`.
- `IndexedMut<K, T>`: `s[k] = v`; the in-place methods below.

## Views: \(O(1)\) to make, lazy, keys kept

Narrowing:
- `a[r]`, `take(k)`, `drop(k)`, `take_last(k)`, `drop_last(k)`
- `take_while(p)`, `drop_while(p)`
- `step(k)`, `even`, `odd`

Transforming:
- `filter(p)`, `map(f)`, `filter_map(f)`, `flat_map(f)`, `flatten()`,
  `present()` (the `Some`s)

Keys and walk order:
- `rev`, `items`, `keys`
- `keyed()`: walk numbers
- `key_by(f)`: computed keys. **renamed** (was `keyed(by:)`)
- `rebase`: fresh `0..` keys
- `rekey(r)`

Combining:
- `zip(a, b)`, `zip_exact(a, b)`, `chain(a, ..)`, `product(a, b)`

Neighbours and pieces:
- `with_prev()`, `with_next()`, `adjacent`, `pairs()`, `cyclic_pairs()`,
  `index_pairs()`
- `windows(k)`, `chunks(k)`, `chunks_padded(k, fill)`
- `runs(by:)`, `split(sep)`

Generating:
- `cycle()`, `iterate(x, f)`, `combinations(k)`, `permutations(k:)`,
  `subsequences()`, `deduped()`

## Finding one element: answers `?Hit`

- `first`, `last` (getters), `nth(k)`. **changed** (`Hit`)
- `max(by:; ties:)`, `min(by:; ties:)`. **changed**
- `find(p)`, `rfind(p)`. **changed**
- `first_ge(x, by:)`, `first_gt`, `last_le`, `last_lt`: the same shape on
  lists, sets (where the element is its own key) and maps. **changed**
  (were `?K` / `?T` / `?(K, V)`)
- `minmax(by:)`: `?(Hit, Hit)`. **changed**
- `majority()`: `?Hit`. **changed**
- `min_k(k, by:)`, `max_k(k, by:)`: `List<Hit>`. **changed**
- `index_of(x)`: `?K` on `Compressed`, with `!` to trap. **changed**
  (merges `try_index_of`)
- `argmax`, `argmin`: **removed**, now `max()!.key` / `min()!.key`

## Folds to a value

- `count(p)`, `count()`, `any(p)`, `all(p)`, `contains(x)`
- `sum(of:)`, `prod(of:)`, `mean(of:)`
- `fold(init, f)`, `fold_from(f)`, `reduce(f)`
- `min_count(by:)`, `max_count(by:)`
- `is_sorted(by:)`, `inversions()`, `first_some(f)`, `all_some() -> ?List<U>`
- `count_in(r, by:)`
- `equal_range(x, by:) -> Range<K>`, `span(p) -> Range<K>`
- `scan(op) -> Prefix<K, T>`, `prefix_fold(op)`

## Places and cuts: answers that are keys, not elements

- `bsearch(ok) -> Cut<K>` on sorted sequences and ranges. **changed** (no
  `last:`)
- `first_true(ok)`, `last_true(ok)` on ranges: `?D`
- `prev_smaller(by:)`, `next_smaller(by:)`, `prev_same()`, `next_same()`:
  `[K]?K`. "Next greater" is `next_smaller(by: desc)`.
- `record_highs(by:)`: `yields K`
- `lis(strict:, by:)`: `List<K>`
- `lcs(a, b)`: `List<(KA, KB)>`. **changed** (was `(Int, Int)`)
- `buckets()`: `[V]List<K>`
- `maximal(op, ok:)`, `minimal(op, ok:)`, `spans`, `outermost`, `valleys`:
  windows as slices
- `search(p)`, `rsearch(p)`, `find_all(p)` on strings: start keys

## Answer-space search, on ranges and functions

- `ternary_max(f)`, `ternary_min(f)`, `peak(by:)`, `valley(by:)`
- `gallop_first(ok)`, `parallel_bsearch(..)`, `dinkelbach(..)`
- `RealRange.bsearch(ok, eps:)`

## Building new containers: allocation is named

- `collect()`, `List(s)`, `Str(s)`, `Set(s)`, `Map(s)`, `Bag(s)`
- `sorted(by:)`, `distinct(by:)`
- `group(by:, of:) -> Map<K, List<U>>`
- `partition(p) -> (List<T>, List<T>)`, `unzip()`
- `merge_sorted(b, by:)`, `kway_merge(xs)`
- `sorted_union(b)`, `sorted_intersect(b)`, `sorted_diff(b)`
- `compress(xs) -> (domain C, Compressed<C, T>)`, `pieces(..)`,
  `covering(..)`
- `rotated_left(k)`, `rotated_right(k)`, `adjacent_diff()`
- `cartesian_tree(min_root:)`, `with_domain()`
- `to_list()`: **removed**, use `collect()`
- `reversed()`: **removed**, use `rev.collect()`

## In place: `IndexedMut` and `List`

- `sort(by:)`, `reverse()`, `dedup()`
- `radix_sort(by:)`, `counting_sort(by:)`
- `swap_at(i, j)`: by key. For positions, use `a.keys.nth(k)`.
  `swap_idx`: **removed**
- `rotate_left(k)`, `rotate_right(k)`
- `partition_in_place(p) -> Cut<K>`. **changed** (was `Int`)
- `stable_partition_in_place(p) -> Cut<K>`. **changed**
- `select(k, by:)` (nth_element)
- `next_permutation()`, `prev_permutation()`
- `push(x)`, `pop()`, `pop_if(p)`, `pop_while(p)`, `take_all()`,
  `resized(n, fill:)`
- `union(b)`, `intersect(b)`, `subtract(b)`, `update(k, f)`,
  `get_or_insert(k, f)`
- Writing through an entry: `a.min()! += 1`. **new** (R07.9.11)

## Permutations

- `inverse()`, `compose(g)`, `perm_cycles(p)`, `perm_pow(k)`
- `perm_rank()`, `perm_unrank(k)`, `perm_sign()`, `perm_order()`
- `is_permutation()`, `partial_inverse()`, `is_subsequence(b)`

## Strings

These are sequence operations with string-specific needles.
- `starts_with`, `ends_with`, `split_once`, `split_whitespace`, `join`
- `trim`, `trim_start`, `trim_end`, `replace`, `repeat`, `lower`, `upper`
- `prefix_function()`, `z_function()`, `manacher()`, `borders()`,
  `period()`
- `suffix_array()`, `min_rotation()`, `max_rotation()`,
  `lyndon_factorization()`, `lyndon_runs()`
- `common_prefix_len(b)`, `common_suffix_len(b)`, `is_palindrome()`
- `SuffixArray.distinct()`: **renamed** to `distinct_count()`
- String-structure `lcs(a, b) -> Int`: **renamed**, to the name of what it
  computes (to confirm: `lcp`)

## Other std renames from the same audit

- `Dsu.find(v)`: **renamed** to `root(v)`, which frees `find` for "first
  element with `p`"

## Journey gaps this list leaves open, on purpose

- **Two generators in lockstep:** `zip(List(g), h)` (R06.3.5; agreed
  2026-11-30).
- **`yield from e`** already exists as sugar for `for x in e: yield x`
  (R06.3.5), so it needs no change.
- **Grid helpers** (`transpose`, `col`, rectangle slices) belong to
  `std.grid`, not this list.
