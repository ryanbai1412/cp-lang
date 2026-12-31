# The idiom table: from C++, Java and Python to CP Lang

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, stdlib |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Source | `spec/lib/inventory.md` (library and algorithm names) |

Every contestant arrives fluent in another vocabulary. The idiom table is the dictionary
between that vocabulary and ours. It is one source, and it is the reason search, completion,
errors, entries and Learn can all answer "what is CP Lang's word for the thing I already
know?" in the same way.

## What good looks like

A contestant never has to learn our names by reading. They type `lower_bound` in the editor
and get `first_ge`. They search "defaultdict" and get `Counter` and `Map.or_default`. They
write `a.size()` and the error says `a.len`. They open the cheat sheet once, skim their own
template's contents down the left column, and see that all of it exists. Each surface was
generated from the same row.

## Who uses it

| Reader | Use |
|---|---|
| First-day skeptic | skim: "is everything in my template covered?" |
| Mid-contest | never opens it; meets it through search, completion and errors |
| Porting old solutions | look up one row, see the difference note |
| Us | the coverage list of what std must have, and the alias source for every surface |

## The row (content model)

| Field | Example |
|---|---|
| their form, C++ | `lower_bound(a.begin(), a.end(), x) - a.begin()` |
| their form, Python | `bisect_left(a, x)` |
| names to match (aliases) | `lower_bound`, `bisect_left`, "first not less than" |
| ours | `a.first_ge(x)` → linked to the entry |
| difference | "returns `?D`: a position or None, not `end()`" |
| category | searching |
| a tiny runnable pair | theirs and ours, same input, same output |
| habit pattern (optional) | the syntax the compiler should recognise (`a.size()`), feeding diagnostics |

Row kinds: library calls (`sort`, `push_back`), containers (`map`, `priority_queue`,
`deque`), syntax habits (`for (int i…)`, `x++`, `cin >>`, `a[-1]`), template staples (DSU,
segment tree, modint, fast I/O, `#define int long long`), algorithm names (`mst`, `hld`), and
honest absences (`treap` → `SortedSet`; `__int128` → what to do).

## What is generated from each row

| Surface | What appears |
|---|---|
| Search | alias → item, labelled "C++ lower_bound" (`docs-search.md`) |
| Completion | typing the foreign name offers ours with the label (`editor-completion.md`) |
| Diagnostics | the habit pattern produces an error naming our form with a fix (`editor-diagnostics.md`) |
| Reference entry | the "Elsewhere" row with the difference |
| Hover | "C++: lower_bound" line on the card |
| Cheat-sheet pages | "Coming from C++", "Coming from Java" and "Coming from Python", by category |
| Learn | the left-hand side of side-by-sides can cite rows |
| Tests | one search query, one completion case and one habit case per row |

## Anatomy of the cheat-sheet page

```text
Coming from C++        [C++ | Java | Python]   filter… [ lower_b      ]     categories: I/O · arrays · sorting · …
SEARCHING
 C++                                   CP Lang               Note
 lower_bound(all(a), x) - a.begin()    a.first_ge(x)         ?D: a position or None, not end()      ▸ try
 upper_bound(all(a), x) - a.begin()    a.first_gt(x)                                                ▸ try
 binary_search(all(a), x)              a.sorted_contains(x)                                         ▸ try
CONTAINERS
 map<int,int> cnt; cnt[x]++            Counter.of(xs) · c[x] missing keys read 0                    ▸ try
 priority_queue<T, vector<T>, greater<>>  Heap<T>()          min-first by default; MaxHeap for max  ▸ try
```

- A filter box that matches any column; categories as a sticky row; each row's CP Lang cell
  links to the entry and shows the hover card.
- "▸ try" expands the tiny runnable pair.
- A "your template" section: the 15 things in nearly every contestant's template (fast I/O,
  `ll`, modint, DSU, segment tree, …) each mapped to "built in: …".
- Printable on two pages, for people who keep a cheat sheet beside them.

## Worked examples

1. **A library call with a difference**: `lower_bound`, above.
2. **A container whose model differs**: `priority_queue` with `greater<>` → `Heap`
   (min-first); the note is the whole point.
3. **A syntax habit**: `for (int i = 0; i < n; i++)` → `for i in 0..n:`; generates the
   habit diagnostic and its fix.
4. **A template staple**: `#define int long long` → "Int is checked against its range; write
   `Int` and the compiler picks the width; overflow traps instead of wrapping".
5. **A Python idiom**: `defaultdict(list)` → the map-with-default form; `enumerate(a)` →
   `for (i, x) in a.indexed()`; `a[::-1]` → `a.reversed()`.
