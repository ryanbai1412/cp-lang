# Search

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

Search answers "where is the thing I need?" from whatever words the user has: our name, a C++ or
Python name, an algorithm name, a task ("remove duplicates"), a typo, or a type.

## What good looks like

Ctrl+K, type `lower bound`: the first result is `first_ge` on `std/seq`, labelled "C++
`lower_bound`", with its one-line summary and signature; Enter opens its entry, Ctrl+Enter a
new tab. `[Int] -> Int` lists functions with that shape (sum, max, len). A query with no match
says so and offers the idiom table and the closest names, never an empty box.

## Worked examples

**1. A foreign name: `lower bound`**

```text
first_ge          std/seq · fn       C++ lower_bound
  The first position whose value is ≥ x, in a sorted sequence.   xs.first_ge(x) -> ?D
partition_point   std/seq · fn       C++ partition_point
Binary search (guide)                Where binary search lives in CP Lang
```

**2. A task with a twist: `shortest path negative weights`**

`bellman_ford` first ("matched: negative weights"), `dijkstra` second with its trap line
"traps on a negative weight", then the shortest-paths recipe. The trap line is what tells the
reader why the obvious answer is wrong.

**3. A type: `[Int] -> Int`**

`sum`, `max`, `min`, `len`, `count` with their signatures as written; then
`Prefix.of` (`[Int] -> Prefix`) under "close". Results group by module.

**Is three enough?** Also: a typo (`dijkstar`), an operator (`??`, `..=`), an error code
(→ its page), a guide topic ("fast input"), and a miss (shows the idiom table and the
closest names). Each is a benchmark category already or should become one.

## Rules

1. **Items before pages**: an std item that defines the query beats a guide that mentions it.
2. **Every vocabulary**: our names, idiom aliases, algorithm names, tasks, typos; each a scored
   benchmark category with a floor (site/R18).
3. **Results say why they matched** ("C++ lower_bound", "typo: binery → binary").
4. **Result rows are entry prefixes**: name, kind, module, summary, plain math.
5. **Search by type** for functions (Hoogle-style), on signatures as written.
6. **Keyboard-first**: arrows, Enter, Ctrl+Enter; recent searches; a deep link (`/docs?q=`).
7. **Misses are logged** (with Ryan's say-so on logging) and become aliases or golden rows.

## Prior art

- Algolia DocSearch (Ctrl+K, grouped results, keyboard); docs.rs/rustdoc search with type
  search (`vec -> usize`); Hoogle; pkg.go.dev symbol search.

## Gap from today (2026-12-31)

- Scores: names 99.7%, aliases 100%, tasks 80%, typos 92.9% top-1.
- Misses: "hash bag", "count occurrences", "power mod", "tree depth", "bitmask subsets", "read a
  grid", "binery search" (`research/polish/` ledger).
- No match reasons, no type search, no logged misses.
