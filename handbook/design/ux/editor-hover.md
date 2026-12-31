# Hover

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | `plan/next/design/editor/features/hover.md` says what hover *knows*; this says what the reader *sees* |

Hover is the documentation a contestant reads most, because it is the only one that comes to
them. They point at a name mid-thought and want to keep the thought. A good hover answers the
question they had, then the next two they were about to have, without a page change. It is the
reference entry for the thing under the cursor, fitted to this exact use of it.

## What good looks like

A contestant has written `let r = dijkstra(g, from: [(s, 0)])` from memory of C++ and now needs
the distance to `t`. They point at `dijkstra`. In the first second, from the top three lines,
they know it returns `Paths` and that here distances are `Int`. Their eye drops to **Returns**:
`r[v]` is `?Int`, `None` if unreachable. They also see `r.path(v)`, which they would otherwise
have rebuilt by hand from parent pointers. They glance at **Traps**: negative weights. Their
graph has some. **Related** says `bellman_ford (negative weights)`; one click and the hover is
now that function's card. They never opened a docs tab, and the whole detour took fifteen
seconds.

That story sets the bar: the card must be **complete enough to finish the thought** and
**organised enough that each question is one glance away**.

## Who hovers, and what they are asking

Hover serves five different moments. The same card must serve all of them, which is why it is
layered rather than short.

| Moment | The question | Where the answer sits |
|---|---|---|
| Recognising ("what is this?") | What does `tight` do? What type is `r`? | Head: signature + summary |
| Calling ("how do I use it?") | Which argument is the source? What do I pass for weights? | Parameters, Example |
| Receiving ("what do I get back?") | Is it an index or an optional? What fields does it have? How do I print it? | Returns, "Use it as" |
| Trusting ("will it pass?") | What does it cost? Is reading this field free? What traps? | Facts strip |
| Exploring ("is there a better tool?") | Is there a 0/1 version? What handles negative weights? | Related |

A learner asks them in that order. An expert mid-contest jumps straight to one of them. So the
order is fixed, the section labels are always the same words, and each section is findable by
shape (a table, a code block, a one-line strip) before it is read.

## Design principles

1. **Layered, not short.** Three depths in one card: a *glance* (head, always visible, ≤ 3
   lines), a *scan* (labelled sections, each ≤ 6 lines), a *study* (the full entry, one click,
   in the docs side panel). Being verbose is fine; being unorganised is not.
2. **About this use, not the declaration.** Generic names are shown solved (`V = Node`), the
   receiver's real type is named, a default argument that was left out is shown as the value in
   force.
3. **Answers the next question.** A function's card says what its result offers. An optional's
   card says how to unwrap it. A trap's card says what to use instead.
4. **Same words as everywhere else.** The card is the reference entry (`docs-reference.md`),
   re-laid for a small box. Nothing is written twice; a fix to the std doc fixes both.
5. **Nothing internal.** No `T0`, no module paths, no `impl` plumbing, no trait name where a
   plain phrase does ("anything you can index" beats `Indexed<K, T>`, which follows in grey).
6. **Costs are never hidden** (principle "Costs are visible"): every member named in a card
   carries what reading or calling it costs.

## Anatomy of the card

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ HEAD (sticky)                                                                │
│  fn dijkstra(g, from, step = (+), until = …, hashed = false) -> Paths        │  signature, coloured
│  here  V = Node · W = Int · returns Paths<Node, Int, Arc>          std.graph │  this use · where from
│  Shortest distances from each (vertex, start distance) pair, over            │  summary, ≤ 2 lines
│  non-negative weights.                                                       │
├──────────────────────────────────────────────────────────────────────────────┤
│ PARAMETERS                                                                   │  table: name · meaning
│ RETURNS                                                                      │  table: how to read the result
│ EXAMPLE                                               [Copy] [Open in Play]  │  coloured, runs, output shown
│ COST · EMPTY · TRAPS                                                         │  one strip, icons + math
│ RELATED                                                                      │  chips: name (when to use it)
├──────────────────────────────────────────────────────────────────────────────┤
│ FOOT (sticky)   Docs ↗    Source ↗    Pin (Ctrl+K Ctrl+I)                    │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Size.** Width fits content between 360 and 640 px (never wider than the editor). Height up to
60% of the window; the body scrolls, head and foot stay. At rest the card opens showing the
head plus as many sections as fit; it never opens taller than what it has to say.