6. **An algorithm name**: `toposort` → `topo(g)`, "returns None on a cycle".
7. **An honest absence**: `__gnu_pbds::tree` → `SortedSet` with `rank` and `kth`;
   `next_permutation` → what we have or "not yet" with the workaround.
8. **One-to-many**: `sort(all(a), greater<>())` → `a.sort(by: x => -x)` or
   `a.sort().reverse()`, with which is preferred.

The CP Lang spellings in this document are illustrations of the row format; the table itself
only holds names the compiler accepts (checked, rule I2).

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| I1 | One source; every surface in the table above is generated from it | `gen` step + site/R2 |
| I2 | Every row's CP Lang form compiles, and its runnable pair gives equal output | gate over the table |
| I3 | Every row finds its item in search top-1 and in completion | generated tests (search exists) |
| I4 | Every habit pattern has a diagnostic with a fix | `tests/habits/` (shared with diagnostics D4) |
| I5 | A row whose behaviour differs has a difference note | lint: reviewed flag per row |
| I6 | Coverage: the 200 most used C++ and 100 most used Java and Python contest idioms each have rows | list derived from the corpus's C++ sources (frequency count) |
| I7 | Absences are rows too, with the nearest thing | lint: no alias without a target or an absence note |

## Prior art

- **"Kotlin for Java developers", "Rust for C++ programmers", Swift's Objective-C names in
  docs**: mapping tables as first-class docs.
- **Rosetta-style cheat sheets (Hyperpolyglot)**: side-by-side rows by category; the model
  for the page.
- **Python's `2to3` and Rust's `cargo fix`**: migration knowledge as compiler suggestions;
  the model for habit rows feeding diagnostics.
- **TypeScript's "did you mean" for JS habits.**

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What the table must offer |
|---|---|---|
| **Template macros** | everyone's C++ starts with `rep`, `all(x)`, `pb`, `mp`, `fi`/`se`, `ll`, `vi`, `sz(x)` | rows for the common macros, since that is what people actually type and search |
| **False friends** | a name that exists in both with different meaning | a dedicated section: integer division and `%` on negatives, `map`/`set` ordering, `find` returning what, sort stability, `count`, 0- vs 1-based, what `==` means on floats. These cause wrong answers, not errors, so they matter most |
| **Rethink, don't translate** | a pattern with no line-by-line equivalent | rows marked "rethink": a visited-array BFS loop → `bfs`; manual `dp` table with sentinel → `@memo`; `INF` checks → optionals. Each links to the recipe |
| **A whole file** | "here is my solution in C++" | paste it: each line is annotated with the rows it hits and a checklist is produced; no automatic translation, by principle |
| **The other direction** | reading the generated C++, or explaining CP Lang to a teammate | the page can be read right to left: filter by our name to see what it corresponds to |
| **A missing row** | a search or completion miss on a foreign name | "suggest this" in one click; misses from the log are the queue |
| **Other languages** | Java, Kotlin, Rust contestants | the row format allows more columns; add them when the audience shows up, starting with the 50 most used |
| **Output habits** | `endl`, `setprecision`, `printf("%.9f")`, `sep`/`end` | an I/O section, because formatting is where first submissions fail |

### Further improvements

1. **Rows are ranked by how often contestants write them**, so the top of each category is
   what matters.
2. **Each row shows what you no longer need** when that is the point ("no `INF`", "no manual
   visited array").
3. **A personal checklist**: after pasting a template, the page keeps "your 23 idioms", ticked
   as you use each in the playground.

### New rules

| # | Rule | Check |
|---|---|---|
| I8 | Every false-friend row has a runnable pair that shows the differing result | gate |
| I9 | The 30 most common template macros have rows | list in the table, benchmarked like aliases |
| I10 | Pasting each corpus C++ solution annotates at least its library calls | test over a sample of corpus sources |

## Open questions for Ryan

1. **Frequency source**: count idioms in the corpus's original C++ solutions to rank which
   rows matter. OK to use those sources that way?
2. **Absences**: say "not yet" publicly on the cheat sheet? I think yes; it builds trust.

## Gap from today (2026-12-31)

137 library rows and ~55 algorithm names in `inventory.md`, used by search and the entry's
Elsewhere row, linked from the C++ guide. Missing: Python coverage beyond a few rows, syntax
habit rows, difference notes on most rows, runnable pairs, completion aliases, the filterable
cheat-sheet pages, the "your template" section, absences, the frequency-ranked target list.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
