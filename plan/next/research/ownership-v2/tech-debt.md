# Checker and ownership: tech debt and paydown order

Status: research, 2027-01-02. Not a decision. Companion to
`bindings.md` (the language rule) and `rfc-0005-code.md` (the code design).

## What was read

Every `.rs` file of `crates/cpl-own` (33 files, 8,841 lines) and
`crates/cpl-check` (111 files, 36,761 lines) was read in full, with notes
per file. Lowering, link and the optimizer were read only where these two
crates hand them a decision.

## Summary

The hidden copies are not an optimizer problem. They come from five debts,
and all five have the same shape: a fact is known at one point, is not
written down, and is guessed again later from the shape of the code.

| # | Debt | Where | What it costs |
|---|---|---|---|
| D1 | The typed tree has no notion of a place | checker | 29 sites copy a heap place to read it |
| D2 | The passing mode is known and dropped | checker to ownership | ownership re-derives it; generated calls pass everything by value |
| D3 | Ownership checks, then returns only errors | `cpl-own` check | lowering decides every read again |
| D4 | Lowering copies by default and recovers views by shape | `cpl-own` lower | every read outside a recognised shape is a deep copy |
| D5 | Lends are recorded in types | `cpl-own` lend, link | instances are keyed by ownership; 1,600 lines of marking |

Decision 767 (a deep copy only where `.clone()` is written) is the rule.
D3 and D4 are why the code does the opposite. D1 and D2 are why fixing D3
and D4 alone would still leave copies: the checker builds trees that ask
for them.

## Measurements

Main, before any prototype change. Each program only reads its data, so a
naive C++ version copies nothing. Counts are deep-copy sites in the whole
program, after ownership lowering and after the optimizer. `print(3)`
alone is 1 and 0.

| Program | After lowering | After optimizer |
|---|---|---|
| `print(p)`, `p` a struct of `Str` and `List<Int>` | 9 | 4 |
| `match a[i]: Ask(s, k) => s.len + k` | 4 | 2 |
| `let (s, xs) = a[i]`, parts only read | 6 | 1 |
| `let q = p with name: "z"` | 3 | 1 |
| `names[i] > names[b]` | 2 | 1 |
| `p == q` (derived) | 3 | 0 |

### Corpus attribution (P0, done)

The copy counter now names the compiler temporary a made copy fills or
reads. On the 828 corpus ports that compile, on main:

| | After lowering | After optimizer |
|---|---:|---:|
| All compiler-made copy sites | 7,247 | 2,742 |
| Through a named checker temporary | 632 | 409 |
| No temporary involved | 6,615 | 2,333 |

By temporary, after the optimizer: `$widen` 229 (widening a struct's fn
fields, `unify.rs`), `$opt` 94 (`match`, `if let`, `??` on a place),
`$parts` 65 (tuple patterns), `$item` 11, `$cell` 7, three others 1 each.

The 2,333 with no temporary, by what takes the copy and where it comes
from:

| Copies | Taken by | Source |
|---:|---|---|
| 573 | building a struct, union or closure | part of an owned or `mut` parameter |
| 559 | binding a local | part of a local |
| 382 | building | part of a read-lent parameter |
| 247 | binding a local | part of a read-lent parameter |
| 118 | a by-value argument | a whole read-lent parameter |
| 109 | building | a whole read-lent parameter |
| 345 | other | |

What this says:

- **The hoist family is about 15% of what is left** (409 of 2,742), and
  two sites (`$widen`, `$opt`) are most of it. Several temporaries in the
  catalogue below (`$recv`, `$enum`, `$q`, `$lhs`) produce no copies the
  optimizer fails to remove on this corpus.
- **The other 85% is D3 and D4**: a part of a parameter or local is read
  into a binding or a value being built, nobody decided the read, and
  lowering copied. The 955 "building from part of a parameter" sites
  include the checker's take-apart-and-rebuild forms that use no
  temporary; the counter cannot yet tell those from a written
  `P(a.x, a.y)`.
- `print` is visible on its own: the `write_all` family is about 300 of
  the 2,333.

## D1. The typed tree has no notion of a place

A typed expression is a kind, a type and a span. Whether it names
storage (`b`, `b.f`, `b[i]`, a payload) or computes a fresh value is not
recorded. Each helper that needs to know asks its own question.

The P2 inventory in `steps/P2.md` distinguishes a storage root from
a repeatable read, a capture, and a syntax probe. Several helpers
walk the same projection chain. Others intentionally require a bare
name so that indices and checks run just once.

The 29 copy sites fall into two families.

**Hoisting a place into a temporary** (to keep evaluation order, or to
use a value twice). The temporary owns, so a heap place is copied into it.

| Site | Temporary |
|---|---|
| `call.rs hold_receiver`, `args` | `$recv`, `$arg` |
| `call/jagged.rs check_jagged` | row temporaries |
| `expr.rs` comparisons | `$lhs`, `$link` |
| `counted.rs own_domain`, `count_of` | `$listed`, `$counted` |
| `recipe.rs recipe_arg`, `compare_walk` | `$arg`, `$lhs` |
| `lambda/forward.rs bound_method` | `$receiver` |
| `variants.rs enum_tag`, `synth.rs variant_each` | `$enum` |
| `question.rs question` (`x?`) | `$q` |
| `alphabet.rs spelled_as` | `$spelled` |
| `unify.rs held`, used by `match`, `if let`, `??` | `$held` |
| indexed and cell stores, `??=` as a value, swaps | `TK::Owned` |

