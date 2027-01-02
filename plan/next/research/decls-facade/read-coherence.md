# Notes: coherence today (for S4b)

Notes of a read, for S4b's spike. At main `ebe9c8d090`. Read in
full: `cpl-items/src/decls/impl_index.rs`,
`cpl-driver/src/front/answers/impls.rs`. Read in part:
`decls/trait_impl.rs` 270 to 330, `decls/impls.rs` by signature and
195 to 214, `Decls::live`.

## What exists

`impls(scope)` (`ImplsOf`) is already folded from signatures, not
from the collected table:

- Std: every std signature's impls, added in the saved order
  `facts.order.impls`, all live, then ranked.
- A program: a clone of std's index, plus its own items' impls in
  `ItemRowsOf` order, then `bury` (an impl is dead when replaced,
  when its module is not loaded and does not declare its head, or
  when it is for a record the program never writes), `drop_dead`,
  `rank`.
- `ImplIndex` holds: by trait, by (trait, head), by member name, by
  head, unheaded, ranked per trait, homes, dead, rows (positions)
  and the decls.
- Rank is local: `rank_by(head, bounds, is the bound's trait a row
  trait)`: 0 for a concrete head, then a bounded and a bare blanket.
  A stable sort by rank over filing order gives `ranked`.

So liveness and rank are already functions of the impl, its head's
module, its bounds' traits and the loaded set. Making them per
(trait, head) is a re-keying of this fold (S4a), not new logic.

## What is still cross-item

These are decided while collecting, inside `trait_impl.rs`, by
reading and writing other items' rows in collection order:

1. **`replaced`.** A written impl sets `replaced = true` on each
   earlier derived, live impl it clashes with. The flag is stored in
   the derived impl's row, so it is in another item's signature. This
   is why a program changes std rows (PLAN 2.2).
2. **`absent`: bounds that never hold.** Two impls of a trait may
   be kept apart only by a bound that no type meets. `d.absent` is a
   running list; each new impl retains or clears entries, and an
   impl that gives the last such bound gets "so they meet (R08.1.2)".
   The answer depends on every impl collected before it.
3. **Clash checks** between two impls of one trait, reported on the
   later in collection order.
4. **`can_impl_in`** (orphan rule) and the alias refusal are local
   to the impl and its trait and head.
5. **Domain, enum and random rows** (`add_domain_rows`,
   `push_rows`) are appended by `rank_impls` for each domain seen,
   after collection: generated candidates with no owner item today.

## The spike

Throwaway code in `cpl-driver`, as a test over std and each corpus
program, that computes from signatures alone, per trait:

- the candidates: every impl of the trait in the visible set, written,
  derived and generated, in `OrderKey` order;
- `replaced`: a derived candidate is replaced when a written
  candidate clashes with it (no order needed: written beats derived);
- clashes among the rest, charged to the later in `OrderKey`;
- never-held bounds: for each pair kept apart by a bound, ask
  whether the bound's trait has a fitting candidate (another trait's
  answer);
- live and ranked as `bury` and `rank` do today.

It passes when, for every trait, it equals today's: the ranked live
ids (`ImplIndex::ranked`), the replaced set (rows with
`replaced`), and the coherence diagnostics (the messages citing
R08.1.2 and R08.1.6, with places).

Questions the spike must answer, each a way the design could be wrong:

- Does any program have a written impl *before* the derived one it
  replaces in collection order? Today's loop only looks at earlier
  impls (`ids().take(impls_from)`), so order may matter.
- Does `absent` need iteration to a fixpoint across traits, or does
  one pass in trait dependency order give today's answers? Count the
  traits whose answer reads another trait's.
- Is "later in `OrderKey`" the impl today's code reports, for every
  diagnostic in the corpus and the compile-fail cases?
- Can domain, enum and random rows be candidates owned by the
  domain's or enum's home item (`dom_home`), keyed by `DomId`, so
  `rank_impls` has nothing left to append?

Before the spike, read in full: `decls/trait_impl.rs`,
`decls/impls.rs` 98 to 215 (`never_held`, `domain_rows`,
`add_domain_rows`), `impls/agree.rs`, `impls/meet.rs`.
