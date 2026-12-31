# Reference: entry, type page, module page

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, stdlib |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R4, R5, R22, R24, R25, R26; `web/scripts/gen-ref.mjs`, `web/doc-layout-gaps.tsv` |

The reference is the source every other surface cuts from: hover, completion rows, search
results and signature help all show parts of a reference entry. So its design is really the
design of **what we know about each std item and in what order we say it**. If an entry is
complete and well ordered, every other surface is. If a fact is missing here, it is missing
everywhere.

## What good looks like

A contestant lands on `dijkstra` from search. Without scrolling they see: one sentence, the
signature, and a ten-line program with its output that they could paste. Scrolling once:
a table of parameters, each with what to pass and an example; what comes back and how to read
it; what it costs and when it traps. At the bottom: the five neighbouring algorithms, each
with the case it is for. They can edit the example in place and run it. Total time to
"I know how to use this": under a minute.

A learner lands on `std/graph` instead, not knowing what they need. The page's first screen is
a table from *problem* to *function* ("weights ≥ 0 → `dijkstra`"). They never read an
alphabetical list.

## Who reads the reference, and what they are asking

| Reader | The question | Where the answer sits |
|---|---|---|
| Arrived from search/hover for one item | "how do I call it, exactly?" | the entry's first screen |
| Has a result, not sure how to use it | "what is a `Paths`? what's in it?" | the type page: fields, read it, made by |
| Knows the problem, not the tool | "what does std have for shortest paths?" | the module page's "pick by problem" |
| Checking before submitting | "cost? traps? empty input? ties?" | the facts table |
| Choosing between two | "`bfs01` or `dial`?" | Related, with reasons; a compare table on the module page |
| Hit a bound error | "what is `WeightedNext`? how do I make one?" | the trait page |
| Came from C++/Java/Python | "is this `lower_bound`? what differs?" | the "Elsewhere" row |
| Curious / verifying | "how is it implemented?" | Source link, collapsed implementation notes |

## Design principles

1. **One content model, many cuts.** An entry is a fixed list of parts (below). Hover shows
   the same parts in a card; completion shows three of them in a row; search shows four.
   Nothing is authored per surface.
2. **Usage before definition.** The example comes before the tables; "how to read the result"
   comes before the list of all methods.
3. **Organised by the reader's question**, not by the source: methods grouped by what you
   want to do, not by `impl` block; modules by problem, then alphabetically.
4. **Every fact is checked or generated**: examples run, costs are stated, links resolve,
   types come from the compiler.
5. **Complete, and scannable**: every entry has every part (or an explicit "none"); parts
   look the same on every page so the eye learns where "traps" lives.
6. **Costs are visible** on every member, in every table.

## The content model (the parts of an entry)

| Part | What it is | Source | Shown in |
|---|---|---|---|
| name, kind, module | | declaration | everywhere |
| **summary** | one sentence: what it gives, in plain words | doc, first sentence | everywhere |
| **signature** | as declared, types linked | compiler | entry, hover head, signature help |
| **short** | ≤ 6 words, to tell it from its neighbours | doc `short:` | completion and search rows |
| **parameters** | per parameter: meaning, what to pass, an example value, default | doc `name:` lines + compiler | entry table, hover, signature help |
| **returns** | type, and how to read it (its main members with costs) | compiler + the type's "main" members | entry, hover |
| **examples** | 1-3 small whole programs with output and a "why" comment; first is the common case | doc `example:` blocks, run by the gate | entry (all), hover (first) |
| **cost** | time, and memory when it matters, with the variables named | doc `cost:` | everywhere (badge) |
| **empty / ties / order** | behaviour on empty input, on ties, the order of results | doc facts (as runnable assertions) | entry facts, hover strip |
| **traps** | when it stops the program, or "never" | doc `traps:` | entry, hover, search flag |
| **related** | neighbours with the reason: `bellman_ford (negative weights)` | doc `see:` | entry, hover chips |
| **elsewhere** | C++ / Java / Python / algorithm names, and how we differ | `inventory.md` | entry row, search, completion alias |
| **recipes** | recipes that use it | generated backlinks | entry, hover |
| **notes** | implementation, history, proofs | doc, after a blank `---` | entry only, collapsed |
| **since / changed** | version notes, renames | doc `since:` | entry only |

