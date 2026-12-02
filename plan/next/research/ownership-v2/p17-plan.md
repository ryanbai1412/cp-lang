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

## Status and how to resume (2026-12-01)

**Paused** while the development-loop signals tooling (`plan/next/design/signals.md`) is built;
Ryan: "please go build all of this before going back to work on ownership". Not green, not sound.

**Code:** branch `wip/p1.7`, 4 commits on `024d7a77f`, each marked "not green" (focused suites
regress, arch violations open). Resume by rebasing it onto `origin/main` and landing on main;
Ryan allows a red main during the migration, but every regression gets a `tests/debt.toml` row.
Other backups, none needed to resume: `wip/p1.7-park` (pre-v2 tree, do not use),
`wip/p173-fn-lends` (pre-rebase copy of `wip/p1.7`), `wip/stash-own-wip` (own inputs and
closure-doc edits), `wip/stash-generic-exp` (instance-count experiment),
`wip/stash-indexed-params`.

**Done:** v2 design and decisions 763-776, spec ch. 5/6, about 45 closure cases; generic bodies
are checked once where written and instances report no errors; fn-type `lends` (772) on the
type side; `check::body` runs on every body; live-lend tracking (`check/live.rs`,
field-precise). With the old per-instance errors off, wrong accepts fell from 89 to 24.

**By step:** p1.7.1-p1.7.2 mostly done; p1.7.3 and p1.7.4 in progress; p1.7.5-p1.7.7 not started.

**Next, in order:**
1. The 24 wrong accepts. Most are E0603 escapes: std's storing fns (`push`, `insert`, about 80)
   take read params and store them; under signatures they must say `var x: T` (intrinsics
   already carry their modes in `own::check`). Make the std suite check every std body, not only
   bodies a case reaches.
2. Std rewrite (p1.7.4): the `var` sinks, plus 93 sites that relied on silent copies, each an
   explicit move-out or `.clone()`. Decide how to move out of dead pool/ring slots (deque
   `pop`, `SortedMap.remove`, `MeldHeaps.pop`, marks/map remove): `List<?T>` slots, a std
   raw-backed pool, or `List.replace`. `std/matrix` `lifted` ring ops return a read param.
3. Implement 776 (`x!` place), then finish the optional-slot maps.
4. Move the remaining legality errors out of `inst::lends_of` into `check/conflicts.rs`, rename
   the instance pass to `own::lower` (p1.7.5) and delete the per-instance checker.
5. Known checker gaps: closure-set slots treated as owned (false E0603); retained-result E0602
   lives in the old path; `lends mut` in a fn type isn't rejected; the `body_lends` cache
   ignores the nesting cutoff; 770's several-heap-params error for non-methods; `for x in
   adj[c]: c = x` false E0602; `.clone()` on an unbounded `T` reports `Domain` not `Clone`.
6. Gate (p1.7.7): the rule x kind x context grid with a coverage check (21 chapter-5 rules
   have no case today), adversarial cases, zero wrong accepts.

**Loop:** `cargo xtask cases closure-b core-05 std` in the background (about 4-5 min), then
compare with `tests/status.tsv`. Use `cargo xtask run ARGS` for manual runs, never a bare
`target/debug/cpl-next`.
