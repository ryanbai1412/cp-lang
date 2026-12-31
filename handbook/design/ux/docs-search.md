# Search

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R18; `web/tests/search-quality.mjs`, `search-tasks.mjs`, `search-golden.tsv` |

Search is the front door for everyone who does not yet know our names, which is everyone at
first. A contestant arrives with a word from another world: `lower_bound`, "mst", "count
occurrences", `defaultdict`. Search succeeds when that word lands them on the CP Lang item
with enough shown in the result that they often need not click at all.

## What good looks like

Mid-problem, a contestant presses Ctrl+K and types `lower bound`. Before they finish, the top
row reads: `first_ge` · std/seq · "C++ lower_bound" · "the first position whose value is ≥ x"
· `xs.first_ge(x) -> ?D` · O(log n). That row answered the question. They press Esc and type
`first_ge`. Later they type "shortest path negative": `bellman_ford` is first, and `dijkstra`
is second with "⚠ traps on negative weights" in its row, so they know why not. A typo
("dijkstar") just works. A miss ("treap") says we don't have one, and what people use instead.

## Who searches, and what they type

| Arriving with | They type | Must find |
|---|---|---|
| a C++ name | `lower_bound`, `priority_queue`, `push_back`, `memset` | our item, labelled with theirs |
| a Python name | `Counter`, `defaultdict`, `bisect`, `enumerate` | the same |
| an algorithm | `mst`, `dsu`, `segment tree`, `toposort`, `2-sat`, `hld` | the std item, else the recipe |
| a task | "remove duplicates", "read a grid", "sort descending", "count occurrences" | the function, with the usage visible |
| our name, half remembered | `first_g`, `partition`, `Paths` | the entry, top, as they type |
| a typo or run-together | `dijkstar`, `prefixsum`, `binery search` | the same as the right spelling |
| a symbol | `??`, `..=`, `[n]`, `@memo`, `=>` | its syntax card and guide section |
| an error | `E0606`, or pasted message text | the error page |
| a type shape | `[Int] -> Int`, `-> ?Int` | functions with that signature |
| a concept | "optional", "index space", "fast io", "multitest" | the guide section |
| something we lack | `treap`, `link cut tree` | an honest "not in std", the nearest thing |

## Design principles

1. **The result row is the answer** when it can be: name, what it does, how to call it, cost.
   Clicking is for depth.
2. **Their words, our names.** Every foreign or task word that maps to an item is an alias in
   one table (`docs-idioms.md`); search shows which alias matched, so the user learns our name.
3. **Items before pages.** The thing that defines the term beats pages that mention it; guides
   beat spec pages; spec pages are last.
4. **Every query kind is measured.** Each row of the table above is a benchmark category with
   a floor that only rises (site/R18).
5. **Never an empty box.** A miss explains itself and offers the nearest thing.
6. **Keyboard first, instant.** Results as you type, from a local index, under 50 ms.

## Anatomy

**The box.** Ctrl+K (and `/`) from any page, including the playground, opens a centred
palette. The header always shows a search field on docs pages. Placeholder: "Search: a name, a
C++, Java or Python name, or what you want to do".

**The results.**

```text
┌ lower bound│ ─────────────────────────────────────────────────────────────────┐
│ STD                                                                           │
│ ƒ first_ge        std/seq        C++ lower_bound · Python bisect_left         │
│   The first position whose value is ≥ x, in a sorted sequence.                │
│   xs.first_ge(x) -> ?D                                             O(log n)   │
│ ƒ first_gt        std/seq        C++ upper_bound                              │
│   The first position whose value is > x.                           O(log n)   │
│ ▣ SortedSet.first_ge   std/bag   the smallest element ≥ k          O(log n)   │
│ GUIDES                                                                        │
│ ¶ Binary search › searching a sorted list        "…lower bound is first_ge…"  │
│ RECIPES                                                                       │
│ ⟐ Binary search on the answer                                                 │
│ ───────────────────────────────────────────────────────────────────────────── │
│ ↑↓ move   ⏎ open   Ctrl+⏎ new tab   → preview   Tab insert name   Esc         │
└───────────────────────────────────────────────────────────────────────────────┘
```

- **Groups** in fixed order: Std, Syntax, Guides, Recipes, Errors, Spec. A group with nothing
  is absent. The best single result is always first regardless of group.
- **A std row** has: kind icon, name (matched letters bold), module, *why it matched* (alias,
  typo correction, "by type"), summary, the call form, cost, and a trap flag when the query
  touches the trap.