For a **type**: summary, fields (name, type, "field · O(1)", meaning), members grouped by
question, "made by" (what returns it), "taken by" (what accepts it), an example reading every
field, memory cost.

For a **trait**: what it means in plain words ("a graph whose arcs carry a weight"), what
already is one (a list of types, with examples), how to make your own type one (the smallest
impl), which functions need it.

## Anatomy of a function entry

```text
dijkstra                                              fn · std/graph · C++: priority_queue Dijkstra   [link]
Shortest distances from each (vertex, start distance) pair, over non-negative weights.

  fn dijkstra<V, W, G, M>(g: G, from: Seq<(V, M.Acc)>, step: M = (+),
                          until: V -> Bool = v => false, hashed: Bool = false) -> Paths<V, M.Acc, G.Arc>

┌ Example ───────────────────────────────────────────── [▶ Run] [Edit] [Copy] [Open in Play] ┐
│ domain V = 0..3                                                                            │
│ let es: [0..3](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 5), (u: 0, v: 2, w: 1), …]           │
│ let r = dijkstra(Graph.directed(es), from: [(V(0), 0)])                                    │
│ print(r[1])            // Some(3): 0 → 2 → 1 beats the direct edge                         │
│ print(r.path(V(1)))    // Some([0, 2, 1])                                                  │
└ tabs: Basic · Stop at a target · Bottleneck (step: max) · Unbounded states (hashed) ───────┘

Parameters
  g       G: a weighted graph      any graph whose arcs carry `w`         Graph.directed(es)
  from    Seq<(V, W)>              sources with start distances           [(s, 0)]
  step    = (+)                    how cost grows along an arc            max
  until   = never                  stop once until(v) is settled          v => v == t
  hashed  = false                  hash maps, for unbounded V             true

Returns   Paths<V, W, Arc>  what the search found
  r[v] · r.dist[v]   ?W           field · O(1)       distance, None if unreachable
  r.back[v]          ?(from, via) field · O(1)       the step before v
  r.path(v)          ?List<V>     O(path length)     the route
  all of Paths ↗

Cost      O((n + m) log m) time, O(n + m) memory          n vertices, m arcs
Empty     no sources: every distance is None              ▸ shown as a runnable assertion
Ties      equal distances settle in arc order             ▸
Traps     on an arc that makes a path cheaper (a negative weight under +)

Related   bfs (unweighted) · bfs01 (weights 0/1) · dial (small integer weights) ·
          bellman_ford (negative weights) · floyd_warshall (all pairs)
Recipes   Shortest path on a grid · Dijkstra with path reconstruction
Elsewhere C++: hand-written with priority_queue · Python: heapq loop · differs: lazy deletion is built in

▸ Notes (implementation, why Folds, storage)            Source ↗
```

**Layout rules.**
- First screen (≤ 600 px tall at 1280 px wide) holds summary, signature and the first example.
- Labels (Parameters, Returns, Cost, Empty, Ties, Traps, Related, Recipes, Elsewhere) are the
  same words, in the same order, on every entry; a part that does not apply is omitted, except
  Cost and Traps, which always appear.
- Tables: name column never wraps; code is coloured; types are links (site/R24) with the
  dotted-underline style so signatures stay readable.
- Signatures break one parameter per line when longer than the column; generics with bounds
  are shown in the parameter table in plain words, with the trait as a link.
- Math is rendered; variables are named beside the cost.
- Each entry has a stable anchor and a copy-link control; arriving at an anchor scrolls to it
  and flashes it.
- The right-hand outline lists entries the way code names them (site/R25), grouped as the
  page groups them.

## Worked examples

