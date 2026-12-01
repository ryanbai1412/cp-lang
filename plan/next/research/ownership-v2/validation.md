# Ownership v2: paper validation (stage 6, first pass)

Method: a fixed-seed sample of 12 sites from each of the two largest friction categories in
`std-sites.tsv`, each rewritten by hand under `design.md`. Next pass: every site, the corpus
sample and the rule x kind x context grid.

## Loop item kept (53 sites): 12 of 12 sampled dissolve

| Site | v2 form |
|---|---|
| `seq.min/max`: `best = Some(x.clone())` | `-> lends ?T`; plain `T` copies |
| `seq.find/rfind`, `majority`, `with_prev`, `adjacent_diff` | `T` lent-bound; moves of `T`, no bound |
| `seq.unzip`: `ys.push(y.clone())` | result `(List<A>, List<B>)` carries the marks |
| `window_fold`: `w.push(self.nth(i).clone())` | `nth -> lends T`, so `T` lent-bound |
| `graph` path: `back[v] = Some((from: u, via: a.clone()))` | arcs lent from `g`; result lends `g` |
| `graph.k_shortest`: `ans.push(d.clone())` | `d` popped from an owned heap: moved |
| `heap.adopt`: `_nodes.push(n.clone())` | `var from` + `from.drain()` moves nodes |

## Read param kept or returned (47 sites): 7 of 12 dissolve, 5 remain

Dissolve: `tree.turn` (`agg[x] = m.reversed(agg[x])`: the read lend ends before the store),
`tree.pull` fold (`m.op(s, agg[c])` reads), `sorted_union` (lent-bound `T`), `lazy.insert`
(already `var x`: plain move), `lazy.walk` (becomes `yields lends T`), `lazy.erase_at`
(remove the node by value, then move its field), `seq` identity seeds.

Remain, and correct to keep: `heap.copied` (a deep copy by definition), `hashmap.take` (needs
the default twice), `interval.assign` (splitting a segment duplicates its value), `lazy.down` /
`tree.push` (read a tag while writing a sibling slot of the same list). The last two are free at
plain instances once `clone` on plain is the value.

## `var` params (61 sites): kept by design

`push(mut self, var x: T)` is the sink signature the body needs; call sites read the same
(`xs.push(row)` moves `row`). Not friction: the signature now says what the body does.

## Projection

If the sample holds, the 138 clones and 107 `Clone` bounds drop to roughly 25 clones and 15
bounds, each a real duplication; contest code is unchanged.

## Second pass: every loop-item and read-param site (100 sites)

| Category | Sites | Dissolve | Free at plain instances | Real heap duplication |
|---|---|---|---|---|
| loop item kept | 53 | 49 | 3 (`graph` arb weight, `mod.grow` x2) | 1 (`List.fill`) |
| read param kept/returned | 47 | 28 | 11 (lazy/segtree/tree tags, `mod.grow`, `arb_push`) | 8 (`copied` x2, `interval.assign` x3, `hashmap.take`, `copy_from`, `resize`) |

Dissolve mechanisms, by count: lent-bound `T` (min/max family, find, partition, unzip,
adjacent family, sorted_union, collect, first/last: 43); `var` param plus `drain` (extend,
push_all, from_list, counter `new`/`of`, absorb, adopt, matrix rows: 14); read params of
`op`/`reversed` end before the store (tree pull/turn: 10); `lends` result (graph paths, negative
cycle: 6); single sites (insert, erase_at, walk, get_or_insert, push_back: 4).

Result: 100 clones become 23, of which 14 cost nothing at the usual plain instances and 9 are
duplications the algorithm really performs. Every remaining clone is visible and justified.

Risk to measure in implementation: contest code that collects lent items and then mutates the
source (`let ys = xs.filter(p).collect(); xs.push(...)`) compiles today because `collect` copies;
under v2 it is an error at heap element types with the fix `.cloned()`. Count it on the corpus
with the real checker (plain element types, the common case, are unaffected). Upper bound: 36 of
the corpus's 224 `collect()` calls follow a lending adapter (`filter`, `take_while`, `skip`, `rev`).

## Third pass: the remaining std categories and the corpus

| Category | Sites | Dissolve | Remain |
|---|---|---|---|
| element moved out of `mut self` | 6 | 6: deque pops move out of a dead slot (std-private `raw_take`); tree `var s = val[x]` then `s = op(s, ..)` | 0 |
| seed/identity | 5 | 4: `var acc = m.id` starts lent, later assignments are owned; `List.filled` clones inside | 1 (`Flip(id, id)` duplicates) |
| trait param modes | 6 | 3: `set(var v)`, `into(var self)` | 3: key copied on insert in `at`/`pop` (C++ `map[string]` does the same) |
| `var` params | 61 | kept: the sink signature | 0 call-site cost |

Corpus: 44 clones in 1,488 programs. 42 are a mutable copy of a value still in use
(`var next = dp.clone()`) and stay; 1 dissolves (`defined.remove(name.clone())`: `remove` reads
its key). v2 adds no clone to the corpus except the `collect` risk above.

Design clarifications this pass forced (folded into `design.md`): a `var` binding's kind is
per assignment, so a value can start lent and become owned; std has a private `raw_take` to
move out of a slot it then treats as dead.

## Totals

std's 177 added sites: 138 clones become about 28, of which 14 are free at plain instances;
107 `Clone` bounds become about 20; the 61 `var` params stay as the signature of what the body
does. Each remaining clone duplicates data the algorithm needs twice.