- **A guide row** has: page › section, and the matching sentence with the words highlighted.
- **Preview** (→ or hover): the item's hover card (`editor-hover.md`) beside the list.
- **Colours and math**: code coloured, costs rendered, no raw TeX or markdown.

**From the playground**, Tab on a std result inserts the name at the caret with its import;
Enter opens the entry in the docs side panel, not a navigation away.

## Worked examples

1. **Foreign name** `lower bound`: above.
2. **Algorithm abbreviation** `mst`: `kruskal` and `prim` (std/graph), "matched: minimum
   spanning tree", then the MST recipe. `dsu` is listed under "used with".
3. **Task with a twist** `shortest path negative weights`: `bellman_ford` first;
   `dijkstra` second carrying "⚠ traps on negative weights"; `floyd_warshall` third.
4. **Task** `remove duplicates`: `dedup` (adjacent, O(n)) and `unique` / `Set.of` (any,
   O(n log n)) with their differences in the summaries; this is where the row's gloss earns
   its place.
5. **Typo** `dijkstar`: results for `dijkstra`, with "showing dijkstra" in the group header.
6. **Symbol** `??`: the syntax card ("the value, or a default when None"), then the optionals
   guide section. Symbols are indexed literally, never stripped.
7. **Type** `[Int] -> Int`: `sum`, `max`, `min`, `len`, `count`, then "close": `argmax`
   (`-> ?Index`). `-> ?Int` alone lists functions returning an optional Int.
8. **Error code or text** `E0606` or "does not implement Show": the error page, with the fix
   visible in the row.
9. **Concept** `fast input`: the I/O guide's section first, then `read`.
10. **Our name while typing** `pat`: `path`, `Paths`, `partition_point` as-you-type; exact
    prefix before fuzzy.
11. **A miss** `treap`: "No `treap` in std. For an ordered set with order statistics use
    `SortedSet` (rank, kth) ↗. Something missing? Tell us ↗", then the closest names.
12. **Ambiguous** `count`: `Seq.count`, `Counter`, `count_by`, `popcount`, each with a gloss
    that tells them apart; "count occurrences" narrows to `Counter`.
13. **Empty query** (just opened): recent searches, then "Start here": the tour, the idiom
    table, std by problem.

## Ranking, as the user experiences it

1. An exact name or exact alias.
2. A name or alias prefix; then all words matched in a name/alias/summary.
3. The page that defines the term over pages that mention it; shorter, more specific entries
   over long ones.
4. Std > syntax > guide > recipe > error > spec, on ties.
5. Popularity as a tiebreak (how often contestants use the item, from the corpus), so
   `sort` beats an obscure `sort_*`.
6. Typos are corrected only when a word matches nothing; a correction is always announced.

## Behaviour

