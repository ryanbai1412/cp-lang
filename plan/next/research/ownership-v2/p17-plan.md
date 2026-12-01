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