**Type and colour.**
- Code (signature, example, inline names) is in the editor's font, coloured by the editor's
  grammar and theme (`cpHighlight`), so `fn`, types and strings look exactly as in the buffer.
- Prose is the site's text font, one size smaller than the editor's code.
- Section labels are small caps, muted; they are landmarks, not headings to read.
- Links are the site's link colour and underlined on hover; a linked name inside code keeps its
  syntax colour and gains a dotted underline, so a signature stays readable.
- **Everything that names something is a link.** No name that has an entry appears as plain
  text: every type and std name in the signature, the "here" line, the sections and the prose;
  every field and method row in Returns (to that member); every trait in a bound (to the
  trait's page); every Related item, recipe and guide; an error code (to its page); and the
  footer's Docs and Source. The item's own name in its own card is not a link. A click
  navigates inside the card; Ctrl/Cmd+click opens the docs page.
- The "here" line is muted, with the solved types in type colour.
- The facts strip uses three fixed glyphs (cost ⏱, empty ∅, traps ⚠) so the eye finds "traps"
  without reading. A trap that applies to *this call* (see "This use" below) is tinted warning.

**Line breaks.**
- A signature that fits on one line stays on one line. Otherwise it breaks one parameter per
  line, aligned, with the return type on its own last line; never a mid-type wrap.
- Parameters with defaults that the call did not pass collapse to `name = default`.
- Prose wraps at the card width; each sentence of a multi-fact doc starts a new line when it
  starts a new fact (the std doc's paragraphs are kept).
- Tables never wrap a name column; the meaning column wraps with a hanging indent.
- Code blocks never wrap; they scroll sideways inside their box, with a fade at the edge.

**Math** is rendered (KaTeX's MathML, so it copies as text): \(O((n + m) \log m)\), never TeX
source. Variables are named once under the strip when not obvious ("n vertices, m arcs").

## Worked examples

Every kind of thing a cursor can touch has a card. These twelve are the golden set; each is a
test case (`tests/editor/hover/`, and a browser golden for layout).

### 1. A std function at a call

`dijkstra` in `let r = dijkstra(g, from: [(s, 0)])`:

```text
fn dijkstra(g, from, step = (+), until = v => false, hashed = false) -> Paths
here  V = Node · W = Int · returns Paths<Node, Int, Arc>                 std.graph
Shortest distances from each (vertex, start distance) pair, over non-negative weights.

PARAMETERS
  g       ✓ your g: Graph<Node, (w: Int)>   any graph whose arcs carry a weight `w`,
                                            e.g. Graph.directed(es) over (u:, v:, w:) edges
  from    ✓ [(s, 0)]                        sources with their start distance;
                                            a vertex given twice keeps the smaller
  step    = (+)                             how a path's cost grows by one arc:
                                            + sums weights, max gives the bottleneck path
  until   = never                           stop once a vertex with until(v) is settled;
                                            single target: until: v => v == t
  hashed  = false                           true: hash maps, not dense tables, for
                                            unbounded states such as (Int, Int)

RETURNS  Paths<Node, Int, Arc>: what the search found
  r[v]  or  r.dist[v]   ?Int           field · O(1)       distance; None if unreachable
  r.back[v]             ?(from, via)   field · O(1)       the step before v on a shortest path
  r.path(v)             ?List<Node>    O(path length)     the whole route, source first
  r.iter()              (v, d) …       O(1) per item      reached vertices, nearest first
  r.tight(g)            [Node]List<Arc> O(n + m)          the shortest-path DAG (for counting)

EXAMPLE                                                          [Copy] [Open in Play]
  domain V = 0..3
  let es: [0..3](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 5), (u: 0, v: 2, w: 1), (u: 2, v: 1, w: 2)]
  let r = dijkstra(Graph.directed(es), from: [(V(0), 0)])
  r[1]           // Some(3)        0 → 2 → 1 beats the direct edge of 5
  r.path(V(1))   // Some([0, 2, 1])
  r[2] ?? -1     // 1              print an unreachable vertex as -1
  ▸ 2 more: stop at a target (until) · bottleneck path (step: max)

⏱ O((n + m) log m)   ∅ no sources: every distance is None   ⚠ traps on a weight that makes a path cheaper (negative, under +)
  n vertices, m arcs; binary heap with lazy deletion

RELATED
  bfs (unweighted)  ·  bfs01 (weights 0 or 1)  ·  dial (small integer weights)
  bellman_ford (negative weights)  ·  floyd_warshall (all pairs)
  recipe: shortest path on a grid  ·  guide: graphs

Docs ↗   Source ↗
```

What to notice: the parameter table shows **this call's arguments** in its second column (✓
with what was passed, `=` with the default in force), so "which one did I forget" is answered
by looking. Returns lists the result's members **with their costs**, because the next thing
the user types is `r.`.

### 2. A std type

`Paths` in `fn solve(r: Paths<V, Int, Arc>)`:

```text
struct Paths<V, W, A>                                                    std.graph
What a shortest-path search found: distances, the step back along one shortest path,
and the vertices in the order they were settled.

FIELDS
  dist    [V]?W                field · O(1)    distance to each vertex; None if unreachable
  back    [V]?(from: V, via: A) field · O(1)   the vertex and arc before v; None at a source

READ IT
  p[v]          ?W             O(1)            same as p.dist[v]
  p.path(t)     ?List<V>       O(path length)  one shortest route to t
  p.iter()      (v: V, d: W) … O(1) per item   reached vertices, nearest first
  p.reached()   List<V>        O(1)            just the vertices, same order
  p.tight(g)    [V]List<A>     O(n + m)        arcs on some shortest path
  ▸ all 7 members

MADE BY   bfs · bfs01 · dial · dijkstra · bellman_ford · fixed_cost_paths

EXAMPLE   (as in dijkstra)

⏱ memory O(n): two dense tables over V (hashed: true makes them hash maps)

Docs ↗   Source ↗
```

A type's card leads with *what it holds* and *how to read it*, grouped by the question
(fields, read it, made by), not alphabetically and not by `impl` block.

### 3. A field

`dist` in `r.dist[t]`:

```text
Paths.dist: [V]?W                                   here  [Node]?Int       field · O(1)
The distance to each vertex: Some(d), or None if no source reaches it (or the search
stopped at `until` first).

USE IT AS
  r.dist[t] ?? -1          a default for unreachable
  r[t]                     the same value, shorter
  if let d = r.dist[t]:    only when reachable

ALSO ON Paths   back (the step before v)  ·  path(t)  ·  iter()

Paths ↗
```

A field shows **its own** line and its cost badge in the head. It never shows its struct's
whole doc. A field with no doc of its own still gets type, badge and siblings.

### 4. A method on a value

`path` in `r.path(t)`:

```text
fn Paths.path(self, t: V) -> ?List<V>              here  -> ?List<Node>      on r: Paths<Node, Int, Arc>
The vertices of one shortest path from a source to t, both ends included.
None if t is unreachable; [t] if t is a source.

EXAMPLE
  bfs(g, from: [V(0)]).path(V(3))   // Some([0, 1, 3])

⏱ O(path length)   ∅ unreachable: None   ⚠ never        ties: the first arc that reached each vertex

RELATED   back (one step)  ·  tight (every shortest path)
```

### 5. A local whose type is the news

`best` in `let best = r[t]`:

```text
let best: ?Int                                                      Optional: Some(x) or None
from  r[t]  (Paths.get): None when t is unreachable

USE IT AS
  best ?? -1               a default
  best!                    the value; traps if None
  if let d = best: …       only when present
  best.map(d => d + 1)     transform, keeping None

guide: optionals ↗
```

For a local, the type *is* the content, so the card explains the type's shape in one phrase and
shows the three or four ways to use a value of it. This is the card that prevents
"`?Int` does not implement `Show`".

### 6. A local with a domain-indexed type

`cnt` in `let cnt = [0 for _ in V]`:

```text
let cnt: [V]Int                                        a table with one Int per V (V = 0..n, n from line 3)
index it with a V:   cnt[v]        O(1), no bounds check needed
an Int index needs   cnt[V(i)]     traps if i is outside 0..n

guide: index spaces ↗
```

### 7. A domain

`V` in `domain V = 0..n`:

```text
domain V = 0..n                                               n = read at line 2 (runtime)
A sealed index space: a V is known to be in 0..n, so [V]T needs no bounds checks.

  V(i)          Int → V; traps outside 0..n          v.ord       V → Int
  for v in V    every value, in order                V.len       how many
  [V]T          a table indexed by V

USED BY   g: [V]List<V> (line 5)  ·  dist: [V]?Int (line 9)

guide: index spaces ↗
```

### 8. A user's own function

`solve` in `solve(a, k)`:

```text
fn solve(a: [n]Int, k: Int) -> Int                                         this file, line 4
/// Smallest window with sum ≥ k.                                          (your doc comment)

called 2 times: line 19, line 23            Go to definition (F12)
```

Their own code gets the same head. No sections are invented; if there is no doc comment the
card is two lines, and that is correct.

### 9. An operator or piece of syntax

`??` in `r[t] ?? -1`:

```text
a ?? b                                                                          operator
The value inside a if it is Some, otherwise b. b is only evaluated when needed.
here  ?Int ?? Int  →  Int

  x ?? 0        default               x!          the value, traps if None
  x?.f          f of the value, or None            if let v = x: …

guide: optionals ↗
```

Keywords and annotations (`lends`, `yields`, `@memo`, `var`, `..=`, `?`) each have a card:
one sentence, the form, two or three usages, a guide link. These are the names a C++ user
cannot search for.

### 10. A name in a `use` line

`graph` in `use std.graph.{dijkstra}`:

```text
module std.graph
Graphs as adjacency: building them, searches, shortest paths, components, orderings.

START HERE   Graph.directed / undirected  ·  bfs  ·  dijkstra  ·  topo  ·  scc
PICK BY PROBLEM   unweighted → bfs · weights ≥ 0 → dijkstra · negative → bellman_ford · …

Docs ↗
```

### 11. A literal the checker gave a type

`[(u: 0, v: 1, w: 5)]` or `5` where a `Mod` is expected:

```text
5: Mod<998244353>                       an Int literal, read as a Mod because `ans: Mod` (line 3)
```

One line. It exists so "why did this compile / not overflow" is answerable.

### 12. A name with an error on it

`dist` in `r.dist(t)` (a field called like a function): the diagnostic and the hover are one
card, error first:

```text
✗ `dist` is a field, not a method: index it                              [Fix: r.dist[t]]
──────────────────────────────────────────────────────────────────────────────
Paths.dist: [V]?W            here  [Node]?Int            field · O(1)
The distance to each vertex …
```

The two never appear as two stacked popups with different styles.

## "This use": what the card computes for the call under the cursor

The head and parameter table are specific to the hovered use. Each of these is a small amount
of checker information, and together they are what makes hover feel like it understands the
program:

- **Solved generics**: `here V = Node · W = Int`, as written types.
- **Arguments in force**: per parameter, what was passed or which default applies.
- **Receiver**: `on r: Paths<Node, Int, Arc>` for a method.
- **Provenance** for a local: `from r[t] (Paths.get)`, one step back.
- **Trap relevance**: when the checker can see a documented trap applies or cannot apply
  ("weights are `1..=1e9`: cannot trap"), the strip says so. When it cannot tell, the trap is
  shown plainly.
- **Cost in this program's terms** when sizes are known names: "O((n + m) log m), n = `n`, m =
  `es.len`".

## Interaction

| Action | Result |
|---|---|
| Rest the pointer 300 ms on a name | card opens; moving within the name or into the card keeps it |
| Move away | closes after 200 ms unless the pointer enters the card |
| Ctrl+K Ctrl+I (VS Code's key) | opens the card for the name at the caret; focus moves into it |
| Arrow keys / Tab inside the card | scroll, move between links; Esc returns to the editor |
| Esc inside a call | dismiss signature help, hover and suggestions without moving the caret; pending replies cannot reopen them |
| Edit or move the caret | dismiss an unpinned hover, even during the opening delay; wait for fresh pointer movement before showing another |
| Click a name in the card (a type, a Related chip) | the card *navigates* to that item, with a ← back arrow; the editor is untouched |
| Click Docs ↗ | opens the entry in the docs side panel beside the editor (new tab with Ctrl/Cmd+click); the program is never navigated away from |
| Click Source ↗ / F12 | go to definition (std opens read-only) |
| Hold Ctrl/Cmd over a name in code | underline a resolved definition instead of covering the code with a card; click to follow it |
| Pin | the card stays open, movable, while typing; one pinned card at a time |
| Copy on an example | copies the program; Open in Play opens it in a new playground tab |
| ▸ on a collapsed row | expands in place (more examples, all members) |
| Select text in the card | works; the card does not close on mouse-up |
| Touch | long-press a name; the card opens as a bottom sheet |

Hover never opens while a completion list or signature help is showing, and never covers the
line being edited: it opens above the name if there is room, else below.

## States

| State | What shows |
|---|---|
| Analysis still running | the last good card for that name, with a thin progress line; never a spinner alone |
| First load (compiler downloading) | head only, from the std docs index: "types appear when the compiler has loaded" |
| Code has an unrelated error | the card as normal (hover.md §3: resolution survives) |
| The name itself didn't resolve | the error card (example 12), with the closest names |
| No doc comment | head and "this use" only; no empty sections, no "No documentation" |
| Very long signature or type | folded with `…`; click to expand; full text in Docs |
| Narrow window (< 480 px) | a bottom sheet at full width; tables become stacked rows |
| Reduced motion | no fade or slide |

## Where each line comes from

The card needs nothing written specially for it. Each part is a field of the std doc, which
means the std doc format must carry them (several do not exist yet):

| Card part | Source | Exists today? |
|---|---|---|
| signature, generics | declaration | yes |
| "here" line, arguments in force | checker, at the call | partly (`ty`), not shown |
| summary | first sentence of the doc | yes (not separated from the rest) |
| parameter meanings | a `name:` line per parameter in the doc | **no**: prose only |
| Returns members | the return type's fields and its "read it" methods | **no**: needs a `main:` mark or order on the type |
| example(s), with comments | `example:` facts | yes, but one-line expressions; needs multi-line examples with a "why" comment |
| cost, empty, traps, ties, order | facts | yes |
| variables of the cost ("n vertices") | **no** |
| Related, with "when" | a `see:` fact: `see: bellman_ford (negative weights)` | **no** |
| field docs | `///` on the field | mostly **no** |
| keyword and operator cards | a small table in `spec/` | **no** |
| module "start here" | site/R22 outline | yes |

So the largest part of building this hover is writing those facts for std, under a lint
(site/R26 extended), rather than editor code.

## Writing rules for the content

- The summary is one sentence that could be read aloud to someone who has never seen the item,
  starting with what it gives ("Shortest distances from…"), not with cost, storage or history.
- A parameter's meaning says what to pass in the reader's terms, then one example value.
- An example is a whole small program: setup, the call, two or three results each with a
  comment that says *why* that value. The first example is the most common use; the next ones
  are the options people ask about.
- A Related chip always has its reason in brackets. A bare list of names is not allowed.
- Plain words before our terms: "a table with one Int per V" then `[V]Int`.

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| H1 | Every hover target kind (the twelve above) has a card with its sections in the fixed order | golden per kind in `tests/editor/hover/`; browser golden for layout |
| H2 | No internal names: no `T<digit>`, `_<digit>`, `std.` paths or `.impl` in any card over all of std | sweep test: hover every public std name, grep the output |
| H3 | A field or method shows its own doc, never its parent's | golden (example 3); sweep: a member's card does not contain its parent's summary |
| H4 | Code in a card is coloured with the editor's highlighter | browser test: token spans present in the card's code |
| H5 | Every member named in a card has a cost badge | sweep over std types' cards |
| H6 | Every link in a card resolves, and a member's name never links to another module's item | `links.mjs` over generated hover docs |
| H7 | No raw TeX | sweep: no `\(` or `\text` in rendered cards |
| H8 | The head is ≤ 3 lines and stands alone | lint on summary length; browser golden |
| H9 | The card is ≤ 60% of the window, scrolls inside, opens off the edited line | browser test at 1280×800 and 390×844 |
| H10 | A call's card shows solved generics and arguments in force | golden (example 1) |
| H11 | Every public std function has parameter lines, a multi-line example and a `see:` | doc lint (site/R26 extended), gaps listed and only shrinking |
| H12 | Hover and diagnostic on one name are one card | browser test (example 12) |
| H13 | Keyboard: Ctrl+K Ctrl+I opens, Esc closes, links reachable by Tab | editor-parity browser test |
| H15 | In a card, every name that has a reference entry is a link to it (types, std names, members, traits, related items, error codes) | sweep: hover every std name; each code token that resolves to an entry is inside a link |
| H14 | Hover answers within the latency budget and never flickers on half-typed code | `editor.hover-latency`; browser test typing through a call |

## Prior art: what we take, what we leave

- **rust-analyzer**: signature block first; solved generics; "Go to" actions in the hover. We
  take all three. We leave its wall of unstructured markdown: Rust docs have no fixed
  sections, ours do, so we can lay them out.
- **TypeScript in VS Code**: the type as the program writes it; `@param` lines shown per
  parameter. We take per-parameter docs. We leave its expansion of huge structural types.
- **IntelliJ / Kotlin quick documentation**: a real card with sections, navigation *inside* the
  popup with back/forward, and pinning to a side panel. This is the closest model and the
  source of "the card navigates".
- **Wolfram and Mathematica docs, cppreference**: every entry ends in "See also" with
  neighbours by problem. Source of Related chips with reasons.
- **Elm's and Roc's editors**: plain-language type explanations. Source of the "Use it as"
  block on values.
- **Xcode Quick Help**: fixed labelled sections (Summary, Declaration, Parameters, Returns,
  Discussion). Source of fixed labels as landmarks.
- **Left out on purpose**: inline type hints for every local (noise in contest code;
  a setting, off by default), and AI-written summaries (docs must be the checked std text).

## Second pass: journeys we missed, and further improvements

The first pass designed hover for someone writing a call. A second look at when people point
at code finds five more journeys and a set of improvements.

### Journeys the first pass missed

| Journey | Who and when | What the card must add |
|---|---|---|
| **Debugging after a run** | sample 2 failed; the user points at `dist` to see what it held | a **Last run** section: the value (or first/last few items and the length) of this name when the selected test case finished or trapped; "not reached" if the line never ran |
| **Reading code you didn't write** | a shared solution, a recipe, a model solution, an editorial | hover works wherever code is shown (docs blocks, error cards, shared programs, Learn), not only in the editor; one component, same card |
| **Part of an expression** | "what is `xs.sorted().dedup()` at this point?" | hovering a `.` or a selected sub-expression shows the type (and last-run value) of the chain up to there |
| **Revising** | the DP needs a dimension; "who else uses this?" | for the user's own names: "used 4 times" with a list to jump to, and Rename in the footer |
| **Sizing** | "will this overflow / fit the limit?" | for an `Int` value: its declared or inferred range and width; for a call: the cost with the problem's n substituted when limits are known ("≈ 3·10⁶ steps at n = 2·10⁵") |
| **Coming back** | "what was that function I looked at?" | a "recently viewed" list in the card's back menu, kept for the session |

### Further improvements

1. **Insert from the card.** The Example has "Insert call": it writes the call skeleton at the
   caret with tab stops and the import. Exploring should end in code, not retyping.
2. **Depth that adapts.** The first time an item is hovered the card opens full; after the
   user has seen it (or by setting), it opens compact with the sections folded. A learner
   needs the lesson once; a contestant needs the reminder fast. Shift while hovering flips it.
3. **A loop variable says what the loop does**: `for (v, d) in r` shows the element type, the
   order ("nearest first") and the count if known.
4. **A constant shows its value**; a `domain` shows its size once known at run time.
5. **Moving to the card never loses it.** The pointer may cross other tokens on the way; the
   card stays while the pointer heads toward it (a "safe triangle"), and a 300 ms rest opens,
   so sweeping the mouse across code opens nothing.
6. **Never hides what you're reading.** The card opens above when the code below is the
   call's arguments, and never covers the hovered line or the active signature strip.
7. **Compare.** From Related, "compare with `bfs01`" shows the two cards' facts side by side
   (weights allowed, cost, returns).
8. **Report a doc problem** from the card's footer menu, pre-filled with the item; a card
   someone found confusing is the cheapest polish finding there is.
9. **Usage in the wild.** "Used in 37 corpus solutions ↗" links to real ported problems that
   call the item, as examples beyond the docs.

### New rules

| # | Rule | Check |
|---|---|---|
| H16 | The same card component serves the editor, docs code blocks, error cards and shared programs | browser test hovering a name on each |
| H17 | After a run, hovering a local shows its last value for the selected case, or "not reached" | browser test on a fixed program and input |
| H18 | Hovering a `.` or a selection shows the type of the expression up to there | API test over chains |
| H19 | Sweeping the pointer across a line opens no card; heading into an open card keeps it | browser test with pointer paths |

## Open questions for Ryan

1. **Default depth**: open with all sections (proposed, scrolls) or head + collapsed section
   titles that expand on click? A setting either way (`site-settings.md`).
2. **"This use" trap relevance** ("cannot trap here") needs the checker's range facts in
   hover. Worth it now, or after the content sections land?

## Gap from today (2026-12-31)

Hover and completion share a structured card with solved types when known, parameters,
fields, costs, examples and related entries. Follow a linked std name inside the card;
Back restores the caller's solved types and scroll. Use Docs or Ctrl/Cmd-click to open
the reference separately. Inlay type hints are an opt-in editor setting.

- No sticky head, pin, keyboard-only entry point or phone bottom sheet.
- No full "this use" analysis, arguments in force, receiver or provenance.
- The new doc sections are not yet filled out across std.
- No keyword, operator, domain, literal or module cards beyond a title.
- Hover and diagnostics are separate popups.
- No sweep tests (H2, H3, H5, H7) and no layout goldens.

## Changes

- 2026-12-31: first written; rewritten the same day in depth after Ryan's review ("we can
  think way deeper"): moments, anatomy, twelve cards, "this use", interaction, states,
  sources, checks.