| Action | Result |
|---|---|
| Ctrl+K or `/` outside text controls | open, with the previous query selected; in source [editor keys](editor-editing.md#shortcuts-without-surprises) take precedence |
| typing | results update each keystroke, selection stays on the top row |
| ↑ ↓ / Ctrl+N Ctrl+P | move |
| Enter | open; scrolls to the entry and flashes it |
| Ctrl/Cmd+Enter | new tab |
| → | preview card |
| Tab (in the playground) | insert the name and import |
| Esc | close; focus returns where it was |
| `std:` `guide:` `error:` prefixes | filter to a group |
| `?q=` in the URL | a shareable search |

## States

| State | What shows |
|---|---|
| Index loading (first use) | the box is usable at once; names index (small) answers first, full text follows |
| Offline | works (the index is static and cached) |
| No results | the miss design (example 11) |
| One exact result | still shown, not auto-navigated |
| Phone | full-screen sheet; rows stack; preview on tap-and-hold |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| Q1 | Every public std name finds itself: top-1 ≥ 99%, top-3 100% | `search-quality.mjs` (exists) |
| Q2 | Every alias (C++, Java, Python, algorithm) finds its item top-1 | same, generated from `inventory.md` (exists) |
| Q3 | Task phrasings: top-1 ≥ 90%, top-3 100% (today 80%) | `search-golden.tsv`, grown to ~300 rows |
| Q4 | Typos and run-togethers: top-1 ≥ 95% | same (today 93%) |
| Q5 | Every operator, keyword and annotation finds its syntax card | new category, generated from the syntax-card table |
| Q6 | Every error code and each message's first line finds its page | new category from the registry |
| Q7 | Type-shape queries return functions with that shape | new category over 30 hand-written shapes |
| Q8 | A std row shows summary, call form and cost; no raw TeX/markdown | browser test over 50 queries |
| Q9 | A miss never shows an empty box | browser test |
| Q10 | Keys: Ctrl+K, arrows, Enter, Ctrl+Enter, Esc; focus restored | browser test |
| Q11 | Results in < 50 ms after load; index size budgeted | perf test (site/R7) |
| Q12 | Queries with no good click are collected and reviewed each polish pass | needs logging (Ryan's yes); until then, the catalog's walks |

## Prior art: what we take, what we leave

- **Algolia DocSearch**: Ctrl+K palette, grouped results, keyboard hints in the footer. Taken.
- **rustdoc search**: search by type signature; results show the item path and summary.
  Taken.
- **Hoogle**: type search as a first-class query. Taken for the common shapes.
- **Dash / DevDocs**: instant, offline, item-first. Taken.
- **cppreference via a search engine**: what contestants actually do today; the reason the
  result row must answer without a click, to beat a browser tab.
- **VS Code command palette**: prefixes to narrow (`>`, `@`). Taken as `std:` etc.
- **Left out**: AI answers; searching the web.

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What search must do |
|---|---|---|
| **From the code under the cursor** | "what is this thing?" in the editor or a docs block | Search docs for selection opens pre-filled with the selection or the word at the caret |
| **A pasted line of C++, Java or Python** | `sort(a.begin(), a.end(), greater<int>())` | recognise the idiom and answer with its row: ours, and the difference |
| **A problem, not a tool** | "count inversions", "longest increasing subsequence", "number of islands" | the recipe first, then the std items it uses; these are the queries contestants actually have |
| **Choosing** | "fenwick vs segment tree", "bfs or dijkstra" | a compare answer: the two rows side by side with the deciding facts |
| **A second try** | first query missed | "related searches" and the nearest aliases under the results; the miss, with what was eventually clicked, is the best alias candidate |
| **Finding it again** | "the thing I looked at before" | recents and starred items when the box is empty; `↑` recalls previous queries |
| **By what it costs or returns** | "O(1) range minimum", "returns an optional" | cost and return type are searchable facets (`cost:`, `->`) |
| **While practising** | searching mid-problem in Learn | results never show a practice problem's model solution before it is solved |
| **From outside** | a search engine query like "cp lang lower_bound" | every entry and idiom row is a real page with a title and description that match the query; the site is the first result for its own names |

### Further improvements

1. **Direct answers.** For the top ~50 tasks ("read a grid", "sort descending", "fast
   output"), the first result is a small card with the three-line snippet and a copy key.
   These are hand-kept, run by the snippet gate, and chosen from the miss log.
2. **Copy without opening**: Ctrl+C on a selected row copies its call form; Tab inserts it.
3. **Context decides ties**: opened from the playground, std and recipes lead; opened from
   Learn, guides lead.
4. **Land on the sentence.** Opening a guide result scrolls to the matching passage and
   highlights the words.
5. **Plural, tense and spelling variants** ("neighbours"/"neighbors", "sorted"/"sort") match
   without aliases.
6. **One palette.** The same box runs commands (`>` prefix: Format, Settings, New tab), so
   there is one thing to learn.

### New rules

| # | Rule | Check |
|---|---|---|
| Q13 | Problem-type queries (a list of ~100 classic problems) find a recipe or the right item in the top 3 | new benchmark category |
| Q14 | A pasted idiom line from the idiom table's "their form" column finds its row | generated benchmark |
| Q15 | Each direct-answer snippet runs and its query returns it first | gate + benchmark |
| Q16 | Search never returns an unsolved problem's solution | browser test |

## Open questions for Ryan

1. **Logging misses** (anonymous query text when nothing was clicked): yes or no? It is the
   single best input for aliases.
2. **Type search**: worth building now, or after tasks reach 90%?
3. **"Not in std" answers** (`treap` → `SortedSet`): I'd keep a small hand-written table of
   common absent things. OK?

## Gap from today (2026-12-31)

Scores: names 99.7%, aliases 100%, tasks 80%, typos 92.9% top-1. Known misses: "hash bag",
"count occurrences", "power mod", "tree depth", "bitmask subsets", "read a grid", "binery
search". Result rows show a title and a text excerpt: no call form, cost, match reason, trap
flag or preview; no syntax, error or type queries; a miss shows an empty list; no insert from
the playground.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