`x?` and `x!` show the inconsistency: `x!` yields the payload place
itself, `x?` binds the whole optional first.

**Taking a value apart and rebuilding it.** The whole is bound to a
temporary and each part is read back as an owned value.

| Site | Form |
|---|---|
| `stmt.rs let_parts`, `resolve.rs bind_header` | tuple and record patterns, also on parameters |
| `domain.rs domain_let` | `let (domain N, i) = e` |
| `unify.rs held_parts`, `widen_struct` | tuple coercion, widening fn fields |
| `fields.rs at_field`, `fields_ctor`, `hold_values` | `for (x, y) in fields(a, b)` |
| `getter.rs record_getter`, relabelling | tuple as record |
| `variants.rs record_update` | `p with f: v` |
| `synth.rs` `Without`, `pack_fields` | derived methods, `print` of a struct |
| `expr.rs coalesce`, `opened` | optional payloads |

Two sites are not in either family and need a language answer:

- **`@memo` fn returning a heap value** (`memo.rs`). The table and the
  caller both need the value, so it is copied on a miss and again on a hit.
- **A constructor used as a fn value** (`targs.rs constructor_value`).
  It becomes a lambda `(a, b) => P(a, b)`. A lambda parameter has no
  owning mode, so each heap argument is copied into the struct.

**Fix.** One classification on the typed tree gives the storage root.
Keep evaluation order distinct from ownership. One helper for hoists: binding a place to a temporary is a read lend, binding a value
owns it. Reading a part of a temporary that is not read again is a move
of that part. Ownership then needs moves out of a field or payload, which
lowering lacks today (it moves whole variables only).

`match` needs nothing of its own. It already goes through `held`, and
each arm binds names as projections of the held scrutinee.

## D2. The passing mode is known and dropped

A parameter is declared read-lent, `mut`, or owning (`var`).
`formal.rs` records all three. The typed argument has two cases, value
and `mut`. Ownership looks the third up again from the callee.

Calls the checker writes itself lose more. `marked.rs marked_call_with`,
`from_op.rs trait_dispatch` and the `@memo` wrapper pass every argument
as a value, including a `mut` parameter being forwarded. A fn type spells
`mut` parameters and cannot spell an owning one.

Every value that flows into a destination already goes through one
function, `coerce(value, type, why)`, and `why` names the destination:
parameter `k` of fn `f`, a receiver, a field, an assigned place, a
result, a list element. That is the classification ownership needs. It is
used only for diagnostic text.

Receivers are the worst case. `a[i].push(x)` is checked as a read, rolled
back, and checked again as a lent place. Three mode flags steer it, they
are part of the checker's global state, and they are compared by source
position. The explicit index-operator call picks its read or lend method
the same way (`lookup.rs index_pair`).

**Fix.** The typed argument carries the three modes. Generated calls go
through the same constructor as written ones. The receiver is checked
once as a place and the mode is chosen from the member found.

## D3. Ownership checks, then returns only errors

The generic check runs three walks per body: moves, loans, conflicts.
The move walk computes every move and logs it. The loan walk knows what
each binding borrows. Both return diagnostics and nothing else.

"Is this binding lent" is answered by five sources, "is this the last
use" by four, and a call argument is decided at five points. Inside the
loan walk, `let s = t.name` is lent in one set (it cannot be written
through) and owns nothing in another (writes to `t` are not tracked).
Lowering copies because of the second.

The three walks use three join disciplines and two path models. No test
asserts that the move walk and the loan walk agree.

**Fix.** One analysis built on the loan walk's model (it is the most
complete encoding of the spec and composes through signatures), with the
move walk's branch and loop handling folded in. One kind per variable at
each point: owned, lent from given sources, or mixed. Its output is the
body with every read resolved, plus the per-variable kinds.

## D4. Lowering copies by default and recovers views by shape

Lowering turns every read nobody decided into a deep copy. Views and
moves are then recovered by matching shapes: bound once, used in the same
block, rooted at a parameter, a whole variable at its last read, the swap
idiom. Two later steps turn a view back into a copy. A variable's release
is one yes-or-no per function, so a variable owned on only some paths
forces a copy.

The optimizer then has about 5,600 lines of C++-only passes whose job is
to undo copies that ownership materialised.

**Fix.** Once D3 returns resolved bodies, lowering has no ownership
decision left. It keeps layout and release placement, and gains the
hidden flag for mixed variables (approved). The unresolved-read arm in
the emitter is deleted, so a missed decision fails a verifier instead of
becoming a copy.

## D5. Lends are recorded in types

Decision 766 says a lend is a fact about a binding. The code wraps types
in a lent marker, adds hidden type arguments to structs to say which
fields are borrowed, and copies a function body per borrowed shape of
its arguments. Link keys instances on those marks. Every call reference
in the checker's own output already has a slot for the lent shape.

