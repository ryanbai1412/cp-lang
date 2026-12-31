# Completion and auto-import

| | |
|---|---|
| Kind | Design (target) |
| Owner | site, tools |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Semantics | `plan/next/design/editor/features/complete.md` says what is offered and in what order; this says what the list looks like and how it behaves |

Completion is how a contestant discovers the library without leaving the line. In a new
language it does two jobs at once: it saves keystrokes for names they know, and it is the menu
for names they don't. The second job matters more here, because nobody arrives knowing that a
shortest-path result has `path(t)` or that `lower_bound` is called `first_ge`.

## What good looks like

A contestant types `r.` after `let r = dijkstra(...)`. Before they type another letter they can
see what a `Paths` gives them: two fields marked free to read, then the methods, each with what
it returns and what it costs, most useful first. They arrow to `path`, and the panel beside the
list shows its card with an example. Enter writes `r.path()` with the cursor inside, and signature help takes over.

Later they type `lower_b` out of habit. The list shows `first_ge` with "C++ lower_bound" beside
it. Enter writes `first_ge` and adds the import. They did not search, did not open docs, and
learned the name for next time.

## Who completes, and what they are asking

| Moment | The question | What must be true |
|---|---|---|
| Known name, save typing | "finish `partition_po…`" | prefix match first, Enter accepts, no popup lag |
| Browsing a value | "what can I do with `r`?" | the list is a readable menu: grouped, typed, costed |
| Known in another language | "where is `lower_bound` / `push_back` / `Counter`?" | foreign names find ours and teach the name |
| Choosing between similar things | "`sort` or `sorted`? `count` or `count_by`?" | each row says the difference in a few words |
| Writing a shape, not a name | "`for i in 0..n:`, read n ints, a struct" | snippets for the handful of contest shapes |
| Fixing an import | "I typed `two_color`, where is it?" | auto-import on accept, visible in the row |

## Design principles

1. **A menu, not just a filter.** With nothing typed after `.`, the list is the type's
   reference in miniature: fields, then its own methods by usefulness, then what every sequence
   has. Each row is a full sentence of information: kind, name, type, cost, what it does.
2. **Only what compiles** (decision 513; complete.md §5): every row is legal here.
3. **Teach while completing**: foreign names map to ours and say so; a row that differs subtly
   from its neighbour says how.
4. **Costs at the point of choice**: the cost badge is in the row, not only in the docs,
   because this is where `xs.contains(x)` in a loop gets chosen.
5. **Never in the way**: no popup in numbers, strings, comments, or after a binder name being
   declared; typing through the list never changes what was typed unless Tab/Enter is pressed.
6. **One card**: the side panel is the hover card (`editor-hover.md`), not a second design.

## Anatomy

```text
 r.pa│
┌─────────────────────────────────────────────────────────────────────────┐┌─────────────────────────────┐
│ ▣ path(t)     ?List<Node>     O(path length)   one shortest route to t  ││ fn Paths.path(self, t: V)   │
│ ▣ partition…                                                            ││   -> ?List<V>               │
├─ fields ────────────────────────────────────────────────────────────────┤│ The vertices of one shortest│
│ ▪ dist        [Node]?Int      field · O(1)     distance to each vertex  ││ path from a source to t …   │
│ ▪ back        [Node]?(from, via) field · O(1)  the step before v        ││                             │
├─ Paths ─────────────────────────────────────────────────────────────────┤│ EXAMPLE                     │
│ ▣ iter()      (v, d) …        O(1) per item    reached, nearest first   ││  bfs(g, from: [V(0)])       │
│ ▣ tight(g)    [Node]List<Arc> O(n + m)         shortest-path DAG        ││    .path(V(3)) // Some([…]) │
└─────────────────────────────────────────────────────────────────────────┘└─────────────────────────────┘
   icon name      result type      cost             what it does                the selected row's card
```

**Columns.** Icon (kind: field ▪, method ▣, function ƒ, type T, domain D, keyword, snippet ⟐,
module), name with the matched letters bold, result type as written and solved for this
receiver, cost badge, a ≤ 6-word gloss. On a narrow editor the gloss drops first, then the cost
moves to the card, never the type.

**Groups** appear only when nothing or one letter is typed (browsing). Once the user types
two or more letters the list is flat, best match first, because they are now filtering.
Group order after `.`: best matches for the expected type, fields, the type's own methods,
methods from what it is (sequence, iterable), operators-by-name last and collapsed
("12 more from Eq, Ord, Show ▸").