1. **Function**: `dijkstra`, above.
2. **Small function** (`xs.sum()`): the same parts, most one line; no Parameters table; Cost
   O(n); Empty: 0; Traps: on overflow (with what the type's range is). A small item must not
   look broken for being small.
3. **Type**: `Paths`. Summary; an example reading every field; **Fields** (with "field ·
   O(1)"); **Read it** (`p[v]`, `path`, `iter`, `tight`, each with cost); **Made by** (`bfs`,
   `dijkstra`, …); memory; Notes on dense vs hashed.
4. **Container type**: `SegTree`. Summary; **Make one** (constructors with cost);
   **Query** / **Update** groups; a "which one do I need" row linking `Fenwick`,
   `LazySegTree`, `SparseTable` with reasons; complexity table per operation.
5. **Trait**: `WeightedNext`. "A graph whose arcs carry a weight `w`." **Already one**:
   `Graph.directed(es)` with a `w` field, `[V]List<(to: V, w: W)>`, a lambda `u => [...]`.
   **Make yours one**: the five-line impl. **Needed by**: `dijkstra`, `bfs01`, `dial`, ….
6. **Module**: `std/graph`. Purpose; **Pick by problem** table (problem → function → cost);
   **Building a graph** (from edges, from a grid, implicit by a function), each with a
   three-line example; a compare table of the shortest-path family (weights allowed, cost,
   returns); then the full index grouped by topic, each row with its `short` and cost.
7. **Std home** (`/docs/ref/std`): modules grouped by contest topic (sequences, graphs,
   trees, strings, math, data structures, geometry, I/O) with one line each, plus "by problem"
   and the idiom table links.
8. **Syntax entry** (`??`, `@memo`, `[n]T`, `lends`): summary, the form, examples, the rule
   in one paragraph, link to the guide and the spec. These are reference items too, so hover
   and search have something to show.
9. **Builtin** (`print`, `read`): as functions, with the formats they accept shown as a table
   of examples.
10. **Deprecated or renamed** item: the old name's anchor stays, saying "renamed to `root`"
    with the reason; search and the compiler error point here.

## Interaction

| Action | Result |
|---|---|
| ▶ Run on an example | runs in place, output below; Edit makes it editable (settings apply) |
| click a type or name | navigates to its entry; hover shows its card first |
| hover any linked name | the hover card (`editor-hover.md`), same as in the editor |
| copy-link on a heading | copies the anchor URL |
| `t` or the search box | search within this module |
| collapse/expand Notes | remembered per browser |
| ← → between entries | previous/next in the module |

## States

| State | What shows |
|---|---|
| Example not yet runnable (compiler loading) | the recorded output is shown; Run enables when ready |
| An entry missing a part | on the built site: nothing visible; in the build: a row in `doc-layout-gaps.tsv` (which only shrinks) |
| A listed failing example | shown as plain code with "not run" in the build log, never a red box to readers |
| Phone | tables become stacked cards; the outline is a dropdown; examples scroll sideways |
| Print / no JavaScript | everything readable; examples show recorded output |

## Writing rules for std docs

- **Summary**: one sentence, what it gives, plain words, no cost and no storage. Bad: "`O(n)`
  memory. What a search found: `p[v]` is…". Good: "What a shortest-path search found:
  distances, the step back along one shortest path, and the settling order."
- **Parameter line**: what to pass in the reader's terms, then an example value.
- **Example**: a whole small program, common case first, each result commented with why.
  Realistic names and sizes; never `foo`.
- **Related**: always with the reason in brackets.
- **Notes**: everything about implementation, storage and design history goes here, after the
  facts, collapsed.
- **Plain before precise**: say "any graph whose arcs carry a weight", then link the trait.

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| F1 | Every public item has: summary, example, cost, traps (site/R26 today: summary, example, cost) | `gen-ref.mjs` lint; gaps file only shrinks |
| F2 | Every function has a line per parameter and a `see:` with reasons; every type has field docs and an example reading each field | same lint, new columns |
| F3 | Summary is one sentence, ≤ 140 characters, does not start with a cost or a code span of its own name | lint |
| F4 | Every example runs and its shown output is the real output | site/R1 gate (exists) |
| F5 | Every std name and type is a link; an entry's own member never links elsewhere | site/R24 + `links.mjs` (exists; own-member rule added this pass) |
| F6 | First screen holds summary, signature, first example | browser test at 1280×800 over a sample of entries |
| F7 | Every member row carries a cost badge | lint over generated pages |
| F8 | Every module page has purpose, pick-by-problem and a start-here list | site/R22 extended |
| F9 | Every trait used as a bound in a public signature has "already one" and "make yours one" | lint |
| F10 | Headings and outline name entries as code does | site/R25 (exists) |
| F11 | No raw TeX, no internal names | sweep (shared with hover H2, H7) |
| F12 | Coverage report regenerated each pass; gaps become the pass's work list | `plan/domains/stdlib/doc-coverage.md` (exists) |

## Prior art: what we take, what we leave

- **cppreference**: every page has Parameters, Return value, Complexity, Exceptions, Example,
  See also, in that order. The model for fixed labels. Left: definition-first density.
- **docs.rs / rustdoc**: signatures with every type linked, source link, search within a
  crate. Taken. Left: methods listed by `impl` block, which is how the code is organised and
  not how a reader thinks.
- **pkg.go.dev**: runnable examples per item. Taken.
- **Python docs**: "Changed in version", prose that explains when to use what. Taken for
  module pages.
- **MDN**: a "Try it" live example at the top of every page, then syntax, then details. The
  model for the first screen.
- **Stripe API docs**: example beside description, always in view. Considered for wide
  screens (open question 1).
- **CP-Algorithms / USACO Guide**: organised by problem. The model for "pick by problem".
- **Kotlin / Swift docs**: grouping members by topic ("Accessing elements", "Adding").
  The model for member groups.

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What the reference must offer |
|---|---|---|
| **The returning expert** | knows the item, wants one fact | a density switch (Full / Compact): compact shows signature, cost, traps and the first example only; remembered |
| **Sizing for the limits** | "is O(n log² n) fine for 2·10⁵?" | beside each cost, a practical line from benchmarks: "≈ 0.2 s at n = 2·10⁵" with the measured machine and a link to the benchmark |
| **The team notebook** | ICPC teams print their library | a printable, compact PDF of std by topic (signatures, costs, one-line examples), generated from the same entries |
| **No network** | onsite contests, trains | the docs work offline once visited (and as a download), including search |
| **An LLM writes the code** | the user asks an assistant for CP Lang | `llms.txt` and a plain-markdown form of every entry and of the idiom table, so assistants produce names that exist; checked by generating programs from it |
| **Seeing it used for real** | "show me in a full solution" | "In solutions": links to corpus problems that use the item, with the line highlighted |
| **Something is wrong or unclear** | a confusing entry | "Report" and "Was this enough?" on every entry, pre-filled with the item; feeds the polish ledger |
| **What changed** | a returning user after a month | a "What's new in std" page generated from `since:`/`changed:` facts, and a marker on entries changed since the last visit |
| **Choosing among several** | "which range structure?" | decision tables on module pages ("need updates? need range updates? → …") ending in an entry |
| **Understanding by picture** | what `back` or a segment tree node holds | a small diagram on the types where structure is the point (trees, `Paths.back`, intervals) |

### Further improvements

1. **Pitfalls from real mistakes.** A "Common mistakes" part on entries, each with the wrong
   line, the error it gives and the fix, sourced from the polish ledger and the error corpus.
2. **Copy that works**: copying an example includes its `use` lines; "copy as a function"
   wraps it for pasting into a solution.
3. **Variables you can set.** On an entry's cost line, type your n and m to see the estimate.
4. **Every example states its input style** (literal data vs reading stdin), and each
   commonly used item has one example that reads real input.
5. **Verified badges that mean something**: "example runs", "cost measured", "tested against
   brute force", each linking to the evidence.

### New rules

| # | Rule | Check |
|---|---|---|
| F13 | The printable notebook and the markdown form are generated from the same entries and cover every public item | generator test |
| F14 | A program an LLM-style reader would write from `llms.txt` examples compiles (every example in it runs) | snippet gate over the text form |
| F15 | Docs and search work offline after a first visit | browser test with the network off |
| F16 | Every practical-time line comes from a benchmark that exists | lint linking to `bench/` results |

## Open questions for Ryan

1. **Example placement on wide screens**: above the tables (proposed) or pinned in a right
   column beside them, Stripe-style?
2. **Member grouping** needs a `group:` tag on members (or an ordered list on the type).
   Worth the authoring cost? I think yes for the ~40 most used types, alphabetical elsewhere.
3. **How many examples** per function: I propose 1 required, up to 4 as tabs.

## Gap from today (2026-12-31)

Have: summary, first example before tables, signature with linked types, parameter table from
the signature (with bounds), facts, Elsewhere row, recipe backlinks, stable anchors, outline.
Missing: parameter meanings and example values, Returns "how to read it", multi-line examples
with why-comments and tabs, run/edit in place, Related with reasons, member groups, "made
by", trait pages' "already one / make yours one", pick-by-problem on module pages, cost on
every member row, syntax entries, variables named beside costs. 563 entries lack a summary,
example or cost; summaries often start with cost or storage.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
