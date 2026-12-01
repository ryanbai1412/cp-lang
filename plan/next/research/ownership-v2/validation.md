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
