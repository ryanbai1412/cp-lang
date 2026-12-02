# p1.7 re-plan from ownership v2 (decisions 763, 764, 766)

Starts from `main`, not from the parked `wip/p1.7-park` tree. Kept from the old p1.7: the runner
(one frozen harness), `T: Copy`, calls reading callee signatures, the `own::check(item)` /
`effects(scc)` / `own::lower(inst)` / `copies(inst)` split. Dropped: decision 758's inference,
the parked std clones and `Clone` bounds, the `cell_of` patch, every fix to body summaries.

| Step | Work | Exit check |
|---|---|---|
| p1.7.1 signatures | `lends(params)` on results and `yields lends T`; `mut`/`var` never lend; trait methods carry modes per method; place pairs (decision 764): one name with a read and a `mut` form, picked by syntax | decls unit tests; `a_own` cases; grid: place pair x context |
| p1.7.2 generic rules | generic bodies see items through a bound as lent per iteration; kept items need `.clone()` and `T: Clone`; a `lends` result is a place or a view (A15); no lends in types (decision 766) | grid rows: kind x generic x call |
| p1.7.3 body rules | loop items take the yield's kind; per-assignment binding kinds; closures per decision 768 (in place, never freezing; holders use captures per use; `move` closures; no fn `Clone`) and 769 (closure-set enums); store through a place is a store into its root (A11) | grid rows: loop, closure, generator x kinds; `a_esc_03`, `t21` |
| p1.7.4 std | rewrite std to v2: `drain`, `var` sinks, `lends` results, `raw_take`, per-method trait modes | `std_clean`; added clones counted by script, at most 75 |
| p1.7.5 lower | `own::lower(inst)`: every written copy, move and drop explicit, elides none; no diagnostics | `lower` reports nothing over corpus and std; work counters no worse |
| p1.7.6 opt copies | copy-elision passes in `opt` (decision 767): `clone` on plain is the value; a clone of an owned temporary that dies right after is a move; a clone of an unwritten lent item that its source outlives is a borrow; a clone out of an owned source at its last use is a move | interp (unoptimized) agrees with engine and C++; `copies(inst)` counters drop; copy sites pinned |
| p1.7.7 gate | generated rule x kind x context grid; callee-edit test; delete `XGEN`/`XDECL` and every summary path | `cargo xtask step exit p1.7` |

Each step opens alone and closes on its exit check. Re-plan if a step exceeds 2x its estimate.

## Status and how to resume (2026-12-02)

**Code:** on main since 326a76f62; the old pipeline is gone (p2.9, e0ff40be7), so every row
below is the new pipeline's. core-05 check rows (main ffd3ea48f): 337 pass, 2 wrong accepts,
8 wrong errors, 14 wrong rejects, 41 unbuilt. `std_clean`: 557 diagnostics (331 E0603, 83 E0608,
72 E0606, 64 E0602), the std rewrite of step 6. `--log own@FN` shows `lend.born`, `lend.dead`,
`move` and `conflict.*` (item 1). Item 2 done (2e3f5c25a): `own::check` is the only conflict
classifier; the instance walk only settles summaries, copies and binds. Full suite after: 4350
pass, 905 wrong rejects, 15 wrong accepts, 436 unbuilt.

**Next, in order:**
1. Lend born/dead/conflict events and per-fn facts in `own::check` before more rule fixes:
   without them every "why this code" needs prints and a cold 402-case run.
2. Make `own::check` the only conflict classifier: `inst.rs` and `check/conflicts.rs` both
   decide E0601/E0602 today and disagree. Rule: both writing is E0601, else E0602.
3. Place-binding lends (`let p = mut a[i]`): `Stmt::Region.bound` holds the cell through `p`'s
   last use (checker `place.rs::place_last`); write the rule's cases before changing it.
4. Wrong accepts: copying a move closure while its lending result lives
   (closure-b-lends-fn-type-move-keeps-closure); a lambda assigned to a `-> lends` fn type isn't
   inferred as lending (closure-b-lends-fn-type-set-lends); read-relend-of-mut-lend-blocks-writes.
5. A `var` holding a lent value is one bool (`keep/holds.rs` `relent`): too coarse. An indexed
   cell must not be written through; a `lends Parser` result's own `var` fields must stay
   writable (copies-in-two-fns-stay-apart now wrong-rejects with E0403).
6. Std rewrite (p1.7.4), add `List.drain() -> yields T` (drain-yields-owned-items), then
   p1.7.5 (`own::lower`, delete the per-instance checker) and the p1.7.7 grid gate.

**Loop:** `cargo xtask cases core-05` in the background (~2.5 min, cold after any checker edit);
it prints only rows that changed against `tests/status.tsv`. Manual runs:
`target/debug/cpl-dev FILE --check --text` after `cargo build -p cpl-cases-bin` (it refuses a
stale binary), `cpl-dev dump FILE --stage raw --text` for the IR ownership sees.
