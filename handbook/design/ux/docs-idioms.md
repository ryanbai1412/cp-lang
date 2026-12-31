# C++/Python idiom table

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, stdlib |
| Status | Draft for Ryan's review |

The idiom table answers "what is CP Lang's name for the thing I already know?" It is one source
(`spec/lib/inventory.md`) that search aliases, completion aliases, entry "C++:" lines and a
cheat-sheet page are generated from.

## What good looks like

A row: C++ `lower_bound(a.begin(), a.end(), x)`, Python `bisect_left(a, x)`, CP Lang
`a.first_ge(x)` linked to its entry, with a note when the semantics differ (returns a cut, not an
iterator). Searching or completing any of the three spellings finds the CP Lang item.

## Worked examples

| C++ | Python | CP Lang | Note |
|---|---|---|---|
| `lower_bound(a.begin(), a.end(), x)` | `bisect_left(a, x)` | `a.first_ge(x)` | returns `?D`, the position or `None`, not an end iterator |
| `map<int,int> cnt; cnt[x]++` | `Counter(a)` | `Counter.of(a)`, `c[x]` | missing keys read 0 |
| `priority_queue<pair<ll,int>, ..., greater<>>` | `heapq` | `Heap<(Int, V)>()` | min-first by default; `MaxHeap` for max, no comparator |

**Is three enough?** The table needs the ~200 rows; these three show the columns. Every row
needs the note column when behaviour differs.

## Rules

1. **One source** (site/R2); everything else is generated.
2. **Every row is a search benchmark query** with a floor.
3. **Differences are stated**, not hidden: a row whose behaviour differs says how.
4. **Coverage target**: the ~200 most used STL, `<algorithm>`, `collections`, `itertools`,
   `bisect`, `heapq` idioms, and the common algorithm names.

## Prior art

- "Rust for C++ programmers" tables; Kotlin's Java interop docs; the Python-to-Go cheat sheets.

## Gap from today (2026-12-31)

- 137 rows plus ~55 algorithm names; no completion aliases; no "C++:" line on entries.
