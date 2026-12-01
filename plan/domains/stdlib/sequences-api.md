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
   reads as its value; `.key` is its key in the source.
4. A gap between elements is a `Cut`. A walk number is an `Int`. Nothing
   converts between index spaces silently.
5. An empty answer is `None`; you consume it with `!`, `??` or `else`.

```mermaid
flowchart LR
  S["a: [K]T, List, Str, Map"] --> V["views keep keys"]
  V --> Op["max, min, find, rfind, first, last, first_ge ..."]
  Op --> F["Entry&lt;K, T&gt;"]
  F -->|reads as| T["the value"]
  F -->|.key| K["the key in a"]
```

## Finding things

The change from today is one rule: there is no longer a separate "index"
version of each operation.

```cp
let a = [5, 9, 2, 9]

a.max()!                     // 9
a.max()!.key                 // 1
a.max(ties: Ties.Last)!.key  // 3
a.find(x => x < 5)!.key      // 2
a.rfind(x => x > 4)!.key     // 3

// Keys survive views, so .key is always a key of `a`
a[2..].max()!.key                  // 3
a.filter(x => x != 9).max()!.key   // 0

// Value and key together, no double indexing
let best = ps.max(by: .w)!
print(best.to, best.key)

// A found element in a var source is a place
vals.min()! += 1             // was vals[vals.argmin()!] += 1

// Sorted lookups: same shape on every receiver
a.first_ge(x)!               // the value
a.first_ge(x)!.key           // its key
m.last_le(k)!                // Map: the value; .key is the map key
s.first_ge(x)!               // Set: the element (its own key)
```

Many results work the same way. `items` yields entries, which still
destructure as `(i, x)`:

```cp
for (i, x) in a.items: ...                       // unchanged
let order = a.items.sorted(by: .val).map(.key)   // argsort
for f in a.min_k(3): print(f, f.key)
```

The key is the source's own key type: `Int` for a list, `V` for a
`[V]T` array, `Cell` for a grid, `K` for a `Map`.

```cp
let c = grid.find(x => x == 'S')!.key      // a Cell
let far = dist.max()!.key                  // a vertex
```

Generators have no keys, so finding in one gives the value. Add walk
numbers with `keyed()` when you want them:

```cp
divisors(n).max()!                 // value
divisors(n).keyed().max()!.key     // which yield it was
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

## How it fits in the language

There is no new syntax and no new kind of trait. It uses parts the
language already has, plus two small general extensions that every type
gets.

**Parts that already exist:**

- **An ordinary std struct.** `pub struct Entry<K, T>: key: K, val: T` in
  `std/seq.cp`. A user could write the same struct.
- **`@coerce` (R06.4.12).** Any module may mark a fn as an implicit
  conversion from a struct. With `@coerce fn entry_val<K, T>(e: Entry<K, T>) -> T = e.val`,
  an `Entry` works wherever a `T` is expected: arguments, typed bindings,
  returns, and either side of a comparison. Std already does this for a
  `List<T>` where `[D]T` is wanted (`std/list.cp:136`).
- **An associated type with a default (R08.1).** `trait Seq<T>` declares
  `type Hit = T`, and a keyed sequence's impl chooses
  `type Hit = Entry<K, T>`. The precedent is `Op.Fold`, which is `T` for a
  monoid and `?T` for a closure (decision 456).
- **Optional chaining already exists (R02.4.7).** `t.max()?.key` is today's
  syntax, so optional keys need nothing new.
- **Folds are written once, in CP Lang**, in `Seq`:

```cp
trait Seq<T>:
    type Hit = T
    fn hits(self) -> yields Self.Hit = self.iter()   // a keyed impl: yields Entry(k, x)
    fn val_of(h: Self.Hit) -> T = h                   // a keyed impl: h.val
    fn max<K: Ord>(self, by: T -> K = x => x; ties: Ties = Ties.First) -> ?Self.Hit:
        var best: ?Self.Hit = None
        var high: ?K = None
        for h in self.hits():
            let k = by(Self.val_of(h))
            if high == None or high! < k or (ties == Ties.Last and high! == k):
                best = Some(h)
                high = Some(k)
        best
```

`min`, `find`, `rfind`, `first`, `last` and the sorted lookups have the
same shape. A user's sequence type gets entries by choosing `Hit` in its
impl. `argmax` and `argmin` are deleted rather than kept as aliases.

**Two general extensions it needs (decisions):**

1. **`@coerce` at `.` and at operators.** Today `@coerce` applies only
   where an expected type is known, so `a.max()! + 1` and `best.to` would
   need `.val`. In the corpus, 41 of 421 fold results are followed by an
   operator (10%) and 35 by a member (8%).
   - The extension: when a struct has no member or operator of that name,
     lookup tries its `@coerce` target. It goes one step only, the
     struct's own fields win, and it works the same for every `@coerce`
     struct, user or std.
   - Without it, those 18% of uses write `.val`.
2. **Tuple patterns open structs whose fields are all public**, in
   declaration order. Today they open only tuples and records (R02.5.5).
   This keeps `for (i, x) in a.items` working with `Entry`, and
   `let (u, v, w) = edge` works for user structs.
   - The alternative, making `Entry` a record, is worse: a `@coerce` from a
     structural record would also fire on any user record with `key` and
     `val` fields.

**A spec bug to fix either way:** R02.11.3 and R08.5.2 say "no
user-defined implicit conversions", but R06.4.12 and decision 692 let any
module declare `@coerce`.

## Names

- **The type is `Entry<K, T>`.** "Entry" is the Map word, std's own
  helpers already call a key-value pair an entry (`map.cp:318`,
  `bag.cp:1436`), and `.items` yields entries.
  - Rejected: `Found` reads oddly for `.items`; `Hit` is jargon; `Item`
    clashes with the associated-type name `S.Item` (R08.2.7).
- **The key is `.key`, not `.idx`.** The language says "key" everywhere
  (`a.keys`, `Keyed`, "keys in, keys out"), and a Map's key is not an
  index. It also clashes less: corpus records use `.key` 14 times and
  `.idx` 56 times.
- **The value is `.val`.** If the element has its own `val` field, the
  `Entry`'s field wins. The usual slip, `nodes.max(by: .val)!.val`, gives
  the node, not the number, so it is a type error whose fix is
  `.val.val`.

## What changes in std

```diff
+struct Entry<K, T>: key: K, val: T        // @coerce to T; destructures as (key, val)
 max, min, find, rfind, first, last, nth,
 first_ge, first_gt, last_le, last_lt, min_k, max_k
-    -> ?T  (or ?K, ?(K, V), by receiver)
+    -> ?Entry<K, T> on keyed sources, ?T on generators
 items: yields (K, T) -> yields Entry<K, T>
-argmax, argmin                            // a.max()!.key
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
`a.max(by: f)!.key` and `a.keys.find(i => p(a[i]))` to `a.find(p).map(.key)`.

## Decisions for you

You agreed to the defaults: entries, writable entries in a `var` source,
and optional keys through the existing `?.`. Still open:

1. **Names:** `Entry<K, T>` with `.key` and `.val` (recommended), or keep
   `.idx`.
2. **`@coerce` at `.` and operators** (extension 1): yes (recommended), or
   write `.val` in about 18% of uses.
3. **Tuple patterns open all-public structs** (extension 2): yes
   (recommended).
