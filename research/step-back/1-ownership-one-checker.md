# 1. Ownership: one checker, not two

Status: proposal, 2026-11-30. Scope: compiler architecture (`cpl-next-own`), phase 1.

## What it looks like today

`cpl-next-own` is 4,806 lines. Most of it is one walker (`inst.rs`, 1,911 lines; its `Walk`
struct has about 35 fields of state). The walker runs over two different "shapes" through the
`Shape` trait (`shape.rs`):

| Run | Input | When | Who sees its errors |
|---|---|---|---|
| Per item (`item_lends`) | a scope's lowered bodies, generic ones as written (`generic.rs`) | before link, per scope | CLI and (after phase 2) the editor |
| Post-link (`after`) | link's concrete instances | whole program, on build | CLI only, and it points inside generic code |

Around the walker:
- `lend.rs` marks, per body, which arguments a call lends rather than moves. Link reads those
  marks and makes one instance per mode, so ownership choices are part of instance keys.
- `pointers.rs` writes lent verdicts into the instances' types (a lent `List` becomes a pointer).
- `drops.rs` places every release; `escape.rs` checks lender paths and escaping closures.
- The post-link run also inserts hidden copies of generic values where an instance needs them
  (`hidden-generic-copies.txt` lists 25).
- Std's per-fn summaries are recomputed for every program (`outside` is passed empty).

Six user error codes come out of this crate: E0602 used while lent (7 sites), E0603 lent value
escapes (8), lent twice (4), E0608 use after move (3), bad projection (2), moved while captured (1).

## Why it is the weakest layer

- **Two answers to one question.** The same rule is checked over two shapes that disagree. The
  post-link run reported 29 false positives inside std's generic code; turning the per-item run on
  for generic bodies (the `Copy` change) surfaced about 50 std sites, 442 of 2,248 focused cases,
  now 195 after the first fixes.
- **False positives in ordinary code.** `low[p] min= low[u]` on a list captured by a nested fn is
  E0602 ("lent to `at` while its cell is in use") in non-generic code too. `a11-rebase` is another.
- **Errors after link.** Anything the post-link run reports can't reach the editor, and it names a
  line in code the user didn't write.
- **Mixed jobs.** The walker both judges code (errors) and plans code (copies, drops, pointers).
  A fix for one job routinely changes the other.

## What I'd build

Two pieces with a hard edge between them:

1. **Ownership check: per item, the only source of ownership errors.**
   - Runs on one body at a time, before link, from its callees' signatures and per-item summaries
     (never their bodies, never concrete instances).
   - A type parameter is a heap value unless `T: Copy` (decision 755), so a generic body is
     checked once.
   - Output: diagnostics, plus each fn's lend summary (what a call reads, writes, keeps, lends).
   - Std's summaries are computed once in the std scope and reused by every program.
2. **Ownership plan: post-link, no diagnostics.**
   - Decides moves vs copies, drop points and pointer representation from the check's summaries
     and the concrete types.
   - Has no `cpl-diag` dependency (an `arch.toml` edge). If it finds a conflict the check accepted,
     that's an internal compiler error with a test, never a user error.

Rule for future fixes: an ownership false positive or miss is fixed in the check; a wrong copy
or drop is fixed in the plan. That rule goes in the "where does a fix go" table.

## Steps

1. Land the `Copy` change: std rewrites (`swap`/`take`/returning removed values), domain
   parameters plain, generic bodies reported per item.
2. Remove the post-link lend errors and the hidden generic copies. `own` drops `cpl-diag`.
3. Split the crate: `cpl-next-own-check` (per item) and `cpl-next-own` (plan); CI edge forbids
   the plan crate from `cpl-diag`.
4. Std summaries once (`Scope::Std`), reused through `outside`.
5. Burn down the known false positives with a test each (`min=` on a captured list, `a11-rebase`).

Estimate: 1-2 sessions. Step 1 is most of it, because each std site needs a real rewrite.

## Open questions

- Check over lowered per-item IR (today) or typed bodies? I'd keep lowered IR: lowering is
  already a pure per-item query, and the editor's `body` call can include it.
- Mode-keyed instances (lent vs owned field storage, spec 13.4) stay, as a plan concern only.
