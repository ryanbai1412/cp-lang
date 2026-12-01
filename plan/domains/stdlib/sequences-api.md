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

## Laziness

What is already lazy:
- **Views** cost \(O(1)\) to make, and the work happens in the walk.
- **Generators** are recipes that rerun on each walk.

The proposal makes the *answer* lazy too, in two ways, with no new syntax.

**1. An entry is a place, not a copy.**
- On an `Indexed` source, an `Entry` holds a lend of the source and the
  key. The value is read through the source when it is used (`e.src[e.key]`),
  and written through it in a `var` source.
- Its runtime form is the key plus a pointer: the same lend `a[k]` already
  is (R13.4).
- It can't go stale, by existing rules. While the entry lives the source is
  lent, so `let m = a.max()!; a[0] = 100; print(m)` is a lend error, not
  a silent wrong answer.
- Through a `filter` or a slice the key is still a source key, so the read
  is still `a[k]`.
- Through a `map` view, or on `g.keyed()`, the value is computed once during
  the fold and stored. Rerunning `f` on every read would hide a cost.
- The impl's `type Hit` makes the choice, so it is the same mechanism as
  before:

```cp
pub struct Entry<S, K, T>:      // Hit for Indexed sources
    src: S                      // a lend of the source
    key: K
@coerce fn entry_val<S: IndexGet<K, T>, K, T>(e: Entry<S, K, T>) -> T = e.src[e.key]

pub struct KeyedVal<K, T>:      // Hit for map views and g.keyed()
    key: K
    val: T
```

**2. What you read decides what the fold tracks.**
- Every generic instantiation is its own function, and closures and
  non-recursive generators inline (R13.3.1–3). So a part of the answer
  nobody reads is dead code.
- Measured on a hand-written C++ model of the lowering (g++ 11 `-O2`,
  `max` over 20M `Int64`, 20 runs; not CPL output):

  | Code | Time per run |
  |---|---|
  | today's `a.max()!` | 16.5 ms |
  | entry, value only | 16.5 ms (no key code left in the assembly) |
  | entry, `.key` | 20.5 ms |

- Make this a guarantee in our IR, as a dead-field rule for entries, so
  the interpreter and wasm engines get it too, not only C++.

**What stays eager.** The fold runs at the call. Parentheses mean "may do
work" (decision 140), and a thunk that runs on first read would hide an
\(O(n)\) walk behind `.key`, then either rerun or need a cache. A deferred
computation is already spelled with a closure or a generator.

## One general optimization: unread fields are never stored

Entries should not be a special case in codegen. The rule is general, and
it pays off for any userland code that carries data it never reads.

**The rule.** A field that no code reads is not stored, and the work that
only computes it is removed. In the language, `a.sorted()` is a list of
entries, each carrying its source key. If nothing reads `.key`, it compiles
to a plain value sort. If something does, it sorts (value, key). `sort`
itself needs no special case: it is monomorphized on the element's layout.

**What exists today: decision 178.**
- A struct field that no expression reads is left out of the emitted
  struct, with its stores.
- The work that only fed it goes too.
- `cpl explain` lists each dropped field.
- Decision 78 already names this as the general answer for `Paths`
  witnesses that a port never reads.

It has three gaps. Each fix is general, and `Entry` needs all three:

1. **Granularity is the type, not the flow.** One `.key` read anywhere
   keeps the key in every `Entry<Int, Int>` in the program.
   - Fix: give each construction site its own layout variable and union
     them along data flow. Values that never meet then get separate
     layouts.
   - This is union-find over the inference graph: linear time, so it
     respects "compile speed beats exotic analysis".
2. **Whole-value operations keep every field.** Comparing, ordering,
   hashing and printing count as reading all fields.
   - That is right for derived impls. For a written impl, count only the
     fields its body reads.
   - `Entry`'s `Ord`, `Eq` and `Show` read `val` only, so sorting or
     printing entries does not demand `.key`.
   - The same helps any user struct with a hand-written `Ord` by one field.
3. **Only the C++ emitter does it.** Move it into the layout module
   (`handbook/design/architecture.md`, Layout), so the interpreter, wasm and
   memory accounting see the same representation that C++ gets.

**Behaviour cannot change.** It is decision 178's condition: a field is
dropped only when computing it cannot trap or print. A walk counter never
can. Ties stay correct: two entries that differ only in an unread key are
indistinguishable, so a value-only sort gives the same observable output.

**Userland code that gains, unchanged:**
- `pq.push((d, v, parent))` where `parent` is never read.
- `edges: List<(u: V, v: V, w: Int, id: Int)>` where `id` is never read.
- `Paths` witnesses in a program that only asks for distances.
- `a.items.sorted(by: .val)`, `a.min_k(k)` and `a.max()` when `.key` is
  never read.

**Costs stay visible.** Hover on `a.sorted()` shows `sorts Int (key
dropped: never read)`, or `sorts (Int, Int) (key read at line 12)`, and
`cpl explain` lists every dropped field.

**Evidence so far:** the C++ model in "Laziness" (value-only entry 16.5 ms
= today's `max`). Still to measure: a value-only `a.sorted()` against
today's `a.sorted()` once gap 1 lands.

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
4. **Entry as a place** (lend + key, value read on demand) on `Indexed`
   sources, stored value elsewhere: yes (recommended).
5. **Unread fields are never stored, generally** (decision 178 plus gaps 1–3):
   yes (recommended).
