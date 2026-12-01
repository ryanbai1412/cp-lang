# p1.7 re-plan from ownership v2 (decision 763)

Starts from `main`, not from the parked `wip/p1.7-park` tree. Kept from the old p1.7: the runner
(one frozen harness), `T: Copy`, calls reading callee signatures, the `own::check(item)` /
`effects(scc)` / `own::lower(inst)` / `copies(inst)` split. Dropped: decision 758's inference,
the parked std clones and `Clone` bounds, the `cell_of` patch, every fix to body summaries.

| Step | Work | Exit check |
|---|---|---|
| p1.7.1 signatures | `lends(params)` on results and `yields lends T`; `mut`/`var` never lend; trait methods carry modes per method; place pairs (decision 764): one name with a read and a `mut` form, picked by syntax | decls unit tests; `a_own` cases; grid: place pair x context |
| p1.7.2 marks | per-call lent type-argument binding in `own::check`, from signatures only; union for several args, `mut`-arg constraint (A1), `var` rejection (A3); marks spelled `List<lends(xs) Str>`, a result `lends` is a place only (A15); local marks inferred once per body (A16); read params accept any marks (decision 765) | grid rows: kind x generic x call |
| p1.7.3 body rules | loop items take the yield's kind; per-assignment binding kinds; closures as capture structs (plain/owned/lent, write captures second class); store through a place is a store into its root (A11) | grid rows: loop, closure, generator x kinds; `a_esc_03`, `t21` |
| p1.7.4 std | rewrite std to v2: `drain`, `var` sinks, `lends` results, `raw_take`, per-method trait modes | `std_clean`; added clones counted by script, at most 30 |
| p1.7.5 lower | marks in the instance key; lent `T` laid out as a pointer; `clone` on plain is the value; no diagnostics | work counters no worse; copy sites pinned |
| p1.7.6 gate | generated rule x kind x context grid; callee-edit test; delete `XGEN`/`XDECL` and every summary path | `cargo xtask step exit p1.7` |

Each step opens alone and closes on its exit check. Re-plan if a step exceeds 2x its estimate.