Instance identity today is fn, type arguments, context copy (`with`
frames), `?mut` twin, and lent shape. The last is the only one that is
an ownership fact.

**Fix.** Remove the marks. This has one open design question: how a list
of borrowed rows, or a struct holding a lent field (R05.7.2), is
represented once its type no longer says so. It must be answered before
this step starts.

## Smaller debts

- **Walkers.** The checker has one shared read-only visitor and one
  hand-written mutable walk. `cpl-own` has about 20 hand-written walks
  and no shared one, which is why an IR change touches 160 sites there.
- **Three capture analyses.** The lambda's facts, a free-variable walk
  for nested fns, and a scan of names as text for `@memo`.
- **Text matching.** The extent of `let p = mut a[i]` is "up to the last
  statement that mentions `p`", found by name. Top-level values are loaded
  by scanning identifier tokens.
- **A fourth ownership-like analysis.** Whether a callee grows its
  argument decides, in the checker, whether a view may fill the value.
- **Overlap checked twice.** The checker has its own slice-overlap
  analysis beside the ownership crate's.
- **Discarded trials leave locals.** A rolled-back check keeps its
  temporaries in the locals table as dead slots.
- **Nested fns cannot return a lend.**
- **Globals.** Every top-level variable is a global, including loop
  variables of top-level loops, and a heap global or library const read
  whole is a copy.
- **Tests.** `cpl-own` has three unit tests. Everything else is
  conformance cases.

## Paydown order

Each step lands green on its own and has a gate that is a number.

| Step | Change | Gate |
|---|---|---|
| P0 | Copy counter names the compiler temporary behind each copy (done) | attribution table above |
| P1 | Shared IR visitor in `cpl-own` (checker visitor deferred to its first use in P2) | byte-identical C++ on 869 ports |
| P2 | Typed tree: storage roots and holds. Three argument modes through generic IR (D1, D2) | byte-identical C++; one typed storage-root query |
| P3 | Hoists of places become lends; `x?` and tag reads use the place | hoist-family sites at 0 in the counter; 0 corpus ports rejected |
| P4 | One ownership analysis replaces the three walks (D3). No shadow run in the compiler: builds before and after are compared offline | empty diff of diagnostics and of the ownership decision log on 869 ports and the conformance cases |
| P5 | Ownership returns resolved bodies; moves out of fields and payloads | rebuild-family sites at 0 |
| P6 | Lowering consumes decisions; mixed-variable flag; delete recovery (D4) | compiler-made copies at 0; verifier on |
| P7 | Remove lend marks from types and link keys (D5); a representation beside the type joins the instance key | instance count not higher; compile time not higher |
| P8 | Delete optimizer passes that no longer fire | each pass at 0 hits on the corpus before deletion |
| P9 | Generator and index-view special cases folded into the analysis, or each justified in writing with a test | special-case sites counted before and after |
| P10 | Closure-call expansion moves out of release placement into link | byte-identical C++ |
| P11 | Unit tests of the analysis: one per rule of the spec's ownership chapter, on small IR bodies | every R05 rule cites a unit test |
| P12 | Measure ownership's share of compile time on the corpus; fix what the profile shows | share recorded; not higher than before P4 |

P2 and P3 come first because they are in the checker, are small, and
P4 to P6 cannot remove their copies: lowering cannot lend a temporary
the checker declared as owning. Their direct yield is bounded by the
measurement above, about 409 of 2,742. The bulk falls at P5 and P6.

P5 resolves reads per return edge. P6 must carry an ownership flag
across a call when both a borrowed and a fresh result can reach its
caller (research/R1.md). The result ABI therefore needs a design at
R4. P4 through P6 use the existing marking facts for loans stored in
values (research/R2.md). P7 takes over production of the lend summary
and call representations as it removes marking. Representation travels
beside the type and joins the instance key (RUNBOOK.md).

P9 to P12 are the ownership debts that cause no copies. With them, no
debt found in the read of `cpl-own` is left. The checker items under
"Smaller debts" are not covered by any step yet.

**No step adds debt.** Each step deletes what it replaces in the same
commit, adds no second code path, and raises no architecture allowance.

## Open questions

1. `p with f: v` while `p` stays in use: an error asking for
   `p.clone() with ...`, or a defined copying form?
2. A `@memo` fn returning a heap value: return a lend of the table cell?
   Today a `lends` result disables memoisation.
3. Fn values: should a fn type be able to say a parameter is owning? A
   constructor used as a value needs it.
4. Representation of aggregates holding lends once marks leave types (P7).
   Answered: a representation beside the type; see RUNBOOK.md.
5. `let ys = b`: the working proposal is a read lend unless this is
   the last use of an owned local and no live loan blocks the move.
   See `bindings.md` for the edit that changes a previously valid push.
6. `match mut entry:` (recommended) or inferred.

## Confidence

High that the five debts are the cause, since each is read from the code
and the small programs show copies with no write in them. Medium on the
step sizes: P2 touches every typed-argument site and I have not counted
them. Low on P7 until question 4 has an answer.