**Colour.** Names take the editor's syntax colour for their kind; types are type-coloured;
cost badges are muted, except a cost at or above O(n) inside a loop body, which is tinted
(a hint, not a warning). The card follows `editor-hover.md`.

**Size.** At most 10 rows visible, scrolls; the card sits to the right, or below when there
is no room, and never covers the line being typed.

## Worked examples

### 1. Browsing a value: `r.` on a `Paths`

As drawn above. What to notice: fields come first and say "field · O(1)"; `eq`, `show`,
`clone` are folded away; `path` leads when the surrounding code expects a list.

### 2. Known name: `xs.so`

```text
 ▣ sort()        ()           O(n log n)    sort in place, ascending
 ▣ sorted()      List<Int>    O(n log n)    a sorted copy; xs unchanged
 ▣ sort_by(key)  ()           O(n log n)    in place, by key(x); x => -x for descending
```

The glosses exist to answer "which one": in place or copy, and how to get descending.

### 3. Foreign name: `xs.push_b`, `lower_b`, `cnt.most_c`

```text
 ▣ push(x)       ()        O(1) amortized    C++ push_back · append x
```
```text
 ƒ first_ge(xs, x)   ?D    O(log n)   C++ lower_bound · Python bisect_left    + use std.seq
 ƒ first_gt(xs, x)   ?D    O(log n)   C++ upper_bound · Python bisect_right   + use std.seq
```

The alias is shown in the row so the user sees why it matched and learns our name. Accepting
inserts ours. When semantics differ, the card's first line says so ("returns `?D`, a position
or None, not an end iterator").

### 4. Auto-import: `two_co` at a statement start

```text
 ƒ two_color(g)   ?[V]Bool   O(n + m)   2-colour a graph, None on an odd cycle   + use std.graph
```

Accepting adds `two_color` to an existing `use std.graph.{...}` (sorted), or adds the line
after the last `use`. The edit is one undo step with the insertion. `+ use std.graph` is always
shown before accepting.

### 5. Expected type drives the order: `let d: Int = r.`

`r[t]`-like members that give `?Int` are not first, since they do not fit; what gives an `Int`
ranks up, and optionals show the one-step fix as a postfix row:

```text
 ▪ dist[…] ?? …   Int    field · O(1)    distance with a default     (snippet)
```

### 6. Arguments by name: `dijkstra(g, from: [(s, 0)], un`

```text
 ⟐ until:    V -> Bool   stop once a vertex with until(v) is settled
 ⟐ hashed:   Bool        hash maps instead of dense tables
```

Inside a call, parameters not yet passed are offered by name with their one-line meaning
(the same line signature help shows).

### 7. `use std.` and `use std.graph.{`

```text
 module graph     graphs: build, search, shortest paths, components
 module segtree   range queries with point or range updates
 module seq       sorting, searching and scanning sequences
```

Modules show their one-line purpose; inside `{`, the module's public names with kind and
gloss, already-imported ones marked ✓.

### 8. Statement start: shapes

```text
 ⟐ for i in 0..n:         loop over a range
 ⟐ let n = read<Int>()    read one value
 ⟐ let a = read<[n]Int>() read n values
 ⟐ fn name(args) -> T:    function
```

A small fixed set (about a dozen) of contest shapes, after locals and before std names.

### 9. A type position: `let a: [`, `fn f(g: `

Domains and type parameters in scope first, then types, each with what it is
("domain V = 0..n", "struct Paths<V, W, A>").

### 10. A `match` arm or enum value

Variants not yet covered, in declaration order, with their payload shape; one row "all
remaining arms" that inserts them.

### 11. Postfix on a value: `r[t].`

```text
 ?? default      Int       use a default when None
 !               Int       the value; traps if None
 if let …        ⟐         bind it when present
```

For an optional, the unwrap forms are first: this is where a C++ user learns them.

### 12. Nothing to offer

Inside a string, comment or number: no popup, and Ctrl+Space shows "no completions here" in
the status bar. On a receiver whose type is an error: "can't complete: `r` has an error (line
4)" as a single disabled row linking to the error, never an empty box and never all of std.

## Behaviour

| Action | Result |
|---|---|
| Type an identifier character | list opens after the first letter at a value position; immediately after `.` |
| Ctrl+Space | opens (or toggles the card) anywhere |
| ↑ ↓, PgUp/PgDn | move; the card follows after 150 ms |
| Enter or Tab | accept per [key ownership](editor-editing.md#who-gets-the-key); Tab-only is an option for people who want Enter to be newline |
| `(` `.` `,` while a row is selected | type normally, never commit a suggestion implicitly |
| Esc | closes; typing continues to work as if no list existed |
| Accept a method | insert `xs.push(│)` with signature help, or `xs.sort()│` if an overload takes no required arguments; `│` is the cursor |
| Type `)` at the inserted closing parenthesis | step over it; an outer call's closing parenthesis stays put |
| Complete a method before an argument list | reuse the list without overwriting its arguments |
| Accept a field, getter or bare name | insert the name only; `xs.len` stays `xs.len` and a function can be passed as a value |
| Accept a snippet | tab stops; Tab moves, Esc leaves them |
| Enter on a fully typed name | newline if acceptance would change nothing; still apply an import, method call or snippet expansion |

**Insert method parentheses** is on by default. Turn it off in editor settings for
name-only completion. Undo reverts the entire completion in one step.

**Ranking as the user sees it** (complete.md §3 is the rule): exact prefix, then what fits the
expected type, then what this file already uses, then fields and getters, own methods, shared
methods, operator methods. Fuzzy matches (`dijk` → `dijkstra`, `pp` → `partition_point`) rank
below prefix matches. Aliases rank as if the alias were the name, below an exact real name.

## States

| State | What shows |
|---|---|
| Analysis running | the previous list filtered locally, updated in place when the answer arrives; no flicker, selection kept |
| Compiler still loading | names from the std docs index (no types solved), marked "loading types" |
| No match | list closes; no "No suggestions" box while typing |
| > 200 candidates | top 200 and "type to narrow" |
| Narrow window | list full width, card below on demand (Ctrl+Space) |
| Touch | rows are tap targets; the card opens on the ⓘ at the row's end |

## Where each part comes from

| Row part | Source | Exists today? |
|---|---|---|
| name, kind, legality, order | checker (`complete`) | yes |
| solved result type | checker | partly (`detail`) |
| cost badge | `cost:` fact; "field" from the declaration | **no** (not in the row) |
| gloss | a ≤ 6-word `short:` per item, else the summary's first clause | **no** |
| alias | `spec/lib/inventory.md` rows | exists for search, **not** completion |
| groups | checker's standing (field, own, shared, operator) | computed, **not** shown |
| snippets | a fixed table | a few |
| card | hover card | plain doc text |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| C1 | Every row is legal at the cursor | `api.complete-legal` (exists) |
| C2 | The name the author typed next is offered, median rank ≤ 3 | `corpus.completion-replay` (exists, floors) |
| C3 | Every member row has a result type and a cost badge; fields read "field · O(1)" | sweep: complete after `.` on every public std type |
| C4 | Every idiom-table row completes to its CP Lang item, labelled with the alias | generated test from `inventory.md` |
| C5 | Every public std name auto-imports with a merged, sorted `use`, one undo step | browser test over a sample + API test over all |
| C6 | No popup in strings, comments, numbers, binder names | golden cursor cases |
| C7 | Operator-trait methods never lead a list | golden (exists as ranking rule) |
| C8 | Keys behave as VS Code's (table above) | `editor-parity.mjs` |
| C9 | The list never flickers or loses the selection while typing | browser test typing `r.pa` with a slow analysis |
| C10 | Optional receivers offer `??`, `!`, `if let` first | golden |
| C11 | Unpassed parameters are offered by name inside a call | golden |
| C12 | Latency within budget | `editor.complete-latency` |

## Prior art: what we take, what we leave

- **rust-analyzer**: flyimport, postfix completions, expected-type ranking. All taken.
- **IntelliJ**: groups by where a member comes from, bold for own members, "smart" completion
  filtered by expected type. Source of groups and expected-type first.
- **VS Code TypeScript**: import source shown in the row. Taken (`+ use std.graph`).
- **Fish shell, Raycast**: each row carries a short description. Source of the gloss.
- **cppreference / C++ muscle memory**: the reason for aliases; no other language server maps
  foreign names, and it is the cheapest teaching tool we have.
- **Left out**: AI multi-line suggestions (contest rules and trust), and completing in
  comments.

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What completion must do |
|---|---|---|
| **After accepting** | the user chose an explicit call snippet for `dijkstra` | the snippet has tab stops for required arguments, signature help opens, Tab moves to the next argument and the cursor ends after `)` |
| **Building a chain** | `xs.sorted().` `.dedup().` | typing `.` after a completed call opens a menu for the new type, with no flicker between |
| **Writing a lambda** | `until: ` or `.map(` | offers the lambda's shape from the expected type, with named parameters taken from the docs: `(v, d) => ` |
| **Record and tuple fields** | `(u: 0, v: 1, ` / `e.` on `(u, v, w)` | offers the remaining field names in a literal, and the fields of a record value |
| **Misspelling** | `dijsktra`, `frist_ge` | typo-tolerant matching, ranked below exact and prefix matches |
| **Initials** | `fge`, `bf` | subsequence and word-initial matching (`f`irst_`g`e), as in VS Code |
| **Repeating yourself** | the fifth `read<Int>()` in this file | names accepted recently in this file rank up within their group |
| **Naming things** | `let ` + nothing typed, right side known | no menu; but after `let d` with `= r.dist[t]` already there, nothing is offered: names are the user's |
| **Reading input** | `let a: [n]Int = ` | offers `read()` forms that produce the annotated type first |
| **Filling a `match`** | `match x:` | "all arms" inserts every case of the enum or optional |
| **Wanting more than the menu** | "what else is in this module?" | a last row "Browse std.graph…" opens the module's pick-by-problem table in the side panel |

### Further improvements

1. **Ghost text for the obvious.** When one candidate is far ahead (a unique prefix of a local,
   the only field of the expected type), show it inline in grey; Tab takes it. The menu is
   for choosing, and often there is nothing to choose.
2. **The side card is the hover card.** The selected row's detail panel is the same component
   as hover, in its compact form, so the example and the cost are one glance away.
3. **Deprecated and renamed names** appear struck through at the bottom with "renamed to
   `root`"; accepting one inserts the new name.
4. **Postfix forms on any value**: `.print`, `.for`, `.if`, `.let` rewrite `expr.for` into
   `for x in expr:`, as in IntelliJ; listed last, under a "rewrite" label.
5. **Punctuation stays literal**. Enter on an untouched automatic menu after
   `.` inserts a newline, never a surprise completion.
6. **Annotations and attributes**: after `@`, the list of annotations with what each does.
7. **Cost-aware warning in the row.** A row whose cost is linear or worse inside a loop the
   checker can see is marked "O(n) in a loop", the moment the choice is made.
8. **Quiet mode** (a setting, on in the Contest preset): no menu until two characters or `.`,
   no side card unless asked.

### New rules

| # | Rule | Check |
|---|---|---|
| C13 | An explicit call snippet has tab stops and opens signature help; a function name alone remains a value | browser test |
| C14 | Typo and initials queries find the intended name within the top 3 | replay over generated one-edit typos and initials of std names |
| C15 | Enter after a bare dot on an untouched automatic menu, or on a no-op proposal, inserts a newline | browser test |
| C16 | A lambda-typed argument offers a lambda with the documented parameter names | API test over std functions taking lambdas |

## Open questions for Ryan

1. **Punctuation**: keep literal input even after explicitly choosing a row? Proposed: yes.
2. **Cost tint in loops** (a row costing O(n) inside a loop is tinted): helpful or noisy?
3. **Snippets set**: which dozen shapes? I propose reading (one value, n values, a grid),
   `for`, `while`, `fn`, `struct`, multitest `for _ in 0..read<Int>():`, `@memo fn`.

## Gap from today (2026-12-31)

Built: legal members, locals, module names, `use std.` modules and names, std auto-import
in expressions after two letters; rows with the result type, the cost (`field · O(1)` for a field) and a
gloss; the hover card beside the selected row; another library's name (C++, Java, Python,
from `spec/lib/inventory.md`) offering ours, member or module-level, the row saying whose
name it was. A foreign name matches by its last
segment (`modPow`, not `BigInteger`), and only the item a row spells, not the type it is called
on. Not built: groups, expected-type postfix rows, named-argument rows, snippets
beyond a few, the error-receiver row, the loading state. Type and trait positions
need the same import path without hiding local names. The current no-op Enter
guard covers a sole plain completion, not all the [target cases](editor-editing.md#enter-is-not-a-race).

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
