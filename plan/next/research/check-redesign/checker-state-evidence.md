# cpl-check: state and structure evidence for the checker redesign

Research only, no code changed. Revision: `9422d3021` (main). Paths are relative to `crates/cpl-check/src/` unless they name a crate. Line numbers are 1-based at that revision.

**Method.** Read `AGENTS.md`, `plan/next/design/check.md` and `lib.rs`, `nest.rs`, `probe.rs`, `answers.rs`, `instances.rs`, `nested.rs` and the entry paths by hand. Use sites, call edges, view calls and fn lengths come from a scanner (`~/work/an*.py`, not committed) that blanks comments and strings, matches brace pairs and then:

- **Field uses** match `self.F` inside `impl Infer`/`impl Body`/`impl Checker`, `cx.F` / `self.cx.F` for `Infer`, and `b.F` for `Body` (line breaks allowed between `.` and the name).
- **W vs R** is a heuristic: a use counts as a write when it is followed by `=`, `+=`, `[..] =` or a mutating method (`push`, `insert`, `extend`, `truncate`, `take`, `set`, `borrow_mut`, `retain`, `split_off`, `entry`, ...) or sits under `&mut` / `mem::take(&mut` / `mem::replace(&mut`. Everything else counts as a read.
- **Not counted as uses:** the struct literals in `Checker::new` (lib.rs:1005-1067, which initialise every `Infer` field) and `Body::new` (lib.rs:816-895); writes through a local `Body` (`own.konst`, `own.item`, `own.scopes`, `own.let_ranges` at top.rs:105-112); and `Checker` fields read through the destructure at lib.rs:1201-1208.
- **Call edges** count only `self.f(` / `cx.f(` (resolved to the `Infer` method), `Self::f(`, `module::f(` and bare `f(` (a free fn in the same file, or a unique crate-wide name). Calls through closures stored in variables and trait-object calls are missed.
- **Fn lengths** are raw spans from the `fn` line to the closing brace, comments included. `xtask arch` counts differently, so its `arch-allow.toml` cap is shown beside each.

The scanner's output was spot-checked against the source wherever a claim depends on it. Anything marked *(inference)* is my reading, not a mechanical fact.

## Summary

- **Size:** `Infer` (lib.rs:552-661) has **57 fields**, `Body` (lib.rs:663-803) has **67 fields**, `Checker` (lib.rs:949-958) has **6**. `Infer` holds one `Body` in `b`, and 539 reads plus 179 writes go through `self.b.*` / `cx.b.*`.
- **Three lifetimes are managed by hand:**
  - *Whole-Body swap:* `nested` unify.rs:39 and `library_const` top.rs:113.
  - *Partial save of 14 Body fields:* `Body::open`/`reopen` nest.rs:88-121 (`Outer`).
  - *Per-fn resets inside `check_fn`:* lib.rs:1681-1714, undone at 1861-1893.

  On top of these, individual fns hold 53 field-level save→restore pairs (3b) and 28 set→clear pairs (3c), and 30 fns push or pop the scope stack (3d).
- **The same reset is written out more than once.** `default_arg` (defaults.rs:18-44) and `construct` (variants.rs:211-235) each save and restore the same 7-8 Body fields: `module`, `item`, `recorded.on`, `scopes`, `self_local`, `generics`, plus `doms` or `shown`/`made`. `check_fn` resets an overlapping set for a fn body.
- **Some per-Body fields never reset per fn**, so they carry over between two fns checked in one Body, and no fn opens a fresh Body (fact): `types`, `arrays`, `input_parts`, `impl_memo`, `index_reads`, `left_parts`, `refused_names`. *(inference)* Every keyed answer builds a fresh `Checker` (answers.rs:1-2 says each answer "checks one item in a checker that checks nothing else"), so this matters only for bodies checked on demand inside one answer.
- **23% of all lines are in long fns.** 44 top-level fns are over 80 raw lines, holding 6,054 of the crate's 26,839 lines; 2 more long fns are nested inside other fns. 9 files are over the 800-line cap and hold 13,595 lines (51%).

## 1. State that lives across a body's check

**Lifetime vocabulary.**

- **check:** one `Checker`, i.e. one keyed answer (`finish`, `finish_body`, `finish_ret`, `finish_walks`, `finish_copy`, `finish_const`, `finish_instance`, answers.rs).
- **per Body:** one `Body` value, swapped whole by `nested` / `library_const`.
- **Outer:** saved and restored by `Body::open`/`reopen` around each `check_fn`.
- **per fn:** reset inside `check_fn`.
- **Narrower lifetimes** (per block, per lambda, per expression, per call) are saved and restored by the fn that owns them, at the lines given.

The grouping by concern below is *(inference)*: I assigned each field to the concern its doc comment and its use sites serve. W/R counts are use sites. The "main writers" and "main readers" columns list at most 6 fns each. The full file:line lists are in Appendix A.

### A. Read-only inputs (views, build settings)

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Infer.items` (lib.rs:555) | `&'a dyn Items` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 312 | — | `finish_body` answers.rs:16, `finish_instance` answers.rs:74, `assign_place` assign.rs:432, `convert_ctor` call.rs:101, `unfixed_targs` call.rs:154, `overloaded_value` call.rs:217, +187 fns |
| `Infer.names` (lib.rs:556) | `&'a dyn views::Names` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 30 | — | `call_of` call.rs:317, `free_form_call` call.rs:854, `with_body_scope` call.rs:1546, `method_on` cell.rs:470, `static_axis` domain.rs:641, `self_form_unfit` expr.rs:1124, +22 fns |
| `Infer.item_errors` (lib.rs:558) | `&'a dyn views::ItemErrors` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 1 | — | `reach` lib.rs:1587 |
| `Infer.facts` (lib.rs:559) | `&'a dyn views::FnFacts` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 24 | — | `overloaded_value` call.rs:206, `overload_for` call.rs:255, `recv_arg` call.rs:515, `call_fn` call.rs:563, `cell_method` cell.rs:404, `check_fn` lib.rs:1738, +15 fns |
| `Infer.bodies` (lib.rs:560) | `&'a dyn views::Bodies` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 7 | — | `finished` lib.rs:1214, `text` lib.rs:1504, `check_fn` lib.rs:1748, `import_fix` name.rs:204, `let_keyword` place.rs:12 |
| `Infer.rows` (lib.rs:561) | `&'a dyn views::RoleRows` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 66 | — | `names_io` call.rs:1475, `set_method` cell.rs:66, `is_position` counted.rs:52, `position_int` counted.rs:63, `own_domain` counted.rs:87, `counted_domain` domain.rs:69, +42 fns |
| `Infer.marks` (lib.rs:563) | `&'a dyn views::MarkSearches` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 11 | — | `coercion` counted.rs:195, `lent_coercion` counted.rs:204, `op_struct_fn` from_op.rs:104, `op_bound_fn` from_op.rs:129, `range_struct` index.rs:53, `literal_key` index.rs:70, +5 fns |
| `Infer.role_structs` (lib.rs:564) | `&'a dyn views::RoleStructs` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 26 | — | `call_fn` call.rs:605, `coercion` counted.rs:190, `call_root` entry.rs:112, `list_struct` expr.rs:18, `is_cut` index.rs:428, `tool_fn` lib.rs:1137, +18 fns |
| `Infer.shapes` (lib.rs:565) | `&'a dyn views::Shapes` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 39 | — | `call_of` call.rs:288, `call_fn` call.rs:615, `nest_parts` call.rs:918, `settle_defaults` call.rs:1459, `level_key` cell.rs:189, `ctor_key` cell.rs:230, +20 fns |
| `Infer.methods` (lib.rs:566) | `&'a dyn views::Methods` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 17 | — | `count_of` counted.rs:153, `key_run` domain.rs:531, `pool_len` laws.rs:160, `new_list` list.rs:29, `extension` lookup.rs:47, `coerced_receiver` lookup.rs:67, +9 fns |
| `Infer.doms` (lib.rs:567) | `&'a dyn views::DomFacts` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 7 | — | `b_doms` call.rs:1538, `place_domain` domain.rs:154, `op_call` expr.rs:376, `finished` lib.rs:1326, `fresh_in` pattern.rs:709, `fresh_slot_of` pattern.rs:792, +1 fns |
| `Infer.tables` (lib.rs:568) | `&'a dyn TypeTables` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 9 | — | `call_of` call.rs:311, `with_body_scope` call.rs:1545, `static_axis` domain.rs:640, `axis_of` range.rs:65, `struct_at` range.rs:390, `domain_named` range.rs:451, +2 fns |
| `Infer.syms` (lib.rs:569) | `&'a Syms` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 117 | — | `call_named` call.rs:129, `unfixed_targs` call.rs:155, `call_of` call.rs:297, `free_form_call` call.rs:854, `free_form_tests` call.rs:871, `with_body_scope` call.rs:1547, +83 fns |
| `Infer.program` (lib.rs:571) | `ModId` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 7 | — | `b_doms` call.rs:1538, `tool_fn` lib.rs:1141, `check_fn` lib.rs:1885, `lookup` stmt.rs:141, `nested` unify.rs:39 |
| `Infer.values` (lib.rs:578) | `&'a dyn Consts` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 8 | — | `finished` lib.rs:1448, `check_fn` lib.rs:1718, `body_ty_open` stmt.rs:1542, `const_value` top.rs:24, `zonk` unify.rs:211, `unify_now` unify.rs:485, +1 fns |
| `Infer.keyed` (lib.rs:580) | `&'a dyn Keyed` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 2 | — | `decl_ret` unify.rs:33, `array_params` view.rs:104 |
| `Infer.log` (lib.rs:660) | `cpl_base::log::Log<'a>` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 5 | — | `overload_for` call.rs:255, `body_log` decided.rs:28, `decides` decided.rs:31, `impls` lib.rs:1523, `err_help_at` report.rs:52 |
| `Infer.judge` (lib.rs:590) | `Option<cpl_base::build::Judge>` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 1 | — | `memory_peak` stmt.rs:1630 |
| `Infer.checks` (lib.rs:651) | `Checks` | check (read-only input) — set once in `Checker::new` lib.rs:1005-1067 | 0 | 1 | — | `nested` unify.rs:43 |
| `Infer.top_keys` (lib.rs:573) | `Vec<(ItemId, Sym, cpl_ty::ty::TopValueId)>` | check (read-only after init) — lib.rs:1033 | 0 | 8 | — | `unexplained_top` decided.rs:125, `finished` lib.rs:1410, `check_fn` lib.rs:1700, `place_rest` place.rs:243, `top_slot` stmt.rs:94, `top_at` stmt.rs:102, +1 fns |
| `Infer.walks_only` (lib.rs:613) | `bool` | check (mode flag) — set answers.rs:33 `finish_walks` | 1 | 0 | `finish_walks` answers.rs:33 | — |

<details><summary>Doc comments</summary>

- `Infer.items`: The program's views, each read by key (incremental.md): `d` and `src` go once every read is on them.
- `Infer.item_errors`: What items use that the slice does not build, said once a call reaches them.
- `Infer.marks`: The `@index`, `@coerce` and `@from_op` searches, each keyed by what it is for.
- `Infer.program`: The program's module.
- `Infer.values`: What a constant expression's value is, worked out by the driver's evaluator.
- `Infer.keyed`: The results `-> _` fns' bodies fix, each answered alone: the `ret` query.
- `Infer.judge`: The judge the build is for, for its memory limit (R03.1.9).
- `Infer.checks`: The checks the build keeps, where nothing in the code says otherwise.
- `Infer.top_keys`: Each top-level value's item and name, in `top_values` order: the global a `let` fills.
- `Infer.walks_only`: Whether this check only asks which fns walk a type parameter's fields, so its calls' instances are not asked for (`finish_walks`).

</details>

### B. Inference store: type/set variables, unification bookkeeping

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.tys` (lib.rs:785) | `Vars<Option<Ty>>` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 9 | 8 | `widened_targ` has_bound.rs:77, `open` nest.rs:91, `reopen` nest.rs:109, `poison` oblige.rs:410, `new_ty` unify.rs:60, `unify_now` unify.rs:452 | `decider` decided.rs:134, `widened_targ` has_bound.rs:67, `open` nest.rs:89, `shallow` unify.rs:81, `shallow_var` unify.rs:112, `note_read` unify.rs:143, +1 fns |
| `Body.sets` (lib.rs:786) | `Vars<SetVar>` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 6 | 17 | `written_members` lambda.rs:159, `open` nest.rs:92, `reopen` nest.rs:110, `new_set` unify.rs:63, `unify_set` unify.rs:380 | `set_call` lambda.rs:55, `own_global_sets` lambda.rs:79, `open` nest.rs:89, `root` unify.rs:66, `shallow_set` unify.rs:156, `zonk_set` unify.rs:289, +3 fns |
| `Body.foreign` (lib.rs:788) | `u32` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 4 | 1 | `open` nest.rs:93, `reopen` nest.rs:113, `own_var` unify.rs:351, `own_set` unify.rs:357 | `foreign_text` lib.rs:1660 |
| `Body.foreign_reads` (lib.rs:791) | `std::cell::Cell<u32>` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 4 | 1 | `foreign_text` lib.rs:1661, `open` nest.rs:94, `reopen` nest.rs:114, `read_foreign` unify.rs:150 | `read_foreign` unify.rs:150 |
| `Body.decided` (lib.rs:802) | `decided::Decided` | per outermost expression (log only) — depth counter decided.rs:38-56 | 3 | 4 | `deciding` decided.rs:38, `solved` decided.rs:62 | `deciding` decided.rs:39, `decided` decided.rs:52, `solved` decided.rs:61, `decider` decided.rs:140 |
| `Infer.zonking` (lib.rs:583) | `std::cell::RefCell<Vec<usize>>` | per `zonk_set` recursion — push/truncate unify.rs:294-339 | 4 | 3 | `zonk_set` unify.rs:294 | `zonk_set` unify.rs:290 |
| `Infer.cyclic` (lib.rs:584) | `std::cell::Cell<bool>` | check, sticky flag — set unify.rs:291,303; read lib.rs:1443 | 2 | 1 | `zonk_set` unify.rs:291 | `finished` lib.rs:1443 |
| `Infer.as_body` (lib.rs:637) | `std::cell::RefCell<AsBody>` | per `zonk_fn` — set lib.rs:1637; take lib.rs:1644 | 2 | 1 | `zonk_fn` lib.rs:1637 | `zonk` unify.rs:243 |
| `Infer.fresh_eq` (lib.rs:635) | `Vec<(DomId, DomId)>` | check, sticky — pushed unify.rs:1078; no removal found | 1 | 1 | `return_fresh` unify.rs:1078 | `zonk_fn` lib.rs:1633 |

<details><summary>Doc comments</summary>

- `Body.tys`: This body's type and set variables.
- `Body.foreign`: How many of other bodies' variables this body's check solved: a checker bug (L2).
- `Body.foreign_reads`: Reads of another body's variables, solved or not: what this body means then depends on that body's store, not its answer (`Infer::shallow`, `Infer::root`).
- `Infer.zonking`: The loaded modules the spans index, offset by `item`. Set variables being written out, to catch a set that contains itself.
- `Infer.as_body`: While a finished body is zonked, how its types name a result's fresh domains (R02.9.3).
- `Infer.fresh_eq`: A body domain and the result's `domain C` it was returned as, which it then stands for; or a result's `domain C` and the domain its caller bound it to (R02.9.3).

</details>

### C. Deferred work settled at body close (obligations, defaults, unsolved)

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.obligations` (lib.rs:697) | `Vec<(Ty, decls::TraitRef, SourceId, Origin)>` | per Body (Outer); drained per `solve`; rewound by probes — nest.rs:103/119; oblige.rs:78,250; probe.rs:33,44 | 19 | 20 | `call_fn` call.rs:627, `args` call.rs:1072, `bound_giving` member.rs:314, `type_static` member.rs:594, `call_by_return` member.rs:643, `member_on` member.rs:1258, +10 fns | `count_of` counted.rs:170, `counted_domain` domain.rs:55, `key_run` domain.rs:573, `operator_call` expr.rs:210, `op_call` expr.rs:446, `bounds_on` from_op.rs:113, +13 fns |
| `Body.default_int` (lib.rs:749) | `Vec<Ty>` | per Body (Outer); rewound by probes — nest.rs:102/119; drained oblige.rs:57 `solve(true)`; probe.rs:25/36 | 4 | 3 | `args` call.rs:1251, `unwritten_param` lambda.rs:200, `open` nest.rs:102, `rewind` probe.rs:36 | `reopen` nest.rs:119, `solve` oblige.rs:57, `mark` probe.rs:25 |
| `Body.defaulted` (lib.rs:746) | `Vec<(StructId, Vec<Ty>)>` | per Body (Outer) — nest.rs:101/116; drained lib.rs:1653 `close_body` | 2 | 2 | `call_fn` call.rs:616, `open` nest.rs:101 | `close_body` lib.rs:1653, `reopen` nest.rs:116 |
| `Body.unsolved` (lib.rs:743) | `Vec<(SourceId, FnId, usize)>` | per Body (Outer) — nest.rs:100/116; drained call.rs:148 `unfixed_targs` | 3 | 2 | `open` nest.rs:100, `zonk_stmt` zonk.rs:58, `zonk_called` zonk.rs:83 | `unfixed_targs` call.rs:148, `reopen` nest.rs:116 |
| `Body.rejects` (lib.rs:752) | `Vec<(SourceId, formal::Rejected)>` | per Body (Outer) — nest.rs:97/116; drained call.rs:170 `rejected_defaults` | 2 | 2 | `args` call.rs:1243, `open` nest.rs:97 | `rejected_defaults` call.rs:170, `reopen` nest.rs:116 |
| `Body.list_doms` (lib.rs:738) | `Vec<(Ty, usize, Span)>` | per call (Outer per Body) — settle counted.rs:119; nest.rs:104/119 | 3 | 4 | `settle_list_doms` counted.rs:119, `open` nest.rs:104, `coerce_by` unify.rs:711 | `call_list_mark` counted.rs:141, `coerce_recv` counted.rs:209, `reopen` nest.rs:119, `stmt` stmt.rs:1226 |
| `Body.recv_doms` (lib.rs:740) | `Option<usize>` | per statement/receiver — counted.rs:142,211; stmt.rs:1241 | 3 | 0 | `call_list_mark` counted.rs:142, `coerce_recv` counted.rs:211, `stmt` stmt.rs:1241 | — |
| `Body.unmet_said` (lib.rs:759) | `std::collections::HashSet<(SourceId, Ty, TraitId)>` | per Body (Outer), sticky — nest.rs:98-99/117-118; never drained | 3 | 0 | `open` nest.rs:98, `reopen` nest.rs:117, `solve` oblige.rs:223 | — |
| `Body.calls` (lib.rs:754) | `Vec<(SourceId, FnId, Vec<Ty>)>` | per fn (split_off) — lib.rs:1679/1881 | 2 | 2 | `check_fn` lib.rs:1881, `zonk_called` zonk.rs:86 | `finished` lib.rs:1468, `check_fn` lib.rs:1679 |
| `Body.assumed` (lib.rs:780) | `Vec<(usize, TraitRef)>` | per `if T: Tr:` arm — ifs.rs:95/109 | 2 | 2 | `if_arm` ifs.rs:98 | `if_arm` ifs.rs:95, `bounds_of` oblige.rs:697 |

<details><summary>Doc comments</summary>

- `Body.obligations`: Bounds calls must meet, with where: a type, the trait it must implement, and why.
- `Body.default_int`: Types whose variables still open at the end take `Int`, as a literal does (R08.2.11): an omitted defaulted argument's parameter type, and a lambda's unwritten parameter's.
- `Body.defaulted`: Each call of a struct's own fn, by the struct and the call's type arguments: those the body leaves open take the struct's defaults before it is zonked (R08.2.5).
- `Body.unsolved`: Each call whose type argument was still unknown when the body was zonked, by where the call is, its fn and the parameter: nothing fixed it, so the call is E0806 (R01.3.4).
- `Body.rejects`: Each call that took a `@reject`ed default, by where it is: an error once the types it names are known to hold (R06.4.17).
- `Body.list_doms`: Each list literal of `n` elements made a `[D]T` whose `D` nothing has fixed yet: unless another argument of its call fixes it, `D` is the list's positions `0..n` (R04.4.30).
- `Body.recv_doms`: Where a receiver's list literals start, so they settle with its call's arguments'.
- `Body.unmet_said`: Each bound this body already said unmet, by site, root type and trait: the one bound a `where` and a default's impl both ask of a call's type is one error.
- `Body.calls`: Each call zonked so far: where, the callee, its type arguments.
- `Body.assumed`: The bounds an `if T: Tr:` branch around this point has tested, of `T`'s parameter.

</details>

### D. Diagnostics, dedup and message context

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Infer.errors` (lib.rs:591) | `Vec<Msg>` | check; rewound by probes — truncate probe.rs:32,43; split_off instances.rs:49; take answers.rs:83 | 28 | 36 | `finish_instance` answers.rs:83, `unfixed_targs` call.rs:162, `rejected_defaults` call.rs:177, `unexplained_errors` decided.rs:113, `call_root` entry.rs:108, `fields_walk` fields.rs:231, +15 fns | `finish_body` answers.rs:19, `finish_copy` answers.rs:40, `unfixed_targs` call.rs:149, `call_fn` call.rs:621, `call_value` call.rs:778, `args` call.rs:1008, +19 fns |
| `Infer.walk_errs` (lib.rs:617) | `Vec<Msg>` | per `check_instance` — pushed fields.rs:256; taken instances.rs:48 | 2 | 0 | `field_said` fields.rs:256, `check_instance` instances.rs:48 | — |
| `Infer.early` (lib.rs:586) | `std::cell::Cell<Option<DomId>>` | per top-level statement — set range.rs:443; `take` lib.rs:1325 | 2 | 0 | `finished` lib.rs:1325, `domain_named` range.rs:443 | — |
| `Body.left_parts` (lib.rs:761) | `HashSet<SourceId>` | per Body (Outer), sticky — nest.rs:98-99/117-118; never drained | 3 | 0 | `leaves_from_parts` expr.rs:609, `open` nest.rs:99, `reopen` nest.rs:118 | — |
| `Body.refused_names` (lib.rs:763) | `Vec<String>` | per Body; rewound by probes — probe.rs:34,45 | 3 | 3 | `rewind` probe.rs:34, `unsay` probe.rs:45, `refuse_name` probe.rs:50 | `name` name.rs:136, `mark` probe.rs:23, `refuse_name` probe.rs:49 |
| `Body.shown` (lib.rs:680) | `Option<Vec<Sym>>` | per default-arg / ctor read — save/restore defaults.rs:31/43, variants.rs:219/235 | 4 | 3 | `default_arg` defaults.rs:29, `construct` variants.rs:220 | `default_arg` defaults.rs:31, `show` unify.rs:513, `construct` variants.rs:219 |
| `Body.indexed_again` (lib.rs:718) | `Option<(Span, Span)>` | per index expression — expr.rs:824 take, 832/835 | 3 | 0 | `index_one` expr.rs:824 | — |
| `Body.assigning` (lib.rs:765) | `Option<Span>` | per assignment target; rewound by probes — assign.rs:119/121; probe.rs:38 | 4 | 2 | `assign` assign.rs:119, `name` name.rs:122, `rewind` probe.rs:38 | `name` name.rs:121, `mark` probe.rs:27 |
| `Body.filter_is` (lib.rs:768) | `Option<Vec<(String, Span, Span)>>` | per comprehension filter — stmt.rs:618-625 | 1 | 2 | `if_then` stmt.rs:618 | `matched_value` stmt.rs:605, `if_then` stmt.rs:620 |
| `Body.is_only` (lib.rs:771) | `Vec<(String, Span, Span)>` | per comprehension filter — stmt.rs:618-625 | 2 | 2 | `if_then` stmt.rs:622 | `unscoped` name.rs:151, `if_then` stmt.rs:621 |

<details><summary>Doc comments</summary>

- `Infer.walk_errs`: What an instance copy found wrong inside its walks, each with its field (R08.2.13).
- `Infer.early`: A top-level domain a top-level statement named before the line declaring it.
- `Body.left_parts`: The leaves from inside a part of a value this body already reported (E0410).
- `Body.refused_names`: The names of items the checker refused: a use of one is downstream of that refusal.
- `Body.shown`: The caller's type parameters' names while a default is read with them unnamed: its diagnostics still name the caller's types (R06.1.5).
- `Body.indexed_again`: Set while checking `a[i]` of `a[i][j]`: the whole index's span and `j`'s (R01.8.5).
- `Body.assigning`: Where a bare name is being set by `x = v`, while its target is checked.
- `Body.filter_is`: While a comprehension's filter is checked, each name an `is` in it binds, with the `is`'s value and pattern: the names are the test's own (decision 111).
- `Body.is_only`: Those names while what the filter guards is checked: a use of one is told to bind it with `if let` (decision 111).

</details>

### E. Names, scopes, locals, globals, editor name facts

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.scopes` (lib.rs:689) | `Vec<HashMap<String, LocalId>>` | per scope; reset per fn; swapped per default/ctor — 30 fns push/pop (section 3); lib.rs:1707/1893; defaults.rs:25/40; variants.rs:217/231 | 51 | 14 | `check_jagged` call.rs:1345, `lend_cell` cell.rs:317, `default_arg` defaults.rs:40, `coalesce` expr.rs:1524, `compare` expr.rs:1591, `lambda_of` lambda.rs:267, +23 fns | `default_arg` defaults.rs:25, `lambda_of` lambda.rs:342, `itself` lambda.rs:497, `closest_name` name.rs:190, `names_set` nested.rs:139, `extent` question.rs:55, +6 fns |
| `Body.top_depth` (lib.rs:692) | `usize` | per place-binding run — replace/restore stmt.rs:441/443 | 1 | 2 | `items_placed` stmt.rs:443 | `at_top` stmt.rs:85, `items_placed` stmt.rs:441 |
| `Body.locals` (lib.rs:686) | `Vec<Local>` | per fn — new lib.rs:1696; taken lib.rs:1865; top.rs:131 | 6 | 16 | `lend_cell` cell.rs:321, `check_fn` lib.rs:1696, `add_local` stmt.rs:21, `slot` stmt.rs:124 | `check_fn` lib.rs:1865, `row` member.rs:1428, `row_mut` member.rs:1437, `closest_name` name.rs:187, `enter_move` nested.rs:208, `opt_mut_param` shapes.rs:43, +9 fns |
| `Body.syms` (lib.rs:688) | `BodySyms` | per fn — reset lib.rs:1706; not restored | 1 | 41 | `check_fn` lib.rs:1706 | `call_of` call.rs:318, `with_body_scope` call.rs:1547, `default_arg` defaults.rs:18, `counted_domain` domain.rs:81, `declare_domain` domain.rs:145, `place_domain` domain.rs:153, +24 fns |
| `Body.self_local` (lib.rs:693) | `Option<LocalId>` | per fn; swapped per default/ctor — lib.rs:1709-1714/1892; defaults.rs:26/41; variants.rs:223/232 | 7 | 5 | `default_arg` defaults.rs:26, `check_fn` lib.rs:1709, `construct` variants.rs:223 | `trait_dispatch` from_op.rs:80, `check_fn` lib.rs:1769, `self_expr` stmt.rs:164, `synth_body` synth.rs:24 |
| `Body.made` (lib.rs:695) | `Option<VarRef>` | per struct construction — variants.rs:224/233 | 2 | 1 | `construct` variants.rs:224 | `self_expr` stmt.rs:156 |
| `Body.recorded` (lib.rs:756) | `resolved::Recorded` | per Body; `on` toggled per default/ctor/copy; rewound by probes — defaults.rs:24/38; variants.rs:216/229; resolved.rs:323/325; unify.rs:42; probe.rs:24-37 | 13 | 10 | `default_arg` defaults.rs:38, `rewind` probe.rs:35, `resolve` resolved.rs:225, `close_scope` resolved.rs:239, `scoped_since` resolved.rs:243, `read_unbound` resolved.rs:254, +5 fns | `default_arg` defaults.rs:24, `call` expr.rs:893, `mark` probe.rs:24, `names_len` resolved.rs:213, `recording` resolved.rs:231, `bound_lambda` resolved.rs:266, +3 fns |
| `Body.module` (lib.rs:776) | `ModId` | per fn; swapped per default/ctor/ctx read — lib.rs:1689/1885; defaults.rs:20/37; member.rs:766/776; variants.rs:213/228 | 5 | 70 | `default_arg` defaults.rs:37, `check_fn` lib.rs:1689, `ctx_read` member.rs:776, `construct` variants.rs:228 | `call_named` call.rs:130, `overloaded_value` call.rs:205, `call_of` call.rs:319, `free_form_call` call.rs:854, `free_form_tests` call.rs:867, `fold_form` call.rs:901, +50 fns |
| `Body.item` (lib.rs:774) | `ItemId` | per top-level item / fn; swapped per default/ctor/report — lib.rs:1708; defaults.rs:22/39; variants.rs:214/230; entry.rs:117/132; domain.rs:746/748; lib.rs:1395/1397 | 15 | 58 | `default_arg` defaults.rs:39, `top_ranges_after` domain.rs:748, `call_root` entry.rs:132, `grows_of` growing.rs:180, `finished` lib.rs:1217, `check_fn` lib.rs:1708, +3 fns | `call_of` call.rs:323, `call_fn` call.rs:626, `args` call.rs:1071, `with_body_scope` call.rs:1552, `count_of` counted.rs:170, `unexplained_errors` decided.rs:112, +45 fns |
| `Body.generics` (lib.rs:684) | `Vec<Sym>` | per fn; swapped per default/ctor/grows — lib.rs:1693/1890; defaults.rs:27/42; variants.rs:218/234; growing.rs:180-209 | 6 | 20 | `default_arg` defaults.rs:42, `grows_of` growing.rs:181, `check_fn` lib.rs:1693, `construct` variants.rs:234 | `call_of` call.rs:320, `with_body_scope` call.rs:1549, `default_arg` defaults.rs:19, `static_axis` domain.rs:644, `call_value_of` expr.rs:949, `names_built` fields.rs:308, +10 fns |
| `Infer.globals` (lib.rs:618) | `Vec<Local>` | check, sticky (top-level bindings) | 7 | 28 | `settle_globals` lambda.rs:95, `fresh_dom` lib.rs:1094, `finished` lib.rs:1355, `row_mut` member.rs:1438, `bind` stmt.rs:57, `slot` stmt.rs:120 | `own_global_sets` lambda.rs:73, `settle_globals` lambda.rs:92, `fresh_dom` lib.rs:1105, `finished` lib.rs:1377, `row` member.rs:1429, `closest_name` name.rs:188, +8 fns |
| `Infer.global_names` (lib.rs:619) | `HashMap<String, LocalId>` | check, sticky (top-level bindings) | 1 | 2 | `bind` stmt.rs:61 | `closest_name` name.rs:191, `lookup` stmt.rs:151 |
| `Infer.top_slots` (lib.rs:622) | `Vec<LocalId>` | check, sticky (top-level bindings) | 1 | 8 | `place_rest` place.rs:257 | `unexplained_top` decided.rs:125, `finished` lib.rs:1410, `check_fn` lib.rs:1700, `bind` stmt.rs:53, `top_slot` stmt.rs:95, `range_end` unify.rs:929 |
| `Infer.top_filled` (lib.rs:624) | `Vec<bool>` | check, sticky (top-level bindings) | 1 | 1 | `bind` stmt.rs:52 | `finished` lib.rs:1410 |

<details><summary>Doc comments</summary>

- `Body.top_depth`: How many scopes are open at top level: one, or more while a `let p = mut a[i]`'s held items run inside its lend, which are top-level items still (R05.3.4).
- `Body.syms`: The names this body binds that no declaration gave.
- `Body.made`: The value a struct's body reads its bare fields from as it is made (R04b.1.7).
- `Body.recorded`: The name facts recorded so far (editor/resolution.md §2, §5).
- `Body.module`: The module whose names the code being checked sees.
- `Infer.top_slots`: The global each top-level value (`Decls::top_values`, by `TopValueId`) binds, made before any body is checked so a fn's range type may end at it wherever the fn is (R02.10.3).
- `Infer.top_filled`: Whether each top-level value's `let` has bound its global, even to `Error`.

</details>

### F. Which body is being checked (identity, signature, copies, contexts)

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.decl` (lib.rs:674) | `Option<FnId>` | per fn — set/clear lib.rs:1684/1883 | 2 | 37 | `check_fn` lib.rs:1684 | `rejected_defaults` call.rs:180, `call_of` call.rs:368, `body_log` decided.rs:25, `place_domain` domain.rs:155, `domain_info` domain.rs:248, `fnref` expr.rs:280, +27 fns |
| `Body.ret` (lib.rs:702) | `Ty` | per fn; per lambda — lib.rs:1735-1740,1868,1886; lambda.rs:328-330/387-388 | 3 | 6 | `lambda_of` lambda.rs:337, `check_fn` lib.rs:1740 | `trait_dispatch` from_op.rs:99, `lambda_of` lambda.rs:328, `check_fn` lib.rs:1741, `lend_stmt` stmt.rs:1214, `stmt_kind` stmt.rs:1299, `fresh_pairs` unify.rs:1053 |
| `Body.region` (lib.rs:704) | `Option<(bool, Ty)>` | per fn; per lambda — lib.rs:1735-1740,1868,1886; lambda.rs:328-330/387-388 | 5 | 3 | `lambda_of` lambda.rs:330, `check_fn` lib.rs:1735 | `yield_all` loops.rs:434, `lend_stmt` stmt.rs:1179, `stmt_kind` stmt.rs:1321 |
| `Body.n_sets` (lib.rs:685) | `usize` | per fn — lib.rs:1695/1891 | 2 | 1 | `check_fn` lib.rs:1695 | `lambda_ty` lambda.rs:490 |
| `Body.konst` (lib.rs:683) | `Option<cpl_base::ids::ItemNo>` | per Body — set on construction top.rs:107 | 0 | 2 | — | `body_of` lambda.rs:28, `top_code` stmt.rs:90 |
| `Body.frames` (lib.rs:783) | `Vec<CtxFrame>` | per `with` block; replaced per fn — stmt.rs:191/194, 1421/1427; lib.rs:1712/1861 | 5 | 6 | `check_fn` lib.rs:1861, `scoped_block` stmt.rs:194, `with_stmt` stmt.rs:1419 | `io_args` call.rs:1487, `ctx_copy` lib.rs:1535, `check_fn` lib.rs:1712, `ctx_read` member.rs:761, `scoped_block` stmt.rs:191, `with_stmt` stmt.rs:1421 |
| `Infer.fn_at` (lib.rs:599) | `u32` | per fn — set lib.rs:1687, never restored | 1 | 1 | `check_fn` lib.rs:1687 | `dom_key` lambda.rs:13 |
| `Infer.copy` (lib.rs:601) | `u64` | per nested body — replace/restore unify.rs:40/45; answers.rs:42/45; top.rs:116/141 | 4 | 8 | `finish_copy` answers.rs:42, `library_const` top.rs:116, `nested` unify.rs:40 | `value_range_as` domain.rs:807, `dom_key` lambda.rs:20, `set_call` lambda.rs:46, `new_lambda` lambda.rs:189, `recording` resolved.rs:231, `library_const` top.rs:141, +1 fns |
| `Infer.inst` (lib.rs:604) | `Option<Vec<Ty>>` | per nested body — replace/restore unify.rs:41/45; re-freshened lib.rs:1673-1677 | 3 | 10 | `check_fn` lib.rs:1673, `nested` unify.rs:41 | `shapes` fields.rs:78, `field_said` fields.rs:247, `names_built` fields.rs:309, `check_fn` lib.rs:1895, `met_as` oblige.rs:283, `nested` unify.rs:42, +3 fns |
| `Infer.inst_done` (lib.rs:615) | `Vec<Ty>` | per `check_instance` — written lib.rs:1896; taken instances.rs:47 | 2 | 0 | `check_instance` instances.rs:47, `check_fn` lib.rs:1896 | — |
| `Infer.made` (lib.rs:597) | `[u32; 4]` | per fn copy — take/restore lib.rs:1686/1884; top.rs:115/141 | 7 | 5 | `value_range_as` domain.rs:804, `dom_key` lambda.rs:11, `set_call` lambda.rs:43, `new_lambda` lambda.rs:186, `check_fn` lib.rs:1686, `library_const` top.rs:115 | `value_range_as` domain.rs:803, `dom_nth` lambda.rs:36, `set_call` lambda.rs:42, `new_lambda` lambda.rs:185, `library_const` top.rs:141 |
| `Infer.ids` (lib.rs:595) | `Ids` | check (seeded from `prior`) — lib.rs:1044; insert instances.rs:44 | 1 | 0 | `check_instance` instances.rs:44 | — |
| `Infer.ctx_made` (lib.rs:655) | `HashSet<u64>` | check, sticky — insert lib.rs:1577 | 1 | 0 | `copy_under` lib.rs:1577 | — |
| `Infer.ctx_pending` (lib.rs:656) | `Vec<(FnId, u64, Vec<CtxFrame>, Vec<CtxSetting>)>` | check queue — pushed lib.rs:1578; drained instances.rs:210 | 2 | 0 | `asked_copies` instances.rs:210, `copy_under` lib.rs:1578 | — |
| `Infer.checks_kept` (lib.rs:649) | `Checks` | per block / `with` / nested body — save/restore stmt.rs:190/193, 1460/1462; unify.rs:43/45 | 5 | 3 | `scoped_block` stmt.rs:193, `with_stmt` stmt.rs:1416, `block_keeping` stmt.rs:1460, `nested` unify.rs:43 | `scoped_block` stmt.rs:190, `with_stmt` stmt.rs:1396, `nested` unify.rs:45 |
| `Infer.b` (lib.rs:659) | `Body` | per body — replaced unify.rs:39/45 (`nested`), top.rs:113/142 (`library_const`) | 343 | 377 | `assign` assign.rs:119, `keep_expr` assign.rs:529, `unfixed_targs` call.rs:148, `rejected_defaults` call.rs:170, `call_fn` call.rs:602, `args` call.rs:1072, +131 fns | `keep_expr` assign.rs:533, `call_named` call.rs:129, `rejected_defaults` call.rs:180, `overloaded_value` call.rs:205, `call_of` call.rs:297, `call_fn` call.rs:626, +211 fns |

<details><summary>Doc comments</summary>

- `Body.region`: What the fn being checked yields or lends.
- `Body.konst`: A library const's initializer: a body of its own, with locals, though no fn's. The library const whose initializer this body is.
- `Body.frames`: The fields `with` lines set around the code being checked, innermost last (R09.1.2).
- `Infer.fn_at`: The fn being checked's place among its item's fns, for the keys of its domains.
- `Infer.copy`: The context copy of the fn being checked; 0 is the fn itself.
- `Infer.inst`: The type arguments of the instance copy being checked (R08.2.13): each type parameter reads as its argument there.
- `Infer.inst_done`: The type arguments the last instance copy was checked at, as it solved them.
- `Infer.made`: Per table, the next id and how many the fn copy being checked has made.
- `Infer.ids`: Each lambda's, local domain's and range's id, by the copy of the fn it sits in and its place among that copy's: a body checked alone names them as the whole program's does.
- `Infer.ctx_made`: Each copy of a `uses` fn made so far, by the fn and the context values it is checked under; and those still to check. The context copies this check made, by `FnRef::ctx`.
- `Infer.checks_kept`: The checks kept where the code being checked is (R09.4).
- `Infer.b`: What checking the body at hand keeps: a body checked inside another one's check (a `_` result its caller needs, R02.9.3) gets its own.

</details>

### G. Lambdas, nested fns and closure sets

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Infer.lambdas` (lib.rs:592) | `HashMap<LambdaId, LambdaInfo>` | check, sticky | 11 | 11 | `finish_instance` answers.rs:77, `read_top` instances.rs:259, `settle_records` lambda.rs:113, `new_lambda` lambda.rs:192, `lambda_of` lambda.rs:395, `mark_owned` lambda.rs:637, +3 fns | `finish_body` answers.rs:20, `finish_copy` answers.rs:40, `finish_const` answers.rs:53, `finish_instance` answers.rs:78, `call_value` call.rs:742, `clo_sig` from_op.rs:35, +4 fns |
| `Infer.param_adds` (lib.rs:627) | `HashMap<(FnId, usize), Vec<Member>>` | check, sticky accumulators — merged by `settle_records` lambda.rs:110-150; `added` taken instances.rs:206 | 3 | 0 | `own_adds` instances.rs:200, `settle_records` lambda.rs:141 | — |
| `Infer.global_adds` (lib.rs:629) | `HashMap<(usize, usize), Vec<Member>>` | check, sticky accumulators — merged by `settle_records` lambda.rs:110-150; `added` taken instances.rs:206 | 3 | 0 | `own_adds` instances.rs:203, `settle_records` lambda.rs:147 | — |
| `Infer.added` (lib.rs:631) | `HashMap<AddedId, (FnRef, usize)>` | check, sticky accumulators — merged by `settle_records` lambda.rs:110-150; `added` taken instances.rs:206 | 4 | 0 | `own_adds` instances.rs:206, `set_call` lambda.rs:49, `settle_records` lambda.rs:122 | — |
| `Body.records` (lib.rs:793) | `(Vec<LambdaId>, Vec<AddedId>)` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 3 | 2 | `set_call` lambda.rs:50, `new_lambda` lambda.rs:193, `open` nest.rs:96 | `settle_records` lambda.rs:111, `reopen` nest.rs:115 |
| `Body.adds` (lib.rs:796) | `Adds` | per Body (Outer, renumbered) — nest.rs:88-121; foreign/foreign_reads taken lib.rs:1660-1661; records/adds taken lambda.rs:111,129 | 3 | 4 | `param_add` lambda.rs:101, `global_add` lambda.rs:105, `open` nest.rs:95 | `settle_records` lambda.rs:129, `reopen` nest.rs:115, `unify_set` unify.rs:401 |
| `Body.recur` (lib.rs:723) | `Option<String>` | per lambda binding — set/clear stmt.rs:1006/1010, nested.rs:114/118, memo.rs:189/198; take lambda.rs:215 | 7 | 0 | `lambda_of` lambda.rs:215, `memo_fn` memo.rs:189, `nested_fn` nested.rs:114, `let_value` stmt.rs:1006 | — |
| `Body.nested` (lib.rs:735) | `Option<LambdaId>` | per nested-fn lambda — nested.rs:113/117, memo.rs:188/197; take lambda.rs:217 | 5 | 0 | `lambda_of` lambda.rs:217, `memo_fn` memo.rs:188, `nested_fn` nested.rs:113 | — |
| `Body.moving` (lib.rs:725) | `bool` | per lambda — set expr.rs:660, nested.rs:115; take nested.rs:203; floor nested.rs:204-206, restored lambda.rs:391 | 2 | 1 | `lambda_expr` expr.rs:660, `nested_fn` nested.rs:115 | `enter_move` nested.rs:203 |
| `Body.move_floor` (lib.rs:727) | `Option<VarRef>` | per lambda — set expr.rs:660, nested.rs:115; take nested.rs:203; floor nested.rs:204-206, restored lambda.rs:391 | 2 | 2 | `lambda_of` lambda.rs:391, `enter_move` nested.rs:206 | `enter_move` nested.rs:204, `owned_capture_written` nested.rs:216 |
| `Body.selves` (lib.rs:728) | `Vec<(String, LambdaId, usize)>` | per lambda — push lambda.rs:344; truncate lambda.rs:393 | 3 | 2 | `lambda_of` lambda.rs:344 | `lambda_of` lambda.rs:341, `itself` lambda.rs:496 |
| `Body.group` (lib.rs:731) | `Vec<(u32, Option<String>, LambdaId)>` | per block — truncate stmt.rs:196; partition nested.rs:153/156 | 4 | 8 | `memo_fn` memo.rs:105, `declare_nested` nested.rs:76, `scoped_block` stmt.rs:196 | `lambda_of` lambda.rs:346, `memo_fn` memo.rs:42, `ahead` name.rs:34, `nested_fn` nested.rs:103, `captures_set` nested.rs:152, `scoped_block` stmt.rs:187 |
| `Body.ahead` (lib.rs:734) | `Vec<(LambdaId, String, Span, std::collections::BTreeSet<V...` | per block — truncate stmt.rs:196; partition nested.rs:153/156 | 2 | 1 | `ahead` name.rs:36, `captures_set` nested.rs:156 | `captures_set` nested.rs:153 |
| `Body.joining` (lib.rs:773) | `bool` | per `if`/`match` join — ifs.rs:19-52; variants.rs:444/486/508 | 6 | 4 | `if_chain` ifs.rs:20, `match_` variants.rs:486 | `if_chain` ifs.rs:19, `coerce` unify.rs:1337, `match_` variants.rs:444 |

<details><summary>Doc comments</summary>

- `Infer.global_adds`: What the top level and each body put in a global's set (`SetTy::Global`).
- `Infer.added`: `SetTy::AddedAt(i)`'s call and the slot of the set it passes there.
- `Body.records`: The lambdas and set-passing calls this body made, written out as it closes.
- `Body.adds`: The members this body gave fns' and globals' sets: its own answer, which the program's `param_adds` and `global_adds` take as it closes (`settle_records`).
- `Body.recur`: The name a `let` binds the lambda being checked to; and the lambdas whose bodies see their own name, with the scope their parameters live in.
- `Body.moving`: Whether the lambda about to be made is a `move` one (R05.10.15).
- `Body.move_floor`: In a `move` closure: the first variable it binds; those before it are what it owns.
- `Body.group`: The nested `fn`s of the blocks being checked, by the offset of their statement; and the one whose lambda is being made.
- `Body.ahead`: Each use of a nested `fn` above its statement, with the names set at that point: every capture of the fn must be among them (R06.1.7).
- `Body.joining`: Set while converting the branches of an `if` into their common type: sets are joined, never merged.

</details>

### H. Domains, ranges, constants (value facts)

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Infer.domains` (lib.rs:632) | `Domains` | check, sticky | 10 | 35 | `counted_domain` domain.rs:84, `place_domain` domain.rs:157, `add_domain` domain.rs:184, `domain_def` domain.rs:349, `declare_factors` domain.rs:496, `read_top` instances.rs:256, +2 fns | `finish_body` answers.rs:21, `finish_copy` answers.rs:41, `finish_instance` answers.rs:79, `same_keys` call.rs:539, `anonymous_position` counted.rs:24, `counts_from_zero` counted.rs:237, +22 fns |
| `Infer.dom_rows` (lib.rs:576) | `cpl_items::decls::Rows` | check, sticky — added domain.rs:187, instances.rs:253; never cleared | 2 | 4 | `add_domain` domain.rs:187, `read_top` instances.rs:253 | `add_domain` domain.rs:186, `read_member` index.rs:356, `impls` lib.rs:1521, `member_names` members.rs:146 |
| `Infer.ranges` (lib.rs:640) | `HashMap<cpl_ty::ty::BodyRange, RangeInfo>` | check, sticky — no removal found | 2 | 2 | `value_range_as` domain.rs:810, `read_top` instances.rs:242 | `top_written` instances.rs:230, `range_info` unify.rs:24 |
| `Infer.top_ranges` (lib.rs:643) | `HashMap<SourceId, RangeInfo>` | check, sticky — no removal found | 1 | 1 | `value_range_as` domain.rs:800 | `range_info` unify.rs:23 |
| `Infer.view_keys` (lib.rs:588) | `HashMap<VarRef, (i128, i128)>` | check, sticky — inserted stmt.rs:859,930,1160; no removal found | 3 | 1 | `let_name` stmt.rs:859, `let_stmt` stmt.rs:930, `const_stmt` stmt.rs:1160 | `literal_key` index.rs:76 |
| `Infer.none_lets` (lib.rs:639) | `HashSet<VarRef>` | check, sticky — no removal found | 1 | 1 | `let_bind` stmt.rs:830 | `is_none_value` pattern.rs:268 |
| `Infer.consts` (lib.rs:646) | `HashMap<cpl_base::ids::ItemNo, (Local, TypedFn)>` | check, sticky cache — insert top.rs:175 | 1 | 3 | `library_const` top.rs:175 | `finish_const` answers.rs:52, `row` member.rs:1430, `library_const` top.rs:89 |
| `Infer.const_busy` (lib.rs:647) | `HashSet<decls::ConstId>` | per `library_const` (cycle guard) — insert/remove top.rs:102/176 | 2 | 1 | `library_const` top.rs:102 | `library_const` top.rs:93 |
| `Body.doms` (lib.rs:664) | `HashMap<Sym, Ty>` | per fn (not per block) — clone/restore lib.rs:1690/1887; swapped defaults.rs:34/44; not restored by `scoped_block` | 7 | 5 | `default_arg` defaults.rs:44, `counted_domain` domain.rs:86, `declare_domain` domain.rs:146, `domain_def` domain.rs:336, `refuse_domain` domain.rs:376, `check_fn` lib.rs:1887, +1 fns | `b_doms` call.rs:1536, `default_arg` defaults.rs:32, `check_fn` lib.rs:1690, `binds_domain` resolved.rs:279 |
| `Body.types` (lib.rs:666) | `HashMap<Sym, Ty>` | per Body (not reset by `check_fn`) — only `Body::new` lib.rs:833 | 4 | 1 | `domain_stmt` domain.rs:272, `local_decl` stmt.rs:406 | `made_type` lib.rs:814 |
| `Body.block_doms` (lib.rs:668) | `Vec<DomId>` | per block — split_off stmt.rs:202 | 4 | 3 | `declare_domain` domain.rs:147, `declare_anonymous` domain.rs:177, `domain_stmt` domain.rs:304, `scoped_block` stmt.rs:202 | `finished` lib.rs:1255, `scoped_block` stmt.rs:188 |
| `Body.owned` (lib.rs:671) | `HashMap<(VarRef, Vec<String>), DomId>` | per fn — clone/restore lib.rs:1691-1692/1888-1889 | 3 | 4 | `check_fn` lib.rs:1888, `hand_down` pattern.rs:765, `own_fresh` pattern.rs:780 | `check_fn` lib.rs:1691, `owned_at` pattern.rs:746, `hand_down` pattern.rs:761, `resolve_owned_paths` resolved.rs:472 |
| `Body.memo_clears` (lib.rs:673) | `HashMap<VarRef, VarRef>` | per fn — clone/restore lib.rs:1691-1692/1888-1889 | 2 | 2 | `check_fn` lib.rs:1889, `memo_fn` memo.rs:216 | `check_fn` lib.rs:1692, `memo_clear` member.rs:1407 |
| `Body.let_ranges` (lib.rs:701) | `std::collections::HashMap<VarRef, (i64, i64)>` | per fn (globals kept) — retain lib.rs:1698; carried into const body top.rs:109/144 | 3 | 9 | `value_range_as` domain.rs:786, `check_fn` lib.rs:1703, `let_bind` stmt.rs:836 | `value_range_as` domain.rs:762, `check_fn` lib.rs:1698, `held_in` question.rs:174, `let_bind` stmt.rs:834, `library_const` top.rs:109, `proved_store` unify.rs:857, +1 fns |
| `Body.input_parts` (lib.rs:699) | `std::collections::HashSet<VarRef>` | per Body, sticky — no reset besides `Body::new` | 1 | 1 | `held_parts` unify.rs:1011 | `is_input` stmt.rs:1667 |

<details><summary>Doc comments</summary>

- `Infer.dom_rows`: Each block's `@memo` fn checked so far. The `Domain` and `Ordered` impls of each domain this check declares (R04.2).
- `Infer.top_ranges`: The signatures' ranges ending at top-level `let`s, each by where it is written, as the top level fills them (R02.10.3).
- `Infer.view_keys`: The keys of a `let w = s[lo..hi]` with literal ends, which prove a literal `w[k]` (R07.4.5).
- `Infer.none_lets`: The `let`s bound to the `None` value: comparing one with a `?T` tests presence (R02.4.5).
- `Infer.consts`: Each library `const`'s global, once its initializer is checked. Each library const a body read: its row and its initializer, checked as its own body.
- `Body.types`: `type Z = Mod(p)`: each type a statement made from values, by its name (R03.5.1).
- `Body.block_doms`: The domains declared in the blocks being checked, innermost last (R02.9.2).
- `Body.owned`: The domains a binding owns, by the binding and the path to each in its value: `t`'s `Pre`, or `r`'s `tree.Pre` (R02.9.1).
- `Body.memo_clears`: A block's `@memo` fn's `f.clear`, by the fn's binding (R06.4.1).
- `Body.let_ranges`: The range each `let` keeps from its initializer, where it is known (R02.10.2).
- `Body.input_parts`: Temporaries holding an input value whose parts are held to their types one by one.

</details>

### I. Control-flow / expression mode flags

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.loops` (lib.rs:706) | `u32` | per lambda; inc/dec per loop — lambda.rs:331-332/389-390; stmt.rs:1266-1295; labels.rs:29,41 | 9 | 8 | `lambda_of` lambda.rs:389, `for_clauses` loops.rs:277, `yield_all` loops.rs:445, `stmt_kind` stmt.rs:1266 | `fields_walk` fields.rs:130, `exits_a_walk` fields.rs:261, `framed_loop` labels.rs:32, `continue_here` labels.rs:76, `break_to` labels.rs:86, `lambda_of` lambda.rs:331, +1 fns |
| `Body.loop_frames` (lib.rs:710) | `Vec<labels::Frame>` | per lambda; inc/dec per loop — lambda.rs:331-332/389-390; stmt.rs:1266-1295; labels.rs:29,41 | 4 | 7 | `framed_loop` labels.rs:29, `break_to` labels.rs:106, `lambda_of` lambda.rs:390 | `frame_hits` labels.rs:58, `leave_broken` labels.rs:63, `break_to` labels.rs:85, `lambda_of` lambda.rs:332 |
| `Body.framed` (lib.rs:712) | `Option<u32>` | per framed loop — labels.rs:37/39 | 2 | 1 | `framed_loop` labels.rs:37 | `stmt_kind` stmt.rs:1258 |
| `Body.fields_at` (lib.rs:708) | `Option<u32>` | per `fields` walk — fields.rs:130/226 | 2 | 2 | `fields_walk` fields.rs:130 | `exits_a_walk` fields.rs:261, `recording` resolved.rs:231 |
| `Body.allow_region` (lib.rs:714) | `bool` | per call — set/clear loops.rs:46/53,421/423,442/444, pair.rs:102/104; take call.rs:602, member.rs:851,1083/1090 | 9 | 6 | `walk_value` loops.rs:46, `walk_iter` loops.rs:421, `yield_all` loops.rs:442, `member` member.rs:1090, `lender_root` pair.rs:102 | `call_fn` call.rs:602, `bound_call` call.rs:678, `bound_trait_call` member.rs:851, `member` member.rs:1083, `member_on` member.rs:1208, `form_of` pair.rs:15 |
| `Body.no_view` (lib.rs:716) | `bool` | per argument — call.rs:1126/1128 | 2 | 1 | `args` call.rs:1126 | `view_as` view.rs:17 |
| `Body.kept` (lib.rs:720) | `Option<VarRef>` | per `min=`/`max=` expression — assign.rs:529/535 | 2 | 1 | `keep_expr` assign.rs:529 | `keep_expr` assign.rs:533 |
| `Body.tries` (lib.rs:778) | `Vec<question::Extent>` | per `?` extent — question.rs:56/61 | 3 | 1 | `extent` question.rs:56, `question` question.rs:117 | `question` question.rs:93 |
| `Body.rhs_extent` (lib.rs:781) | `Option<Span>` | per statement — stmt.rs:1237/1239 | 1 | 2 | `stmt` stmt.rs:1239 | `expr` expr.rs:508, `stmt` stmt.rs:1237 |
| `Infer.place_bound` (lib.rs:626) | `bool` | per place-binding statement — set/clear place.rs:244-269 | 3 | 1 | `place_rest` place.rs:244 | `lend_cell` cell.rs:265 |

<details><summary>Doc comments</summary>

- `Body.loops`: How many loops enclose the statement being checked.
- `Body.loop_frames`: The loops around this point that have a label or an `else:`, innermost last.
- `Body.framed`: The loop statement whose label and `else:` are being handled, by its start.
- `Body.fields_at`: The loop depth a `fields` walk's body is checked at, which no `break` may leave.
- `Body.allow_region`: Set while checking the one call that may be a generator or a lender.
- `Body.no_view`: Set at a `List<T>` or `Str` parameter: the callee may grow it, so no view fills it.
- `Body.kept`: Where a `min=` / `max=` checked as a statement puts its `Bool`, when it is a condition.
- `Body.tries`: The `?` extents being checked, innermost last, and the statement right-hand side that is one.
- `Infer.place_bound`: Lending the path of a place binding (`let p = mut a[i]`): its cells are bound (R05.7.7).

</details>

### J. Templates and per-instance checks

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Infer.per_instance` (lib.rs:607) | `HashSet<FnId>` | check, sticky sets | 2 | 2 | `shapes` fields.rs:65, `param_fields_ctor` fields.rs:291 | `finish_body` answers.rs:25, `finish_walks` answers.rs:35 |
| `Infer.needs_array` (lib.rs:610) | `std::collections::BTreeSet<(FnId, usize)>` | check, sticky sets | 1 | 1 | `read_as_array` view.rs:157 | `array_reads` view.rs:212 |
| `Body.arrays` (lib.rs:677) | `Vec<(usize, Ty)>` | per Body, sticky — no reset besides `Body::new` | 1 | 1 | `read_as_array` view.rs:159 | `shallow` unify.rs:88 |

<details><summary>Doc comments</summary>

- `Infer.per_instance`: The fns whose body walks or builds a type parameter's fields: each instance a concrete call reaches is checked on its own (R08.2.13).
- `Infer.needs_array`: Each fn's read-only `[K]T` parameters, by position, its body reads as the array itself (R07.5.11, `needs_array`).
- `Body.arrays`: Its read-only `[K]T` parameters' templates it reads as the array itself, each with that array: every type naming one reads the array there (R07.5.11, `needs_array`).

</details>

### K. Caches

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Body.impl_memo` (lib.rs:798) | `decls::ImplMemo` | per Body cache — no reset besides `Body::new` | 0 | 1 | — | `impls` lib.rs:1522 |
| `Body.index_reads` (lib.rs:801) | `std::cell::RefCell<HashMap<(Ty, usize), Option<decls::Mem...` | per Body cache — no reset besides `Body::new` | 1 | 1 | `read_member` index.rs:362 | `read_member` index.rs:357 |

<details><summary>Doc comments</summary>

- `Body.impl_memo`: The impl search's answers this body asked for: index sites ask again and again.
- `Body.index_reads`: The `Indexed` read each receiver type takes, by the type and the count of domain rows then (rows are only added): every `s[i]` of one type asks the same.

</details>

### L. Checker (outer driver of one keyed answer)

| Field | Type | Lifetime (evidence) | W | R | Main writers | Main readers |
|---|---|---|---|---|---|---|
| `Checker.cx` (lib.rs:950) | `Infer<'a>` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 8 | 6 | `finish_body` answers.rs:15, `finish_walks` answers.rs:32, `finish_copy` answers.rs:39, `finish_instance` answers.rs:73, `declared_dom` lib.rs:1086, `fresh_dom` lib.rs:1091, +2 fns | `finish_ret` answers.rs:9, `finish_const` answers.rs:51, `misdeclared` lib.rs:1150 |
| `Checker.errs` (lib.rs:952) | `usize` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 2 | 0 | `misdeclared` lib.rs:1151, `sized` lib.rs:1177 | — |
| `Checker.top` (lib.rs:953) | `Vec<ItemId>` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 1 | 0 | `top` lib.rs:1184 | — |
| `Checker.values` (lib.rs:954) | `Vec<SourceId>` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 1 | 0 | `value` lib.rs:1191 | — |
| `Checker.structs` (lib.rs:955) | `Vec<StructId>` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 1 | 0 | `fields` lib.rs:1156 | — |
| `Checker.root` (lib.rs:957) | `Option<entry::Rooted>` | per check; consumed by `finished` — destructured lib.rs:1201-1208 | 1 | 0 | `tool_fn` lib.rs:1140 | — |

<details><summary>Doc comments</summary>

- `Checker.errs`: How many errors the declarations gave before any item.
- `Checker.root`: A tool build's root: its tool, the fn name it asks for, and that fn if the program has it.

</details>

### Other structs that live across a check

| Struct | Where | Fields | Lifetime | Role |
|---|---|---|---|---|
| `Outer` | nest.rs:69-84 | tys, sets, foreign, foreign_reads, adds, records, rejects, unmet_said, left_parts, unsolved, defaulted, default_int, obligations, list_doms (14) | across one inner `check_fn` (lib.rs:1670 `open`, 1902 `reopen`) | the outer body's deferred work and its variable numbering while an inner body is checked in the same `Body` |
| `Vars<T>` | nest.rs:10-14 | base, vars, closed | per Body (`b.tys`, `b.sets`) | variable store; numbers start after the enclosing body's (`after`), closed ranges mark foreign ones (`foreign`, nest.rs:43) |
| `probe::Mark` | probe.rs:7-15 | errors, obligations, refused, resolved, default_int, scoped, assigning | per probe/rewind (section 3) | watermarks for speculative checks |
| `resolved::Recorded` | resolved.rs:190-197 | resolved, scopes, unbound_reads, on | per Body (`b.recorded`) | editor name facts; `on` false for copies/instances (unify.rs:42) |
| `decided::Decided` | decided.rs:12-16 | depth, at, by | per outermost expression | `check.local` log events only |
| `labels::Frame` | labels.rs:6-13 | label, flag, depth, hits | per labelled loop (`b.loop_frames`) | break flags for `else:`/labels |
| `question::Extent` | question.rs:8-11 | depth, held | per `?` extent (`b.tries`) | `?` operands held to the extent |
| `CtxFrame` | lib.rs:895-899 | ctx, field, value | per `with` (`b.frames`) | context values; key of context copies (lib.rs:1548-1592) |
| `AsBody` | lib.rs:400-403 | doms | per `zonk_fn` | fresh-domain renaming while zonking |
| `Domains` | domain.rs:882 | BTreeMap<DomId, DomInfo> | check (`Infer.domains`) | domain table; `since` diff is a body answer's share (domain.rs:909) |
| `Ids` | lib.rs:546-550 | insts | check (`Infer.ids`, from `prior`) | stable instance-copy ids across edits |
| `BodySyms` | lib.rs:1913-1916 | texts | per fn (`b.syms`) | body-local symbol interning |
| `check_fn` locals | lib.rs:1670-1712 | outer, inst, errs, calls0, names0, top_made, top_doms, top_owned, top_clears, frames | one `check_fn` | the per-fn save set (section 3) |

## 2. Inputs the checker reads

`Cx` (lib.rs:903-908) gives four inputs: `views()` → `Views` (lib.rs:961-977), `bodies()`, `consts()` and `keyed()`. Only the driver implements `Cx` (`crates/cpl-driver/src/check_cx.rs`; `Checker::new` is called at `crates/cpl-driver/src/lib.rs:747`, and `finish_*` at `crates/cpl-driver/src/linked.rs:116,177,201,219,428` and `consts.rs:153`). `Checker::new` copies each view into an `Infer` field (lib.rs:1005-1067).

The counts below are **method calls** on each view, including calls through local aliases such as `let d = self.items;` and fn parameters typed `&dyn View`. The "field reads" column is the field-use count from section 1. The two differ because some reads only pass the view on, e.g. `Impls { items: self.items, .. }` at lib.rs:1519.

| Field | Trait | Field reads | Method calls | Methods used (count: files) |
|---|---|---|---|---|
| `items` | `views::Items` (+`Texts`, `Paths`) | 312 | 316 | `f` 128: member.rs 21, call.rs 18, unify.rs 9, expr.rs 8, lib.rs 7, index.rs 6, loops.rs 5, pair.rs 5, cell.rs 4, from_op.rs 4, members.rs 4, counted.rs 3, lookup.rs 3, oblige.rs 3, recipe.rs 3, growing.rs 2, lambda.rs 2, missing.rs 2, range.rs 2, requires.rs 2, shapes.rs 2, targs.rs 2, view.rs 2, answers.rs 1, decided.rs 1, entry.rs 1, list.rs 1, parts.rs 1, pattern/destructure.rs 1, pattern/optional.rs 1, stmt.rs 1, synth.rs 1<br>`s` 85: member.rs 8, pattern.rs 8, call.rs 7, oblige.rs 6, synth.rs 6, unify.rs 6, variants.rs 6, fields.rs 5, expr.rs 4, range.rs 4, list.rs 3, members.rs 3, recipe.rs 3, cell.rs 2, domain.rs 2, lib.rs 2, assign.rs 1, index.rs 1, lambda.rs 1, laws.rs 1, memo.rs 1, pattern/destructure.rs 1, place.rs 1, resolved.rs 1, stmt.rs 1, types.rs 1<br>`t` 51: oblige.rs 15, member.rs 13, expr.rs 4, range.rs 3, loops.rs 2, synth.rs 2, call.rs 1, cell.rs 1, counted.rs 1, from_op.rs 1, index.rs 1, laws.rs 1, lib.rs 1, members.rs 1, recipe.rs 1, report.rs 1, types.rs 1, variants.rs 1<br>`text` 22: unify.rs 3, variants.rs 3, lib.rs 2, list.rs 2, pattern.rs 2, types.rs 2, assign.rs 1, counted.rs 1, domain.rs 1, fields.rs 1, laws.rs 1, oblige.rs 1, range.rs 1, stmt.rs 1<br>`imp` 10: lib.rs 2, synth.rs 2, call.rs 1, cell.rs 1, expr.rs 1, member.rs 1, memo.rs 1, types.rs 1<br>`fn_place` 3: from_op.rs 1, lambda.rs 1, oblige.rs 1<br>`dom_rows` 2: domain.rs 1, instances.rs 1<br>`impls_by_trait` 2: lib.rs 1, memo.rs 1<br>`context_place` 2: lib.rs 2<br>`trait_place` 2: member.rs 2<br>`context` 2: member.rs 1, stmt.rs 1<br>`impl_traits` 2: members.rs 2<br>`ranges_after` 1: domain.rs 1<br>`live` 1: lib.rs 1<br>`context_key` 1: lib.rs 1<br>`fns_of` 1: lib.rs 1<br>`top_name` 1: unify.rs 1 |
| `names` | `views::Names` | 30 | 20 | `named` 4: expr.rs 1, has_bound.rs 1, instances.rs 1, memo.rs 1<br>`fn_named` 3: answers.rs 1, expr.rs 1, lib.rs 1<br>`free_form` 3: call.rs 1, expr.rs 1, member.rs 1<br>`names` 3: member.rs 1, members.rs 1, name.rs 1<br>`module_name` 2: lib.rs 1, name.rs 1<br>`struct_named` 1: expr.rs 1<br>`is_ambiguous` 1: expr.rs 1<br>`export` 1: member.rs 1<br>`exporters` 1: name.rs 1<br>`top_value` 1: stmt.rs 1 |
| `item_errors` | `views::ItemErrors` | 1 | 4 | `fn_errors` 1: lib.rs 1<br>`struct_errors` 1: lib.rs 1<br>`trait_errors` 1: lib.rs 1<br>`module_errors` 1: lib.rs 1 |
| `facts` | `views::FnFacts` | 24 | 24 | `value_params` 5: unify.rs 3, member.rs 1, name.rs 1<br>`overloads` 3: call.rs 1, lookup.rs 1, resolved.rs 1<br>`writes_cache` 3: call.rs 1, cell.rs 1, member.rs 1<br>`refused` 2: call.rs 1, lib.rs 1<br>`ret_hole` 2: lib.rs 1, unify.rs 1<br>`domain_params` 2: oblige.rs 2<br>`ordered_params` 2: oblige.rs 2<br>`place_pair` 2: pair.rs 2<br>`body_rejected` 1: lib.rs 1<br>`memo_clear` 1: member.rs 1<br>`arg_may_be_domain` 1: oblige.rs 1 |
| `bodies` | `views::Bodies` | 7 | 10 | `item` 6: lib.rs 2, answers.rs 1, multitest.rs 1, place.rs 1, top.rs 1<br>`source` 2: multitest.rs 1, name.rs 1<br>`get` 1: growing.rs 1<br>`text` 1: lib.rs 1 |
| `rows` | `views::RoleRows` | 66 | 66 | `role_trait` 31: range.rs 9, oblige.rs 6, counted.rs 4, loops.rs 3, variants.rs 3, domain.rs 2, index.rs 1, laws.rs 1, memo.rs 1, unify.rs 1<br>`role_fn` 10: expr.rs 2, name.rs 2, synth.rs 2, answers.rs 1, call.rs 1, fields.rs 1, range.rs 1<br>`operator_traits` 7: expr.rs 4, cell.rs 1, index.rs 1, question.rs 1<br>`operator_method` 7: expr.rs 4, cell.rs 1, member.rs 1, question.rs 1<br>`marked` 3: call.rs 1, pattern/optional.rs 1, stmt.rs 1<br>`literal_trait` 2: list.rs 1, stmt.rs 1<br>`walk` 2: loops.rs 2<br>`binary_operator` 1: from_op.rs 1<br>`own_walk` 1: loops.rs 1<br>`operator_of` 1: member.rs 1<br>`role_member` 1: memo.rs 1 |
| `marks` | `views::MarkSearches` | 11 | 11 | `coercion` 3: counted.rs 2, index.rs 1<br>`marked_from_op` 2: from_op.rs 2<br>`index_fns` 2: index.rs 2<br>`index_key` 1: index.rs 1<br>`index_view` 1: index.rs 1<br>`pattern_of` 1: pattern/optional.rs 1<br>`view` 1: view.rs 1 |
| `role_structs` | `views::RoleStructs` | 26 | 26 | `role_struct` 26: unify.rs 5, range.rs 3, recipe.rs 3, call.rs 2, list.rs 2, member.rs 2, counted.rs 1, entry.rs 1, expr.rs 1, index.rs 1, lib.rs 1, oblige.rs 1, stmt.rs 1, synth.rs 1, view.rs 1 |
| `shapes` | `views::Shapes` | 39 | 38 | `tuple` 17: call.rs 3, cell.rs 2, index.rs 2, range.rs 2, domain.rs 1, expr.rs 1, fields.rs 1, memo.rs 1, pattern.rs 1, pattern/destructure.rs 1, stmt.rs 1, unify.rs 1<br>`with_defaults_of` 6: member.rs 5, call.rs 1<br>`by_arity` 3: call.rs 1, member.rs 1, members.rs 1<br>`struct_defaults` 2: call.rs 2<br>`record` 2: domain.rs 1, range.rs 1<br>`n_sets` 2: range.rs 2<br>`value_params` 1: call.rs 1<br>`variant` 1: expr.rs 1<br>`field_names` 1: expr.rs 1<br>`text` 1: expr.rs 1<br>`record_fields` 1: expr.rs 1<br>`member` 1: range.rs 1 |
| `methods` | `views::Methods` | 17 | 13 | `trait_fns` 6: counted.rs 1, domain.rs 1, laws.rs 1, list.rs 1, members.rs 1, stmt.rs 1<br>`traits_declaring` 4: member.rs 3, missing.rs 1<br>`methods_named` 1: lookup.rs 1<br>`method_names` 1: members.rs 1<br>`renamed_from` 1: missing.rs 1 |
| `doms` | `views::DomFacts` | 7 | 6 | `fresh_dom` 3: pattern.rs 2, unify.rs 1<br>`top_dom` 1: domain.rs 1<br>`seen` 1: expr.rs 1<br>`top_dom_name` 1: lib.rs 1 |
| `tables` | `views::TypeTables` | 9 | 2 | `alias` 1: call.rs 1<br>`konst` 1: top.rs 1 |
| `syms` | `cpl_items::sym::Syms` (struct) | 117 | 70 | `get` 45: expr.rs 13, member.rs 7, cell.rs 3, index.rs 3, range.rs 3, missing.rs 2, call.rs 1, domain.rs 1, from_op.rs 1, lib.rs 1, list.rs 1, members.rs 1, memo.rs 1, name.rs 1, question.rs 1, resolved.rs 1, stmt.rs 1, unify.rs 1, variants.rs 1, view.rs 1<br>`text` 23: members.rs 6, expr.rs 3, lib.rs 2, memo.rs 2, call.rs 1, cell.rs 1, index.rs 1, loops.rs 1, member.rs 1, name.rs 1, oblige.rs 1, question.rs 1, resolved.rs 1, stmt.rs 1<br>`of` 1: lib.rs 1<br>`find` 1: lib.rs 1 |
| `values` | `Consts` (lib.rs:923-927) | 8 | 4 | `value` 3: unify.rs 2, top.rs 1<br>`push` 1: lib.rs 1 |
| `keyed` | `Keyed` (answers.rs:143-172) | 2 | 3 | `inherited` 1: lib.rs 1<br>`ret` 1: unify.rs 1<br>`needs_array` 1: view.rs 1 |
| `log` | `cpl_base::log::Log` | 5 | 2 | `at` 1: decided.rs 1<br>`wants` 1: decided.rs 1 |

Per-file totals of method calls per view:

- `items`: member.rs 46, call.rs 27, oblige.rs 26, lib.rs 20, unify.rs 19, expr.rs 17, synth.rs 11, members.rs 10, range.rs 10, pattern.rs 10, variants.rs 10, cell.rs 8, index.rs 8, loops.rs 7, recipe.rs 7, from_op.rs 6, list.rs 6, fields.rs 6, counted.rs 5, pair.rs 5, domain.rs 5, types.rs 5, lambda.rs 4, stmt.rs 4, lookup.rs 3, laws.rs 3, memo.rs 3, growing.rs 2, missing.rs 2, pattern/destructure.rs 2, requires.rs 2, shapes.rs 2, targs.rs 2, view.rs 2, assign.rs 2, answers.rs 1, decided.rs 1, entry.rs 1, parts.rs 1, pattern/optional.rs 1, place.rs 1, resolved.rs 1, report.rs 1, instances.rs 1
- `names`: expr.rs 5, member.rs 3, name.rs 3, lib.rs 2, has_bound.rs 1, instances.rs 1, memo.rs 1, answers.rs 1, call.rs 1, members.rs 1, stmt.rs 1
- `item_errors`: lib.rs 4
- `facts`: oblige.rs 5, unify.rs 4, member.rs 3, call.rs 3, lib.rs 3, pair.rs 2, name.rs 1, lookup.rs 1, resolved.rs 1, cell.rs 1
- `bodies`: lib.rs 3, multitest.rs 2, answers.rs 1, place.rs 1, top.rs 1, name.rs 1, growing.rs 1
- `rows`: range.rs 10, expr.rs 10, loops.rs 6, oblige.rs 6, counted.rs 4, variants.rs 3, domain.rs 2, index.rs 2, memo.rs 2, call.rs 2, name.rs 2, synth.rs 2, cell.rs 2, question.rs 2, member.rs 2, stmt.rs 2, laws.rs 1, unify.rs 1, answers.rs 1, fields.rs 1, pattern/optional.rs 1, list.rs 1, from_op.rs 1
- `marks`: index.rs 5, counted.rs 2, from_op.rs 2, pattern/optional.rs 1, view.rs 1
- `role_structs`: unify.rs 5, range.rs 3, recipe.rs 3, call.rs 2, list.rs 2, member.rs 2, counted.rs 1, entry.rs 1, expr.rs 1, index.rs 1, lib.rs 1, oblige.rs 1, stmt.rs 1, synth.rs 1, view.rs 1
- `shapes`: call.rs 8, range.rs 6, member.rs 6, expr.rs 5, cell.rs 2, domain.rs 2, index.rs 2, fields.rs 1, memo.rs 1, pattern.rs 1, pattern/destructure.rs 1, stmt.rs 1, unify.rs 1, members.rs 1
- `methods`: member.rs 3, members.rs 2, missing.rs 2, counted.rs 1, domain.rs 1, laws.rs 1, list.rs 1, stmt.rs 1, lookup.rs 1
- `doms`: pattern.rs 2, unify.rs 1, domain.rs 1, expr.rs 1, lib.rs 1
- `tables`: call.rs 1, top.rs 1
- `syms`: expr.rs 16, member.rs 8, members.rs 7, lib.rs 5, cell.rs 4, index.rs 4, memo.rs 3, range.rs 3, call.rs 2, missing.rs 2, name.rs 2, question.rs 2, resolved.rs 2, stmt.rs 2, domain.rs 1, from_op.rs 1, list.rs 1, unify.rs 1, variants.rs 1, view.rs 1, loops.rs 1, oblige.rs 1
- `values`: unify.rs 2, top.rs 1, lib.rs 1
- `keyed`: lib.rs 1, unify.rs 1, view.rs 1
- `log`: decided.rs 2

**Notes.**

- `Keyed` declares 9 methods (`log`, `ret`, `needs_array`, `global`, `top`, `inherited`, `ret_cycle`, `expansive`, `per_instance`). In body checking, only `ret` (unify.rs:33) and `needs_array` (view.rs:104) are called on `self.keyed`. `Checker::new` calls `log`, `global` and `top` (lib.rs:1006,1049,1070), and `top_decided` calls `inherited` (lib.rs:914).
- `values.push` (lib.rs:1191) is the `Checker.values: Vec<SourceId>` field, not `Consts`: both are named `values`.
- The scanner found no use of `views::Signatures`, `ImplChoice`, `Lines` or `Marks` as `Infer` fields. `Signatures` is a parameter of the free fns `walks_fields` (answers.rs:112) and `impl_ask` (instances.rs:135). `ImplChoice` is used only by the public `TypeView` (types.rs:79).

### Impl search (`Infer::impls()` → `cpl_items::decls::Impls`, lib.rs:1518-1525)

`impls()` bundles `items`, `dom_rows`, `b.impl_memo` and `log`. It is called **51 times**: oblige.rs 16, member.rs 6, expr.rs 4, index.rs 3, from_op.rs 3, range.rs 2, members.rs 2, lookup.rs 2, cell.rs 2, and once each in unify, synth, stmt, question, name, loops, list, laws, has_bound and domain. These `Impls` methods are called directly on `impls()`:

| Method | Calls (files) |
|---|---|
| `lookup_member` | 6 (question, name, loops, lookup, expr ×2) |
| `imp` | 6 (oblige 5, member 1) |
| `has_impl` | 4 (range, members, member, index) |
| `best` | 3 (stmt, oblige, member) |
| `impls_of` | 3 (from_op 2, oblige 1) |
| `impl_member_by` | 3 (cell 2, index 1) |
| `impl_member` | 3 (synth, member, expr) |
| `holds` | 2 (oblige, has_bound) |
| `trait_args` | 2 (members, member) |
| `unmet_root` | 1 (oblige) |
| `row_fields` | 1 (oblige) |
| `impl_choices` | 1 (member) |
| `trait_impls` | 1 (list) |
| `fits_impl` | 1 (from_op) |

The expr.rs lookup_member count was grouped by hand; the other counts come from a grep of `impls().method`. Calls through a bound `impls` value are not in this table.

### Free fns from other modules and crates (`path::fn(`)

| Fn | Calls (files) |
|---|---|
| `decls::hidden_member` | 5: member.rs 2, members.rs 2, cell.rs 1 |
| `decls::literal_int` | 5: index.rs 3, domain.rs 2 |
| `decls::prim_type` | 4: call.rs 1, expr.rs 1, member.rs 1, variants.rs 1 |
| `unify::ground` | 3: answers.rs 1, lambda.rs 1, lib.rs 1 |
| `decls::alias_type` | 3: call.rs 1, member.rs 1, range.rs 1 |
| `cpl_ty::ty::params_in` | 3: call.rs 3 |
| `unify::known_range` | 3: domain.rs 1, question.rs 1, stmt.rs 1 |
| `decls::with_defaults` | 3: has_bound.rs 1, member.rs 1, stmt.rs 1 |
| `unify::const_errors` | 3: lib.rs 2, stmt.rs 1 |
| `decls::method_for` | 3: lookup.rs 1, member.rs 1, view.rs 1 |
| `decls::body_of` | 2: answers.rs 1, lib.rs 1 |
| `decls::targ_kinds` | 2: call.rs 1, targs.rs 1 |
| `records::name` | 2: call.rs 1, expr.rs 1 |
| `decls::self_fits` | 2: members.rs 1, missing.rs 1 |
| `cpl_items::jagged` | 2: nested.rs 2 |
| `cpl_ty::show::ty_text` | 2: show.rs 2 |
| `decls::required_labels` | 1: call.rs 1 |
| `decls::takes_positional` | 1: call.rs 1 |
| `decls::overload` | 1: call.rs 1 |
| `unify::made_param` | 1: call.rs 1 |
| `decls::factor_name` | 1: domain.rs 1 |
| `decls::static_axis` | 1: domain.rs 1 |
| `cpl_items::kind_name` | 1: expr.rs 1 |
| `decls::field_holding_itself` | 1: lib.rs 1 |
| `decls::shaped_member` | 1: lookup.rs 1 |
| `decls::takes_call` | 1: lookup.rs 1 |
| `decls::impl_rank` | 1: member.rs 1 |
| `cpl_items::memo_clear_name` | 1: memo.rs 1 |
| `cpl_items::memo_key` | 1: memo.rs 1 |
| `unify::in_closed` | 1: nest.rs 1 |
| `unify::close` | 1: nest.rs 1 |
| `unify::mentions` | 1: question.rs 1 |
| `decls::range_type` | 1: range.rs 1 |
| `decls::struct_args` | 1: range.rs 1 |
| `decls::takes_values` | 1: stmt.rs 1 |
| `decls::body_type` | 1: stmt.rs 1 |
| `cpl_ty::order::sort_in` | 1: unify.rs 1 |
| `records::without_member` | 1: variants.rs 1 |
| `records::update_member` | 1: variants.rs 1 |

Also read: syntax trees (`cpl_syntax::ast` nodes, through `bodies.item`/`source`) and the `cpl_ty::ty::Ty` / `SetTy` data types (used everywhere).

## 3. State saved and restored by hand

### 3a. Whole-state swaps

| Where | What is swapped | Restored at |
|---|---|---|
| unify.rs:38-47 `nested` | `b` ← `Body::new(program)`, `copy`, `inst`, `checks_kept` (and `b.recorded.on` set) | unify.rs:45 (tuple assign) |
| top.rs:105-142 `library_const` | `b` ← a fresh `Body` for the const (konst, item, scopes, let_ranges seeded), `made` (take), `copy` (replace 0), `b.locals` (take), `const_busy` insert | top.rs:141-142; `let_ranges` globals merged back top.rs:144; `const_busy` remove top.rs:176 |
| lib.rs:1670/1902 `check_fn` → nest.rs:88-121 `Body::open`/`reopen` | the 14 `Outer` fields: `tys`, `sets` (renumbered via `Vars::after`/`close`), `foreign`, `foreign_reads`, `adds`, `records`, `rejects`, `unmet_said`, `left_parts`, `unsolved`, `defaulted`, `default_int`, `obligations`, `list_doms` | nest.rs:108-121 |
| lib.rs:1681-1714 / 1861-1896 `check_fn` (per-fn resets) | `inst` (refreshed), `b.decl`, `made` (take), `fn_at`, `b.module`, `b.doms`/`b.owned`/`b.memo_clears` (clone), `b.generics`, `b.n_sets`, `b.locals`, `b.let_ranges` (retain globals), `b.syms`, `b.scopes`, `b.item`, `b.self_local`, `b.frames` (replace), `b.region`, `b.ret` | restored: `decl`, `made`, `module`, `region`, `doms`, `owned`, `memo_clears`, `generics`, `n_sets`, `self_local`, `scopes`, `frames`; **not restored:** `fn_at`, `locals` (taken), `syms`, `item`, `ret`, `let_ranges` |
| probe.rs:19-61 `mark`/`rewind`/`unsay`/`probe` | watermarks of `errors`, `b.obligations`, `b.refused_names`, `b.recorded.resolved`, `b.recorded.scopes`, `b.default_int`, and `b.assigning` (`unsay` truncates only the first three) | **not covered:** `tys`/`sets` solutions, `lambdas`, `domains`, `globals`, `b.locals` *(fact: those fields are not in `Mark`; that a probe's unifications stay is an inference)* |

Probe-family call sites per file (`probe(`, `mark()`, `rewind(`, `unsay(`): resolved.rs 7, assign.rs 6, cell.rs 6, members.rs 3, pair.rs 3, domain.rs 2, index.rs 2, probe.rs 2, member.rs 1, nested.rs 1, stmt.rs 1.

### 3b. Field-level save → restore inside one fn

Each row is `let x = mem::take/replace(&mut F)` or `let x = F.clone()/len()/copy` followed by a restore of the same field in the same fn. "—" means no restore was found by pattern; those rows are drains or reads.

| Site | Fn | How | Field | Restored at |
|---|---|---|---|---|
| answers.rs:19 | `finish_body` | len (error watermark) | `errors` | — |
| answers.rs:21 | `finish_body` | clone | `domains` | — |
| answers.rs:41 | `finish_copy` | clone | `domains` | — |
| answers.rs:53 | `finish_const` | clone | `lambdas` | — |
| answers.rs:79 | `finish_instance` | clone | `domains` | — |
| answers.rs:83 | `finish_instance` | take | `errors` | — |
| call.rs:148 | `unfixed_targs` | take | `b.unsolved` | — |
| call.rs:170 | `rejected_defaults` | take | `b.rejects` | — |
| call.rs:602 | `call_fn` | take (inline, no binding) | `b.allow_region` | — |
| call.rs:621 | `call_fn` | len (error watermark) | `errors` | — |
| call.rs:778 | `call_value` | len (error watermark) | `errors` | — |
| call.rs:1344 | `check_jagged` | push/pop | `b.scopes` | — |
| cell.rs:257 | `lend_cell` | push/pop | `b.scopes` | — |
| cell.rs:265 | `lend_cell` | copy | `place_bound` | — |
| cell.rs:468 | `method_on` | copy | `b.module` | — |
| counted.rs:141 | `call_list_mark` | len | `b.list_doms` | — |
| counted.rs:209 | `coerce_recv` | len | `b.list_doms` | — |
| defaults.rs:20 | `default_arg` | replace | `b.module` | line 37 |
| defaults.rs:22 | `default_arg` | replace | `b.item` | line 39 |
| defaults.rs:24 | `default_arg` | replace | `b.recorded.on` | line 38 |
| defaults.rs:25 | `default_arg` | replace | `b.scopes` | line 40 |
| defaults.rs:26 | `default_arg` | take | `b.self_local` | line 41 |
| defaults.rs:27 | `default_arg` | replace | `b.generics` | line 42 |
| defaults.rs:34 | `default_arg` | replace | `b.doms` | line 44 |
| domain.rs:746 | `top_ranges_after` | replace | `b.item` | line 748 |
| entry.rs:117 | `call_root` | replace | `b.item` | line 132 |
| expr.rs:824 | `index_one` | take | `b.indexed_again` | — |
| expr.rs:893 | `call` | len | `b.recorded.resolved` | — |
| expr.rs:1500 | `coalesce` | push/pop | `b.scopes` | — |
| expr.rs:1551 | `compare` | push/pop | `b.scopes` | — |
| fields.rs:129 | `fields_walk` | len (error watermark) | `errors` | — |
| fields.rs:130 | `fields_walk` | replace | `b.fields_at` | line 226 |
| fields.rs:177 | `fields_walk` | len (error watermark) | `errors` | — |
| fields.rs:220 | `fields_walk` | len (error watermark) | `errors` | — |
| fields.rs:404 | `fields_ctor` | len (error watermark) | `errors` | — |
| ifs.rs:19 | `if_chain` | copy | `b.joining` | line 35 |
| ifs.rs:82 | `if_arm` | push/pop | `b.assumed` | — |
| ifs.rs:95 | `if_arm` | len | `b.assumed` | line 109 |
| instances.rs:45 | `check_instance` | len | `errors` | line 49 |
| instances.rs:47 | `check_instance` | take | `inst_done` | — |
| instances.rs:48 | `check_instance` | take | `walk_errs` | — |
| instances.rs:206 | `own_adds` | take (inline, no binding) | `added` | — |
| labels.rs:16 | `framed_loop` | push/pop | `b.loop_frames` | — |
| labels.rs:37 | `framed_loop` | replace | `b.framed` | line 39 |
| lambda.rs:111 | `settle_records` | take | `b.records` | — |
| lambda.rs:129 | `settle_records` | take | `b.adds` | — |
| lambda.rs:206 | `lambda_of` | push/pop | `b.selves` | — |
| lambda.rs:215 | `lambda_of` | take | `b.recur` | — |
| lambda.rs:217 | `lambda_of` | take | `b.nested` | — |
| lambda.rs:328 | `lambda_of` | clone | `b.ret` | line 387 |
| lambda.rs:330 | `lambda_of` | take | `b.region` | line 388 |
| lambda.rs:331 | `lambda_of` | take | `b.loops` | line 389 |
| lambda.rs:332 | `lambda_of` | take | `b.loop_frames` | line 390 |
| lambda.rs:341 | `lambda_of` | len | `b.selves` | line 393 |
| lambda.rs:342 | `lambda_of` | len | `b.scopes` | — |
| lib.rs:1073 | `new` | len (error watermark) | `errors` | — |
| lib.rs:1395 | `finished` | replace | `b.item` | line 1397 |
| lib.rs:1653 | `close_body` | take (inline, no binding) | `b.defaulted` | — |
| lib.rs:1660 | `foreign_text` | take | `b.foreign` | — |
| lib.rs:1661 | `foreign_text` | replace | `b.foreign_reads` | — |
| lib.rs:1678 | `check_fn` | len (error watermark) | `errors` | — |
| lib.rs:1679 | `check_fn` | len | `b.calls` | line 1881 |
| lib.rs:1686 | `check_fn` | take | `made` | line 1884 |
| lib.rs:1690 | `check_fn` | clone | `b.doms` | line 1887 |
| lib.rs:1691 | `check_fn` | clone | `b.owned` | line 1888 |
| lib.rs:1692 | `check_fn` | clone | `b.memo_clears` | line 1889 |
| lib.rs:1712 | `check_fn` | replace | `b.frames` | line 1861 |
| lib.rs:1741 | `check_fn` | clone | `b.ret` | — |
| lib.rs:1865 | `check_fn` | take (inline, no binding) | `b.locals` | — |
| list.rs:142 | `list_literal` | push/pop | `b.scopes` | — |
| list.rs:342 | `map_literal` | push/pop | `b.scopes` | — |
| member.rs:60 | `method_call` | copy | `b.module` | — |
| member.rs:766 | `ctx_read` | replace | `b.module` | line 776 |
| member.rs:851 | `bound_trait_call` | take (inline, no binding) | `b.allow_region` | — |
| member.rs:1083 | `member` | take | `b.allow_region` | line 1090 |
| member.rs:1345 | `member_on` | copy | `b.module` | — |
| members.rs:118 | `statics_of` | copy | `b.module` | — |
| members.rs:176 | `member_answer` | copy | `b.module` | — |
| nest.rs:91 | `open` | replace (inline, no binding) | `tys` | — |
| nest.rs:92 | `open` | replace (inline, no binding) | `sets` | — |
| nest.rs:93 | `open` | take (inline, no binding) | `foreign` | — |
| nest.rs:95 | `open` | take (inline, no binding) | `adds` | — |
| nest.rs:96 | `open` | take (inline, no binding) | `records` | — |
| nest.rs:97 | `open` | take (inline, no binding) | `rejects` | — |
| nest.rs:98 | `open` | take (inline, no binding) | `unmet_said` | — |
| nest.rs:99 | `open` | take (inline, no binding) | `left_parts` | — |
| nest.rs:100 | `open` | take (inline, no binding) | `unsolved` | — |
| nest.rs:101 | `open` | take (inline, no binding) | `defaulted` | — |
| nest.rs:102 | `open` | take (inline, no binding) | `default_int` | — |
| nest.rs:103 | `open` | take (inline, no binding) | `obligations` | — |
| nest.rs:104 | `open` | take (inline, no binding) | `list_doms` | — |
| nest.rs:109 | `reopen` | replace | `tys` | — |
| nest.rs:110 | `reopen` | replace | `sets` | — |
| nested.rs:153 | `captures_set` | take | `b.ahead` | line 156 |
| nested.rs:203 | `enter_move` | take | `b.moving` | — |
| nested.rs:204 | `enter_move` | copy | `b.move_floor` | — |
| oblige.rs:57 | `solve` | take | `b.default_int` | — |
| oblige.rs:78 | `solve` | take | `b.obligations` | — |
| oblige.rs:250 | `solve` | take (inline, no binding) | `b.obligations` | — |
| pair.rs:114 | `through_lender` | push/pop | `b.scopes` | — |
| place.rs:242 | `place_rest` | clone | `b.item` | — |
| question.rs:53 | `extent` | push/pop | `b.tries` | — |
| question.rs:55 | `extent` | len | `b.scopes` | — |
| question.rs:92 | `question` | push/pop | `b.scopes` | — |
| range.rs:483 | `range_value` | len (error watermark) | `errors` | — |
| range.rs:541 | `range_from` | len (error watermark) | `errors` | — |
| range.rs:634 | `open_ends` | len (error watermark) | `errors` | — |
| recipe.rs:11 | `recipe` | push/pop | `b.scopes` | — |
| recipe.rs:139 | `fn_item_value` | push/pop | `b.scopes` | — |
| resolved.rs:224 | `resolve` | clone | `b.item` | — |
| resolved.rs:238 | `close_scope` | clone | `b.item` | — |
| resolved.rs:253 | `read_unbound` | clone | `b.item` | — |
| resolved.rs:266 | `bound_lambda` | take | `b.recorded.unbound_reads` | line 269 |
| resolved.rs:323 | `unrecorded` | replace | `b.recorded.on` | line 325 |
| stmt.rs:187 | `scoped_block` | len | `b.group` | line 196 |
| stmt.rs:189 | `scoped_block` | len | `globals` | — |
| stmt.rs:190 | `scoped_block` | copy | `checks_kept` | line 193 |
| stmt.rs:191 | `scoped_block` | len | `b.frames` | line 194 |
| stmt.rs:595 | `matched_value` | push/pop | `b.scopes` | — |
| stmt.rs:620 | `if_then` | replace | `b.filter_is` | — |
| stmt.rs:621 | `if_then` | len | `b.is_only` | line 625 |
| stmt.rs:1214 | `lend_stmt` | clone | `b.ret` | — |
| stmt.rs:1237 | `stmt` | replace | `b.rhs_extent` | line 1239 |
| stmt.rs:1244 | `stmt_kind` | push/pop | `b.scopes` | — |
| stmt.rs:1299 | `stmt_kind` | clone | `b.ret` | — |
| stmt.rs:1421 | `with_stmt` | len | `b.frames` | line 1427 |
| stmt.rs:1460 | `block_keeping` | replace | `checks_kept` | line 1462 |
| stmt.rs:1687 | `checked_as` | push/pop | `b.scopes` | — |
| top.rs:113 | `library_const` | replace | `b` | — |
| top.rs:115 | `library_const` | take | `made` | line 141 |
| top.rs:116 | `library_const` | replace | `copy` | line 141 |
| top.rs:117 | `library_const` | len (error watermark) | `errors` | — |
| top.rs:131 | `library_const` | take | `b.locals` | — |
| top.rs:142 | `library_const` | replace | `b` | — |
| unify.rs:39 | `nested` | replace | `b` | line 45 |
| unify.rs:40 | `nested` | replace | `copy` | line 45 |
| unify.rs:41 | `nested` | replace | `inst` | line 45 |
| unify.rs:43 | `nested` | replace | `checks_kept` | line 45 |
| unify.rs:1000 | `held_parts` | push/pop | `b.scopes` | — |
| unify.rs:1085 | `coerce` | push/pop | `b.scopes` | — |
| variants.rs:213 | `construct` | replace | `b.module` | line 228 |
| variants.rs:214 | `construct` | replace | `b.item` | line 230 |
| variants.rs:216 | `construct` | replace | `b.recorded.on` | line 229 |
| variants.rs:217 | `construct` | replace | `b.scopes` | line 231 |
| variants.rs:218 | `construct` | replace | `b.generics` | line 234 |
| variants.rs:219 | `construct` | clone | `b.shown` | line 235 |
| variants.rs:223 | `construct` | take | `b.self_local` | line 232 |
| variants.rs:224 | `construct` | replace | `b.made` | line 233 |
| variants.rs:430 | `match_` | push/pop | `b.scopes` | — |
| variants.rs:444 | `match_` | copy | `b.joining` | line 508 |
| variants.rs:453 | `match_` | len (error watermark) | `errors` | — |

### 3c. Set → clear pairs (flag or context written twice in one fn)

| Fn (start) | Field | Writes (line: value) |
|---|---|---|
| `answers.rs:38 finish_copy` | `copy` | 42: ask.k; 45: 0 |
| `assign.rs:94 assign` | `b.assigning` | 119: bare.then_some(target_at); 121: None |
| `assign.rs:512 keep_expr` | `b.kept` | 529: Some(t); 535: None |
| `call.rs:993 args` | `b.no_view` | 1126: formals[i].grows; 1128: false |
| `expr.rs:823 index_one` | `b.indexed_again` | 832: Some((span, self.at(key))); 835: None |
| `growing.rs:152 grows_of` | `b.item` | 180: caller_d.item.clone(); 208: item |
| `growing.rs:152 grows_of` | `b.generics` | 181: caller_d.generics.clone(); 209: generics |
| `ifs.rs:10 if_chain` | `b.joining` | 20: want.is_none() && valued; 35: was_joining; 37: want.is_none(); 52: was_joining |
| `lambda.rs:206 lambda_of` | `b.ret` | 337: ret.clone(); 387: saved_ret |
| `lib.rs:1200 finished` | `b.item` | 1217: off.clone(); 1223: off.clone(); 1244: off.clone(); 1349: at.item.clone(); 1397: outer; 1428: off.clone() |
| `lib.rs:1669 check_fn` | `b.decl` | 1684: Some(id); 1883: None |
| `lib.rs:1669 check_fn` | `b.module` | 1689: f.module; 1885: self.program |
| `lib.rs:1669 check_fn` | `b.generics` | 1693: f.generics.clone(); 1890: Vec::new() |
| `lib.rs:1669 check_fn` | `b.n_sets` | 1695: f.n_sets + f.n_ret_sets; 1891: 0 |
| `lib.rs:1669 check_fn` | `b.scopes` | 1707: vec![HashMap::new()]; 1893: vec![HashMap::new()] |
| `lib.rs:1669 check_fn` | `b.self_local` | 1709: None; 1714: Some(self.add_local(&f.self_name, ty)); 1892: None |
| `lib.rs:1669 check_fn` | `b.region` | 1735: (f.region.clone()).map(\|(l, t)\| (l, map_; 1886: None |
| `loops.rs:10 walk_value` | `b.allow_region` | 46: true; 53: false |
| `loops.rs:413 walk_iter` | `b.allow_region` | 421: matches!(iter, next::Expr::Call(_) \| nex; 423: false |
| `loops.rs:433 yield_all` | `b.allow_region` | 442: matches!(it, next::Expr::Call(_) \| next:; 444: false |
| `memo.rs:23 memo_fn` | `b.nested` | 188: Some(wrap_id); 197: None |
| `memo.rs:23 memo_fn` | `b.recur` | 189: Some(name.clone()); 198: None |
| `nested.rs:88 nested_fn` | `b.nested` | 113: Some(id); 117: None |
| `nested.rs:88 nested_fn` | `b.recur` | 114: name.map(str::to_string); 118: None |
| `pair.rs:100 lender_root` | `b.allow_region` | 102: true; 104: false |
| `place.rs:228 place_rest` | `place_bound` | 244: true; 269: false |
| `stmt.rs:981 let_value` | `b.recur` | 1006: Some(n.to_string()); 1010: None |
| `variants.rs:430 match_` | `b.joining` | 486: true; 508: was_joining |

### 3d. Scope stack `b.scopes`: who pushes and pops it

The helpers are `open_scope` (stmt.rs:172, push) and `close_scope` (resolved.rs:235, pop plus recording `Scoped`). The fns below push or pop `b.scopes` directly or through those helpers. The push and pop counts differ in some fns because a helper does the other half.

| Fn | open_scope | close_scope | direct push | direct pop/truncate |
|---|---|---|---|---|
| `call.rs:1344 check_jagged` | 0 | 0 | 1 | 1 |
| `cell.rs:257 lend_cell` | 0 | 0 | 1 | 1 |
| `expr.rs:1500 coalesce` | 0 | 0 | 1 | 1 |
| `expr.rs:1551 compare` | 0 | 0 | 1 | 4 |
| `ifs.rs:82 if_arm` | 0 | 1 | 0 | 0 |
| `ifs.rs:114 bodiless` | 0 | 1 | 0 | 0 |
| `lambda.rs:206 lambda_of` | 0 | 1 | 1 | 0 |
| `list.rs:142 list_literal` | 0 | 0 | 1 | 1 |
| `list.rs:224 comp_of` | 0 | 1 | 1 | 0 |
| `list.rs:248 fill_over` | 0 | 1 | 1 | 0 |
| `list.rs:342 map_literal` | 0 | 0 | 1 | 1 |
| `loops.rs:189 walk_each` | 0 | 1 | 1 | 0 |
| `loops.rs:307 for_loop` | 0 | 2 | 2 | 0 |
| `pair.rs:114 through_lender` | 0 | 0 | 1 | 1 |
| `question.rs:92 question` | 0 | 0 | 1 | 1 |
| `recipe.rs:11 recipe` | 0 | 0 | 1 | 1 |
| `recipe.rs:139 fn_item_value` | 0 | 0 | 1 | 1 |
| `resolved.rs:235 close_scope` | 0 | 0 | 0 | 1 |
| `resolved.rs:372 check_refused_table` | 1 | 1 | 0 | 0 |
| `stmt.rs:13 scope` | 0 | 0 | 1 | 0 |
| `stmt.rs:172 open_scope` | 0 | 0 | 1 | 0 |
| `stmt.rs:180 scoped_block` | 1 | 1 | 0 | 0 |
| `stmt.rs:456 cond_binding` | 0 | 0 | 1 | 0 |
| `stmt.rs:595 matched_value` | 0 | 0 | 1 | 1 |
| `stmt.rs:611 if_then` | 0 | 1 | 0 | 0 |
| `stmt.rs:1244 stmt_kind` | 0 | 1 | 1 | 1 |
| `stmt.rs:1687 checked_as` | 0 | 0 | 1 | 1 |
| `unify.rs:1000 held_parts` | 0 | 0 | 1 | 1 |
| `unify.rs:1085 coerce` | 0 | 0 | 1 | 1 |
| `variants.rs:430 match_` | 0 | 1 | 2 | 1 |

### 3e. Fields drained (taken without restore) at body close

- `b.defaulted`: lib.rs:1653 `close_body`.
- `b.default_int`, `b.obligations`: oblige.rs:57, 78, 250 `solve`.
- `b.unsolved`: call.rs:148 `unfixed_targs`.
- `b.rejects`: call.rs:170 `rejected_defaults`.
- `b.records`, `b.adds`: lambda.rs:111, 129 `settle_records`.
- `b.foreign`, `b.foreign_reads`: lib.rs:1660-1661 `foreign_text`.
- `b.locals`: lib.rs:1865 `check_fn`.
- `b.calls`: split_off at lib.rs:1881.
- `inst_done`, `walk_errs`: instances.rs:47-48.
- `added`: instances.rs:206 `own_adds`.
- `ctx_pending`: instances.rs:210 `asked_copies`.
- `errors`: answers.rs:83 `finish_instance`.

## 4. Call graph of the main entry points

Each node shows its raw line count in brackets, then file:line. This is the spine; Appendix B lists every callee of every spine fn.

```text
driver (cpl-driver linked.rs / lib.rs:747)
└─ Checker::new [102] lib.rs:981                      builds Infer, reads top answer (read_top)
   ├─ Checker::finish → finished [287] lib.rs:1200     top level as `main`
   │   ├─ hoisted / top_item [23] top.rs:65 → stmt | const_stmt | domain_stmt | memo_fn
   │   ├─ items_placed / let_name / call_root
   │   ├─ close_body [7] → solve(false), settle_defaults, solve(true)
   │   ├─ settle_records [43], settle_globals, own_global_sets
   │   └─ zonk_stmt [64] → zonk_expr [91]; unfixed_targs [18]; rejected_defaults [28]; unexplained_top
   ├─ finish_body / finish_walks / finish_copy (answers.rs:14-48) → check_fn
   ├─ finish_ret → nested [10] unify.rs:38 → check_fn          (fresh Body)
   ├─ finish_instance → check_instance [24] instances.rs:34 → nested → check_fn
   └─ finish_const → library_const [91] top.rs:88 → expr, coerce, close_body, zonk_expr  (fresh Body)

check_fn [236] lib.rs:1669
├─ b.open (nest.rs:88) … b.reopen (nest.rs:108)
├─ add_local, fresh_sets [37], open_holes, assumed_defaults [21], falls_through
├─ body by form: block [9] | tail_block [23] | scoped_block [56] (yield_all/lend_stmt)
│               | expr [17] | extent | synth_body [156] | trait_dispatch [31] | domain_op
├─ coerce [373]                                     result to `ret`
├─ close_body [7] → solve [212]
├─ zonk_fn [16] → zonk_expr [91], report_decided
└─ settle_records [43], unfixed_targs [18], unexplained_errors [25], rejected_defaults [28], names_since

block [9] stmt.rs:236 → scoped_block [56] → entries [94] stmt.rs:278
entries → declare_nested [53], memo_fn [196], nested_fn [48], domain_stmt [60], local_decl [25],
          place_block [26], if_stmt [27], tail_value [22], coerce, stmt [19]
stmt [19] stmt.rs:1225 → stmt_kind [124] stmt.rs:1244, settle_list_doms [9]
stmt_kind → let_stmt [61], expr_stmt [12], assign [78], framed_loop [40], for_clauses [20],
            break_to [29], yield_all [20], lend_stmt [47], bool_cond [22], if_stmt [27],
            with_stmt [54], block_keeping [10], block, expr, coerce

expr [17] expr.rs:506 → extent [37] (for `?`), deciding/decided (log), expr_as_typed [81] expr.rs:523
expr_as_typed → 37 forms: literal [47], name_value [15] → name [96], tuple [36], map_literal [74],
                comp_of [22], table [107], record_update [81], generic_value [60], op_value [39],
                field_fn [30], prefix [48], bin_expr [20] → binary [95], compare [124], range [47],
                call [6], index_value [39] → index_one [67], field_value [13], question [34],
                lambda_expr [19] → lambda_of [212], if_expr [26] → if_chain [72], match_ [116], …

call [6] expr.rs:892 → call_value_of [155] expr.rs:932, check_refused_args [21]
call_value_of → member [249] (callee `a.f`), call_named [25] → call_of [224], call_value [80] (closure),
                trait_own_call [31], domain_from [25], variant [22], free_form_call/tests, io_args [19], args [276]
call_of [224] call.rs:269 → overload_for [24], fnref [36], convert_value [54], construct [111],
                fields_ctor [103], recv_arg [19], call_fn [112]
call_fn [112] call.rs:551 → place_form [18], shaped [22], formals [37], fresh_sets [37], args [276],
                unify [14], oblige [15], solve [212], lend_args [69], recipe [125]
args [276] call.rs:993 → resolve_labels, pack_variadic [50], formal_arg [7] → indexed_arg/read_arg/arg,
                default_arg [42], settle_defaults [15], check_jagged [25], hoist_indices [61], solve [212]
member [249] member.rs:904 → ctx_read [45], module_member [55], type_static [81], named_type_static [63],
                trait_call [42], domain_member [42], call_of [224], call_fn [112], member_on [222]
member_on [222] member.rs:1179 → bound_trait_call [65], call_method [20], extension [17], coerce [373],
                unify [14], overload_for [24], call_value [80], no_member [69]
call_member [45] member.rs:95 → fnref, oblige [15], solve [212], coerce [373]

unify [14] report.rs:7 → unify_now [65] unify.rs:443 → shallow_var, occurs [15], unify_set [68]
coerce [373] unify.rs:1085 → unify [14], coerce_by [71], return_fresh [22], held_parts [39],
                domain_fn_of [51], range_end [46], proved_store [20], unify_set [68], read_through [9], …
oblige [15] oblige.rs:13 → pushes b.obligations (no callees)
solve [212] oblige.rs:52 → meet [113] oblige.rs:457 → take_impl [50], param_impl [29], blanket [10];
                widened_targ [18], poison [12], row_missing [18], unmet_field [20], ambiguous [8]
```

Reachable from `check_fn` by the scanner's edges: **824 fns, 20697 raw lines**. The crate has 978 top-level fns.

*(inference)* The spine is one mutually recursive cluster. `expr`→`call`→`args`→`expr`, `expr`→`lambda_of`→`block`→`stmt`→`expr`, `coerce`→`coerce` and `member`→`call_of` all close loops, and every node reads and writes the shared `Infer`/`Body`. No layer boundary shows in the edges: `coerce` (unify.rs) calls domain and range fns, and `solve` is called from `call_fn`, `args`, `call_member` and `close_body`.

## 5. Long fns and oversized files

### 5a. Fns over 80 lines

| Fn | Site | Lines | arch-allow cap | What it does |
|---|---|---|---|---|
| `Infer::coerce` | unify.rs:1085-1457 | 373 | 350 | Check-mode conversion of a typed value to `want`: fresh-domain returns, `T`→`?T`, Int→struct/position/cut, ranges and proved stores, fn-value sets, views; else unify and report. *(from code and callees)* |
| `Checker::finished` | lib.rs:1200-1486 | 287 | 270 | Top-level answer: orders top-level items (hoisted consts, `@!multitest`, tool roots, place bindings, constant values), checks them, closes, settles sets and globals, zonks, reports unfilled globals. *(from code)* |
| `Infer::args` | call.rs:993-1268 | 276 | 260 | The arguments of a call bound to its parameters: positional ones in order, named ones by label, the rest from their defaults (R06.1.5). *(doc)* |
| `Infer::member` | member.rs:904-1152 | 249 | 240 | `base.name` read or called: tuple `.N`, contexts, module members, memo `clear`, statics on types/domains/bounds, traits, then `member_on` on the checked receiver. *(from callees)* |
| `Infer::check_fn` | lib.rs:1669-1904 | 236 | 210 | Checks one fn body: per-fn resets, binds params, picks the body form (block / expr / intrinsic / synth / trait dispatch / generator / lender), coerces to `ret`, closes, zonks, restores. *(from code)* |
| `Infer::call_of` | call.rs:269-492 | 224 | 220 | A call of `named`, which the call writes as `n`. *(doc)* |
| `Infer::member_on` | member.rs:1179-1400 | 222 | 210 | `name` read or called on `recv`, which is checked already: a field-fn value `.name` reads it on its parameter this way. *(doc)* |
| `Infer::lambda_of` | lambda.rs:206-417 | 212 | 200 | A lambda made from its parameters, result and body (R06.1): a written `(a, b) => e`, a nested `fn`, or a fn value the checker makes (`xs.map(bump)`). *(doc)* |
| `Infer::solve` | oblige.rs:52-263 | 212 | 190 | Discharges `b.obligations`: on the last pass `default_int`→`Int`; meets each bound through impls, widens, poisons or reports unmet. *(from code and callees)* |
| `Infer::memo_fn` | memo.rs:23-218 | 196 | 190 | A `@memo(word)` fn `fd`, in a block or at the top level, `rest` the statements after it. *(doc)* |
| `Infer::synth_body` | synth.rs:13-168 | 156 | 160 | The body `b` of made fn `f`, its receiver and parameters bound to `params`. *(doc)* |
| `Infer::call_value_of` | expr.rs:932-1086 | 155 | 150 | `callee(args)`: dispatches on the callee: local closure, member call, constructor/conversion, domain, variant, named fn, io, free forms. *(from callees)* |
| `Infer::op_call` | expr.rs:367-498 | 132 | 130 | `a < b`, `a == b` and the rest on a type that is not a number: its `Ord` or `Eq` fn, from the bound on a type parameter or the type's impl (R08.1.5). *(doc)* |
| `Infer::recipe` | recipe.rs:11-135 | 125 | 130 | `gen(args)` as a value: the `@role(recipe)` struct around a closure whose body walks the call. *(doc)* |
| `Infer::compare` | expr.rs:1551-1674 | 124 | 120 | `a < b`, a chain `a <= b < c`, and `x in xs`. *(doc)* |
| `Infer::stmt_kind` | stmt.rs:1244-1367 | 124 | 130 | Dispatches one statement: let, expr, assign, loops (framed or not), break/continue, yield/lend, return, assert, if, with, unchecked. *(from code)* |
| `Infer::fields_walk` | fields.rs:120-235 | 116 | 120 | `for pat in fields(a, b): body`, unrolled: `body` once per field in declaration order, with `pat` bound to that field (decision 28.1); over an enum, once per field of the variant each value is, run when all are that vari *(doc)* |
| `Infer::match_` | variants.rs:430-545 | 116 | 110 | `match x: arms`: the first arm whose pattern `x` matches and whose guard holds, with the names it binds in scope; every value is met by an arm (R02.7.2, R02.7.4, R01.10). *(doc)* |
| `Infer::meet` | oblige.rs:457-569 | 113 | 100 | Whether type `t` meets trait ref `r`: `Copy` by shape, alias supertraits, parameter bounds, impls, blankets; `None` while unknown. *(from code and doc at oblige.rs:423)* |
| `Infer::refute` | pattern.rs:293-405 | 113 | 120 | `pat` against the place `v`: the test that holds when it matches, `None` when it always does. *(doc)* |
| `Infer::call_fn` | call.rs:551-662 | 112 | 110 | A call of a resolved fn: refusal, place form, formals, args, result unify, oblige and solve, lend args. *(from code and callees)* |
| `Infer::construct` | variants.rs:133-243 | 111 | 110 | `S(args)`: the fields of struct `d` from `args`, given its type and set arguments. *(doc)* |
| `free_vars` | free.rs:47-154 | 108 | 110 | `top`: the code is top-level, where every binding, a lambda's parameters too, is a global. *(doc)* |
| `Infer::table` | range.rs:181-287 | 107 | 100 | `[D] k => e`: one cell per position of `D` in its walk order, which is the list `[e for k in D]` where a `[D]T` is wanted (R02.8.2). *(doc)* |
| `Infer::for_loop` | loops.rs:307-411 | 105 | 100 | `for pat in iter: body`: a declared domain's ordinals, a closed range of `Int`s, or a value walked through its `Seq` (R06.3). *(doc)* |
| `Infer::fields_ctor` | fields.rs:315-417 | 103 | 110 | `P(e for pat in fields(..))`: struct `d` at `targs`, each field the value of `e` with that field's type expected and `pat` bound to the values' field there; `fields(P)` names the type and binds nothing (decision 28.9). *(doc)* |
| `Checker::new` | lib.rs:981-1082 | 102 | 100 | `Checker::new`: builds `Infer` from the views and reads the top-level answer. *(from code)* |
| `Infer::let_parts` | stmt.rs:713-814 | 102 | 100 | `let (a, b) = v` or `let {x, y: q} = v`: `v` held once, then each part bound to its field. *(doc)* |
| `Infer::open_ends` | range.rs:625-724 | 100 | 100 | `lo..` or `..hi`: the open end runs to `Int.MAX` or the end of the given end's domain, or starts at 0 or the domain's first value (R01.8.4, R04.4.8, R04.4.10). *(doc)* |
| `Infer::cell_method` | cell.rs:348-443 | 96 | 100 | `g[i].m(args)` as a statement, `m` a method that writes its receiver: the indices, then the arguments, are read once; then `g`'s `IndexedMut` lends cell `i` and `m` runs on it (R12.4.6). *(doc)* |
| `Infer::name` | name.rs:45-140 | 96 | 100 | A bare name: own lambda, locals, `self` fields, consts, fns, domains, variants, else unknown-name diagnostics. *(from code and callees)* |
| `Infer::alternatives` | pattern.rs:550-645 | 96 | 100 | `p \| q`: the first alternative that matches binds the names, which each one binds alike. *(doc)* |
| `Infer::binary` | expr.rs:24-118 | 95 | 90 | Arithmetic on two typed operands: Int→struct conversion beside a struct operand, `?T` lifting, operator traits, position arithmetic. *(from code)* |
| `Infer::entries` | stmt.rs:278-371 | 94 | 90 | A block's entries in order, the last expression its value when `valued`. *(doc)* |
| `Infer::new_list` | list.rs:20-110 | 91 | 90 | A new empty list in local `name`, the `@literal("[]")` trait's first fn with room for `room`, of the type `want` names when it has that trait and else a `List` of the element type it gives (R01.8.8). *(doc)* |
| `Infer::library_const` | top.rs:88-178 | 91 | 90 | A library const's initializer checked as its own Body (cycle guard, fresh Body, zonk, settle). *(from code)* |
| `Infer::zonk_expr` | zonk.rs:88-178 | 91 | 100 | Replaces solved variables throughout a `TExpr` tree, recording calls. *(from code)* |
| `Infer::useful` | pattern.rs:948-1036 | 89 | 90 | A value of the types `tys` that `q` matches and no row does, if there is one. *(doc)* |
| `Infer::lend_cell` | cell.rs:257-344 | 88 | 90 | Runs `inner` while cell `key` of `b` is lent, through the `at` of `b`'s `IndexedMut` (R12.4.6). *(doc)* |
| `Infer::refute_ctor` | pattern.rs:427-514 | 88 | 90 | `E.V(p, q)`, `some(p)` or the domain pattern `V(j)` against `v`. *(doc)* |
| `Infer::let_else` | stmt.rs:1047-1131 | 85 | 90 | `let p = x else: leave`: the block runs when `x` does not match `p`, whose names are bound after it (R01.6.2). *(doc)* |
| `Infer::expr_as_typed` | expr.rs:523-603 | 81 | — | Dispatch over the expression forms (37 callees). *(from code)* |
| `Infer::type_static` | member.rs:518-598 | 81 | — | `T.f(args)`, as `V.cuts.count`: a fn without `self` of a trait `T` implements, or of a bound when `T` is a parameter, as a made fn's `A.count` is. *(doc)* |
| `Infer::record_update` | variants.rs:295-375 | 81 | — | Record update of `base` with `updates`. *(from signature)* |

Some fns are over 80 raw lines but have no `arch-allow` row: `expr_as_typed` (81), `type_static` (81), `record_update` (81), `useful` (89), `refute_ctor` (88), `let_else` (85), `alternatives` (96), `name` (96), `entries` (94), `zonk_expr` (91) and `library_const` (91). *(inference)* `xtask arch` must count them under 80, e.g. by skipping comments or blank lines; for the fns that do have a row, its cap is the arch count rounded up to 10 (xtask/src/arch.rs:175).

### 5b. Files over the 800-line cap (`xtask/src/arch.rs:10`)

| File | Lines | arch-allow cap |
|---|---|---|
| lib.rs | 1975 | 1975 |
| stmt.rs | 1870 | 1875 |
| expr.rs | 1768 | 1775 |
| unify.rs | 1738 | 1750 |
| call.rs | 1639 | 1650 |
| member.rs | 1473 | 1475 |
| pattern.rs | 1106 | 1125 |
| range.rs | 1083 | 1100 |
| domain.rs | 943 | 950 |

The nine files total 13,595 lines (51% of the crate's 26,839). The crate has 63 files. `check.md` §6 budgets "< 15,000 lines in 6 layer modules (today 23.3k flat)"; the crate is now 26.8k.

## Appendix A. Every use site per field

### Infer

**`Infer.items`** `&'a dyn Items` (lib.rs:555). W=0, R=312.

- W: —
- R: answers.rs:16 `finish_body`; answers.rs:74 `finish_instance`; assign.rs:432,437 `assign_place`; call.rs:101 `convert_ctor`; call.rs:154 `unfixed_targs`; call.rs:217,219,230 `overloaded_value`; call.rs:255,260 `overload_for`; call.rs:345,346,367,370,374,388,411,442,454 `call_of`; call.rs:504 `recv_arg`; call.rs:561 `call_fn`; call.rs:673,678 `bound_call`; call.rs:756 `call_value`; call.rs:870,882 `free_form_tests`; call.rs:902 `fold_form`; call.rs:932 `nest_parts`; cell.rs:69 `set_method`; cell.rs:191 `level_key`; cell.rs:229,233 `ctor_key`; cell.rs:278,279,310 `lend_cell`; cell.rs:404 `cell_method`; cell.rs:470 `method_on`; counted.rs:62 `position_int`; counted.rs:154,155 `count_of`; counted.rs:215 `coerce_self`; decided.rs:27 `body_log`; domain.rs:187 `add_domain`; domain.rs:275 `domain_stmt`; domain.rs:424 `domain_let`; domain.rs:551 `key_run`; domain.rs:744 `top_ranges_after`; entry.rs:111 `call_root`; expr.rs:122 `op_rhs`; expr.rs:151 `operator_trait`; expr.rs:263 `fnref`; expr.rs:309 `marked_call`; expr.rs:376,384,407,432,440,469 `op_call`; expr.rs:909,917 `trait_own_call`; expr.rs:1210 `field_index`; expr.rs:1324 `string`; expr.rs:1705,1708 `tuple`; fields.rs:141,155 `fields_walk`; fields.rs:239 `field_name`; fields.rs:340,361 `fields_ctor`; from_op.rs:11 `clo_sig`; from_op.rs:79,84 `trait_dispatch`; from_op.rs:133,136 `op_bound_fn`; from_op.rs:177 `lift_item`; growing.rs:173 `grows_of`; has_bound.rs:50 `has_bound`; index.rs:106 `index_arg`; index.rs:252 `view_fn`; index.rs:348 `read_sig`; index.rs:379 `read_member_at`; index.rs:446 `key_of`; index.rs:460 `index_fn_for`; index.rs:543 `index_call`; instances.rs:253 `read_top`; lambda.rs:131 `settle_records`; lambda.rs:462 `filled`; lambda.rs:522 `defaulted_fn_value`; lambda.rs:544 `parts`; laws.rs:50 `laws_list`; laws.rs:76,78,90 `law_source`; laws.rs:164 `pool_len`; lib.rs:1135 `tool_fn`; lib.rs:1163 `sized`; lib.rs:1209 `finished`; lib.rs:1512 `trait_ctx`; lib.rs:1520 `impls`; lib.rs:1530 `body_key`; lib.rs:1537,1539 `ctx_copy`; lib.rs:1549,1565,1566,1571 `copy_under`; lib.rs:1584 `reach`; lib.rs:1682 `check_fn`; list.rs:38,39 `new_list`; list.rs:350,352,364,377 `map_literal`; lookup.rs:39 `extends`; lookup.rs:47,52,57 `extension`; lookup.rs:68 `coerced_receiver`; loops.rs:25,26,40,59 `walk_value`; loops.rs:100,106 `trait_walk`; loops.rs:159 `bound_walk`; member.rs:63 `method_call`; member.rs:104 `call_member`; member.rs:164,174,176 `lacked_trait_help`; member.rs:198,199,207 `operator_by_name`; member.rs:227,242 `hidden_by_member`; member.rs:287,288 `bound_giving`; member.rs:330 `two_traits_give`; member.rs:372 `trait_call`; member.rs:394,398 `unbound_static`; member.rs:478,480 `named_type_static`; member.rs:498 `walks_for`; member.rs:506 `walks_at`; member.rs:556,557,571,583 `type_static`; member.rs:619,620,623 `returned_by`; member.rs:636 `call_by_return`; member.rs:660 `method_bounds`; member.rs:683 `static_call`; member.rs:744 `ctx_read`; member.rs:850,861 `bound_trait_call`; member.rs:940,1006,1008,1020,1021,1029 `member`; member.rs:1216,1221,1247,1264,1298,1316,1328,1350,1378 `member_on`; member.rs:1416 `memo_clear`; members.rs:101,113,115,120,123 `statics_of`; members.rs:145,153,157 `member_names`; members.rs:177,199 `member_answer`; members.rs:269 `offered_ty`; members.rs:288 `self_bounds_met`; members.rs:315 `struct_const`; memo.rs:66 `memo_fn`; memo.rs:223 `oblige_table`; missing.rs:89 `free_fn_help`; missing.rs:114,116 `renamed`; oblige.rs:14 `oblige`; oblige.rs:38 `assumed_defaults`; oblige.rs:114,136,139,145,150,156,170,229,230 `solve`; oblige.rs:306 `stated`; oblige.rs:315 `ambiguous`; oblige.rs:426,428,432,433,434 `row_missing`; oblige.rs:453 `meets_copy`; oblige.rs:458,485,526,542 `meet`; oblige.rs:665 `blanket`; oblige.rs:677,702 `bounds_of`; pair.rs:14 `form_of`; pair.rs:32 `place_form`; pair.rs:64 `lent_recv`; pair.rs:96 `is_lender`; pair.rs:125 `through_lender`; parts.rs:72 `per_part_call`; pattern.rs:85 `enum_of`; pattern.rs:98 `field_tys`; pattern.rs:104 `variant_tys`; pattern.rs:358 `refute`; pattern.rs:485 `refute_ctor`; pattern.rs:693 `fresh_args`; pattern.rs:706,716 `fresh_in`; pattern.rs:927,932 `ctors`; pattern/destructure.rs:45,49 `destructure_said`; pattern/optional.rs:11 `present_name`; place.rs:81 `cached_struct`; range.rs:47 `domain_member`; range.rs:98 `domain_fn`; range.rs:115,116 `domain_fn_of`; range.rs:396 `built_from`; range.rs:401 `member_type`; range.rs:467 `domain_named`; range.rs:988,991,996 `domain_method`; recipe.rs:18,38,39,116,123 `recipe`; recipe.rs:140 `fn_item_value`; recipe.rs:225 `value_walk`; report.rs:30 `trace_bound`; resolved.rs:431 `resolve_record_fields`; shapes.rs:11 `shaped`; shapes.rs:39 `opt_mut_param`; stmt.rs:741 `let_parts`; stmt.rs:961 `reads_two_ways`; stmt.rs:1213 `lend_stmt`; stmt.rs:1475 `ctx_frames`; stmt.rs:1558 `body_ty_open`; stmt.rs:1589 `fill`; synth.rs:35,78,83 `synth_body`; synth.rs:183,193 `variant_each`; synth.rs:215 `enum_to_int`; synth.rs:239 `synth_static`; synth.rs:256 `called`; synth.rs:318 `field_named`; synth.rs:345 `per_field`; synth.rs:373 `made_struct`; synth.rs:460 `int_to_enum`; synth.rs:511,519 `variant_by_tag`; targs.rs:29 `generic_value`; targs.rs:122 `written_targs`; unify.rs:30 `decl_ret`; unify.rs:194 `fresh_sets`; unify.rs:337 `zonk_set`; unify.rs:510 `show`; unify.rs:530 `result_of`; unify.rs:543 `trait_sets`; unify.rs:550 `trait_ret_in`; unify.rs:684,697 `coerce_by`; unify.rs:764 `is_tuple`; unify.rs:782 `ranged_targ`; unify.rs:1181,1394 `coerce`; variants.rs:71,72 `convert_value`; variants.rs:105,106 `plain_enum`; variants.rs:154,166,167,195,205 `construct`; variants.rs:386,390 `variant`; view.rs:19 `view_as`; view.rs:146 `template_of`; view.rs:207 `has_member`; zonk.rs:48 `zonk_stmt`; zonk.rs:79 `zonk_called`

**`Infer.names`** `&'a dyn views::Names` (lib.rs:556). W=0, R=30.

- W: —
- R: call.rs:317 `call_of`; call.rs:854 `free_form_call`; call.rs:1546 `with_body_scope`; cell.rs:470 `method_on`; domain.rs:641 `static_axis`; expr.rs:1124 `self_form_unfit`; expr.rs:1193 `named`; expr.rs:1196 `fn_named`; expr.rs:1199 `struct_named`; expr.rs:1202 `is_ambiguous`; has_bound.rs:32 `has_bound`; lib.rs:1141 `tool_fn`; lib.rs:1584 `reach`; member.rs:63 `method_call`; member.rs:609,613 `returned_by`; member.rs:803 `module_member`; member.rs:1350 `member_on`; members.rs:123 `statics_of`; members.rs:158 `member_names`; members.rs:177 `member_answer`; memo.rs:45 `memo_fn`; name.rs:192 `closest_name`; name.rs:202,203 `import_fix`; range.rs:66 `axis_of`; range.rs:452 `domain_named`; stmt.rs:146 `lookup`; stmt.rs:1525 `body_ty_open`; variants.rs:425 `scoped_variant`

**`Infer.item_errors`** `&'a dyn views::ItemErrors` (lib.rs:558). W=0, R=1.

- W: —
- R: lib.rs:1587 `reach`

**`Infer.facts`** `&'a dyn views::FnFacts` (lib.rs:559). W=0, R=24.

- W: —
- R: call.rs:206 `overloaded_value`; call.rs:255 `overload_for`; call.rs:515 `recv_arg`; call.rs:563 `call_fn`; cell.rs:404 `cell_method`; lib.rs:1738,1744 `check_fn`; lookup.rs:38 `extends`; member.rs:124 `call_member`; member.rs:267 `bound_static`; member.rs:1415 `memo_clear`; name.rs:97 `name`; oblige.rs:384 `domain_var`; oblige.rs:659,662 `blanket`; oblige.rs:682,683 `bounds_of`; pair.rs:11 `form_of`; pair.rs:87 `lent_recv`; resolved.rs:310 `resolve_candidates`; unify.rs:33 `decl_ret`; unify.rs:941 `range_end`; unify.rs:976 `within`; unify.rs:1234 `coerce`

**`Infer.bodies`** `&'a dyn views::Bodies` (lib.rs:560). W=0, R=7.

- W: —
- R: lib.rs:1214,1238,1340 `finished`; lib.rs:1504 `text`; lib.rs:1748 `check_fn`; name.rs:204 `import_fix`; place.rs:12 `let_keyword`

**`Infer.rows`** `&'a dyn views::RoleRows` (lib.rs:561). W=0, R=66.

- W: —
- R: call.rs:1475 `names_io`; cell.rs:66,67 `set_method`; counted.rs:52 `is_position`; counted.rs:63 `position_int`; counted.rs:87,88 `own_domain`; domain.rs:69 `counted_domain`; domain.rs:529 `key_run`; expr.rs:34 `binary`; expr.rs:122,124 `op_rhs`; expr.rs:147,149 `operator_trait`; expr.rs:182,184 `membership`; expr.rs:375,378 `op_call`; expr.rs:1283 `string`; expr.rs:1362 `text_value`; fields.rs:21 `reflected`; from_op.rs:45 `op_item`; index.rs:96 `is_domain`; index.rs:332,334 `index_read`; laws.rs:159 `pool_len`; list.rs:28 `new_list`; loops.rs:47,48,50 `walk_value`; loops.rs:145,147 `bound_walk`; member.rs:203,205 `operator_by_name`; memo.rs:46,52 `memo_fn`; name.rs:16 `traps`; name.rs:80 `name`; oblige.rs:382 `domain_var`; oblige.rs:449 `meets_copy`; oblige.rs:660,663 `blanket`; oblige.rs:685,686 `bounds_of`; pattern/optional.rs:18 `present_pattern`; question.rs:217,219 `unwrap_method`; range.rs:94,95 `domain_fn`; range.rs:111,112 `domain_fn_of`; range.rs:177 `domain_param`; range.rs:558 `endpoint_struct`; range.rs:728 `ord_ends`; range.rs:795 `int_end`; range.rs:811 `range_of`; range.rs:987 `domain_method`; stmt.rs:1585 `fill`; stmt.rs:1666 `is_input`; synth.rs:473 `int_to_enum`; synth.rs:508 `variant_by_tag`; unify.rs:698 `coerce_by`; unify.rs:1109 `coerce`; variants.rs:53,70 `convert_value`; zonk.rs:79 `zonk_called`

**`Infer.marks`** `&'a dyn views::MarkSearches` (lib.rs:563). W=0, R=11.

- W: —
- R: counted.rs:195 `coercion`; counted.rs:204 `lent_coercion`; from_op.rs:104 `op_struct_fn`; from_op.rs:129 `op_bound_fn`; index.rs:53 `range_struct`; index.rs:70 `literal_key`; index.rs:243 `range_keyed`; index.rs:252 `view_fn`; index.rs:460 `index_fn_for`; pattern/optional.rs:11 `present_name`; view.rs:17 `view_as`

**`Infer.role_structs`** `&'a dyn views::RoleStructs` (lib.rs:564). W=0, R=26.

- W: —
- R: call.rs:605,658 `call_fn`; counted.rs:190 `coercion`; entry.rs:112 `call_root`; expr.rs:18 `list_struct`; index.rs:428 `is_cut`; lib.rs:1137 `tool_fn`; list.rs:184 `cells_wanted`; list.rs:211 `could_be`; member.rs:854,898 `bound_trait_call`; oblige.rs:192 `solve`; range.rs:46 `domain_member`; range.rs:204 `table`; range.rs:936 `cut_domain`; recipe.rs:13 `recipe`; recipe.rs:143 `fn_item_value`; recipe.rs:203 `recipe_walk`; stmt.rs:1569 `array_id`; synth.rs:387 `packed`; unify.rs:511 `show`; unify.rs:560 `optional_id`; unify.rs:660 `coerce_by`; unify.rs:735 `narrows_cells`; unify.rs:769 `is_table`; view.rs:52 `grows`

**`Infer.shapes`** `&'a dyn views::Shapes` (lib.rs:565). W=0, R=39.

- W: —
- R: call.rs:288,303,360 `call_of`; call.rs:615 `call_fn`; call.rs:918,920,926 `nest_parts`; call.rs:1459 `settle_defaults`; cell.rs:189 `level_key`; cell.rs:230 `ctor_key`; domain.rs:502,506 `declare_factors`; expr.rs:1205 `variant_named`; expr.rs:1214,1215 `field_names`; expr.rs:1686,1698 `tuple`; fields.rs:103 `at_field`; index.rs:151 `fit_key`; index.rs:291 `ranged_key`; member.rs:513 `walks_at`; member.rs:988,996,1011,1036,1070 `member`; members.rs:62 `type_named`; memo.rs:60 `memo_fn`; pattern.rs:354 `refute`; pattern/destructure.rs:49 `destructure_said`; range.rs:198,207 `table`; range.rs:329,342 `type_path`; range.rs:391 `struct_at`; range.rs:400 `member_type`; stmt.rs:745 `let_parts`; unify.rs:764 `is_tuple`; variants.rs:425 `scoped_variant`

**`Infer.methods`** `&'a dyn views::Methods` (lib.rs:566). W=0, R=17.

- W: —
- R: counted.rs:153 `count_of`; domain.rs:531 `key_run`; laws.rs:160 `pool_len`; list.rs:29 `new_list`; lookup.rs:47,57 `extension`; lookup.rs:67 `coerced_receiver`; member.rs:173 `lacked_trait_help`; member.rs:392 `unbound_static`; member.rs:553 `type_static`; member.rs:1216 `member_on`; members.rs:141,150 `member_names`; missing.rs:45 `no_member`; missing.rs:111 `renamed`; stmt.rs:1586 `fill`; view.rs:207 `has_member`

**`Infer.doms`** `&'a dyn views::DomFacts` (lib.rs:567). W=0, R=7.

- W: —
- R: call.rs:1538 `b_doms`; domain.rs:154 `place_domain`; expr.rs:376 `op_call`; lib.rs:1326 `finished`; pattern.rs:709 `fresh_in`; pattern.rs:792 `fresh_slot_of`; unify.rs:1052 `fresh_pairs`

**`Infer.tables`** `&'a dyn TypeTables` (lib.rs:568). W=0, R=9.

- W: —
- R: call.rs:311,316 `call_of`; call.rs:1545 `with_body_scope`; domain.rs:640 `static_axis`; range.rs:65 `axis_of`; range.rs:390 `struct_at`; range.rs:451 `domain_named`; stmt.rs:1524 `body_ty_open`; top.rs:92 `library_const`

**`Infer.syms`** `&'a Syms` (lib.rs:569). W=0, R=117.

- W: —
- R: call.rs:129 `call_named`; call.rs:155 `unfixed_targs`; call.rs:297,318 `call_of`; call.rs:854 `free_form_call`; call.rs:871 `free_form_tests`; call.rs:1547 `with_body_scope`; cell.rs:66,67,72 `set_method`; cell.rs:367,402,433 `cell_method`; defaults.rs:18 `default_arg`; domain.rs:81 `counted_domain`; domain.rs:145 `declare_domain`; domain.rs:153 `place_domain`; domain.rs:267 `domain_stmt`; domain.rs:335 `domain_def`; domain.rs:375 `refuse_domain`; domain.rs:413,441,442,443 `domain_let`; domain.rs:501 `declare_factors`; domain.rs:642 `static_axis`; expr.rs:124 `op_rhs`; expr.rs:147,150 `operator_trait`; expr.rs:182,185 `membership`; expr.rs:375,378 `op_call`; expr.rs:729 `field_fn`; expr.rs:777 `field_value`; expr.rs:911 `trait_own_call`; expr.rs:948,966,1013,1022,1030 `call_value_of`; expr.rs:1124 `self_form_unfit`; expr.rs:1193 `named`; expr.rs:1196 `fn_named`; expr.rs:1199 `struct_named`; expr.rs:1202 `is_ambiguous`; expr.rs:1205 `variant_named`; expr.rs:1209 `field_index`; expr.rs:1219 `method_in`; fields.rs:307 `names_built`; from_op.rs:45 `op_item`; index.rs:332,336 `index_read`; index.rs:360 `read_member`; index.rs:369 `read_member_at`; lib.rs:1141 `tool_fn`; list.rs:28 `new_list`; loops.rs:51 `walk_value`; member.rs:59 `method_call`; member.rs:203 `operator_by_name`; member.rs:264 `bound_static`; member.rs:452,466 `named_type_static`; member.rs:606 `returned_by`; member.rs:649 `call_by_return`; member.rs:748 `ctx_read`; member.rs:803 `module_member`; member.rs:916 `member`; member.rs:1215,1243 `member_on`; members.rs:35 `members_of`; members.rs:81 `type_base`; members.rs:95 `statics_of`; members.rs:167 `member_answer`; members.rs:314 `struct_const`; memo.rs:45,111 `memo_fn`; missing.rs:110,115 `renamed`; name.rs:92 `name`; name.rs:193 `closest_name`; name.rs:202 `import_fix`; oblige.rs:437 `row_missing`; pattern.rs:658 `bind_fresh`; pattern.rs:733 `owned_named`; pattern.rs:754,755,760 `hand_down`; place.rs:241 `place_rest`; question.rs:217,221 `unwrap_method`; range.rs:67 `axis_of`; range.rs:341 `type_path`; range.rs:400 `member_type`; range.rs:432,453 `domain_named`; range.rs:1030 `domain_count`; resolved.rs:278 `binds_domain`; resolved.rs:430 `resolve_record_fields`; stmt.rs:100 `top_at`; stmt.rs:145 `lookup`; stmt.rs:405 `local_decl`; stmt.rs:808,809,810 `let_parts`; stmt.rs:1483 `ctx_frames`; stmt.rs:1519,1526 `body_ty_open`; stmt.rs:1585 `fill`; targs.rs:96 `generic_method`; unify.rs:1185 `coerce`; variants.rs:160,211 `construct`; variants.rs:276 `without`; variants.rs:289 `row_update`; variants.rs:424 `scoped_variant`; view.rs:205 `has_member`

**`Infer.program`** `ModId` (lib.rs:571). W=0, R=7.

- W: —
- R: call.rs:1538 `b_doms`; lib.rs:1141,1142 `tool_fn`; lib.rs:1885 `check_fn`; stmt.rs:141,146 `lookup`; unify.rs:39 `nested`

**`Infer.top_keys`** `Vec<(ItemId, Sym, cpl_ty::ty::TopValueId)>` (lib.rs:573). W=0, R=8.

- W: —
- R: decided.rs:125 `unexplained_top`; lib.rs:1410,1451 `finished`; lib.rs:1700 `check_fn`; place.rs:243 `place_rest`; stmt.rs:94 `top_slot`; stmt.rs:102 `top_at`; unify.rs:928 `range_end`

**`Infer.dom_rows`** `cpl_items::decls::Rows` (lib.rs:576). W=2, R=4.

- W: domain.rs:187 `add_domain`; instances.rs:253 `read_top`
- R: domain.rs:186 `add_domain`; index.rs:356 `read_member`; lib.rs:1521 `impls`; members.rs:146 `member_names`

**`Infer.values`** `&'a dyn Consts` (lib.rs:578). W=0, R=8.

- W: —
- R: lib.rs:1448 `finished`; lib.rs:1718 `check_fn`; stmt.rs:1542 `body_ty_open`; top.rs:24 `const_value`; unify.rs:211 `zonk`; unify.rs:485,486 `unify_now`; unify.rs:920 `range_end`

**`Infer.keyed`** `&'a dyn Keyed` (lib.rs:580). W=0, R=2.

- W: —
- R: unify.rs:33 `decl_ret`; view.rs:104 `array_params`

**`Infer.zonking`** `std::cell::RefCell<Vec<usize>>` (lib.rs:583). W=4, R=3.

- W: unify.rs:294,296,331,339 `zonk_set`
- R: unify.rs:290,302,307 `zonk_set`

**`Infer.cyclic`** `std::cell::Cell<bool>` (lib.rs:584). W=2, R=1.

- W: unify.rs:291,303 `zonk_set`
- R: lib.rs:1443 `finished`

**`Infer.early`** `std::cell::Cell<Option<DomId>>` (lib.rs:586). W=2, R=0.

- W: lib.rs:1325 `finished`; range.rs:443 `domain_named`
- R: —

**`Infer.view_keys`** `HashMap<VarRef, (i128, i128)>` (lib.rs:588). W=3, R=1.

- W: stmt.rs:859 `let_name`; stmt.rs:930 `let_stmt`; stmt.rs:1160 `const_stmt`
- R: index.rs:76 `literal_key`

**`Infer.judge`** `Option<cpl_base::build::Judge>` (lib.rs:590). W=0, R=1.

- W: —
- R: stmt.rs:1630 `memory_peak`

**`Infer.errors`** `Vec<Msg>` (lib.rs:591). W=28, R=36.

- W: answers.rs:83 `finish_instance`; call.rs:162 `unfixed_targs`; call.rs:177 `rejected_defaults`; decided.rs:113 `unexplained_errors`; entry.rs:108 `call_root`; fields.rs:231 `fields_walk`; fields.rs:251 `field_said`; instances.rs:49,52 `check_instance`; instances.rs:182 `answered`; lib.rs:1139 `tool_fn`; lib.rs:1166 `sized`; lib.rs:1346,1363,1418,1441,1444,1448 `finished`; lib.rs:1605 `reach`; lib.rs:1718,1899 `check_fn`; oblige.rs:210 `solve`; probe.rs:32 `rewind`; probe.rs:43 `unsay`; report.rs:59 `err_help_at`; stmt.rs:1542 `body_ty_open`; top.rs:29 `const_value`; top.rs:139 `library_const`
- R: answers.rs:19 `finish_body`; answers.rs:40 `finish_copy`; call.rs:149 `unfixed_targs`; call.rs:621,625 `call_fn`; call.rs:778,780 `call_value`; call.rs:1008,1070 `args`; decided.rs:91 `unexplained_errors`; fields.rs:129,177,220,229,230 `fields_walk`; fields.rs:247 `field_said`; fields.rs:404 `fields_ctor`; instances.rs:45,51 `check_instance`; lib.rs:1073 `new`; lib.rs:1150 `misdeclared`; lib.rs:1409,1475 `finished`; lib.rs:1604 `reach`; lib.rs:1678 `check_fn`; probe.rs:21 `mark`; probe.rs:54 `erred_since`; range.rs:483 `range_value`; range.rs:541 `range_from`; range.rs:618 `range_built`; range.rs:634,640 `open_ends`; top.rs:28 `const_value`; top.rs:117 `library_const`; variants.rs:453,456 `match_`

**`Infer.lambdas`** `HashMap<LambdaId, LambdaInfo>` (lib.rs:592). W=11, R=11.

- W: answers.rs:77 `finish_instance`; instances.rs:259 `read_top`; lambda.rs:113,119 `settle_records`; lambda.rs:192 `new_lambda`; lambda.rs:395,396 `lambda_of`; lambda.rs:637 `mark_owned`; memo.rs:101 `memo_fn`; nested.rs:37 `declare_nested`; recipe.rs:186 `fn_item_value`
- R: answers.rs:20 `finish_body`; answers.rs:40 `finish_copy`; answers.rs:53 `finish_const`; answers.rs:78 `finish_instance`; call.rs:742 `call_value`; from_op.rs:35,36 `clo_sig`; growing.rs:164 `grows_of`; instances.rs:218 `made_lambdas`; lambda.rs:617 `lambda_id`; nested.rs:178 `captures_set`

**`Infer.ids`** `Ids` (lib.rs:595). W=1, R=0.

- W: instances.rs:44 `check_instance`
- R: —

**`Infer.made`** `[u32; 4]` (lib.rs:597). W=7, R=5.

- W: domain.rs:804 `value_range_as`; lambda.rs:11 `dom_key`; lambda.rs:43 `set_call`; lambda.rs:186 `new_lambda`; lib.rs:1686,1884 `check_fn`; top.rs:115 `library_const`
- R: domain.rs:803 `value_range_as`; lambda.rs:36 `dom_nth`; lambda.rs:42 `set_call`; lambda.rs:185 `new_lambda`; top.rs:141 `library_const`

**`Infer.fn_at`** `u32` (lib.rs:599). W=1, R=1.

- W: lib.rs:1687 `check_fn`
- R: lambda.rs:13 `dom_key`

**`Infer.copy`** `u64` (lib.rs:601). W=4, R=8.

- W: answers.rs:42,45 `finish_copy`; top.rs:116 `library_const`; unify.rs:40 `nested`
- R: domain.rs:807 `value_range_as`; lambda.rs:20 `dom_key`; lambda.rs:46 `set_call`; lambda.rs:189 `new_lambda`; resolved.rs:231 `recording`; top.rs:141 `library_const`; unify.rs:42,45 `nested`

**`Infer.inst`** `Option<Vec<Ty>>` (lib.rs:604). W=3, R=10.

- W: lib.rs:1673,1677 `check_fn`; unify.rs:41 `nested`
- R: fields.rs:78 `shapes`; fields.rs:247 `field_said`; fields.rs:309 `names_built`; lib.rs:1895 `check_fn`; oblige.rs:283 `met_as`; unify.rs:42,45 `nested`; unify.rs:86 `shallow`; unify.rs:203 `zonk`; view.rs:142 `template_of`

**`Infer.per_instance`** `HashSet<FnId>` (lib.rs:607). W=2, R=2.

- W: fields.rs:65 `shapes`; fields.rs:291 `param_fields_ctor`
- R: answers.rs:25 `finish_body`; answers.rs:35 `finish_walks`

**`Infer.needs_array`** `std::collections::BTreeSet<(FnId, usize)>` (lib.rs:610). W=1, R=1.

- W: view.rs:157 `read_as_array`
- R: view.rs:212 `array_reads`

**`Infer.walks_only`** `bool` (lib.rs:613). W=1, R=0.

- W: answers.rs:33 `finish_walks`
- R: —

**`Infer.inst_done`** `Vec<Ty>` (lib.rs:615). W=2, R=0.

- W: instances.rs:47 `check_instance`; lib.rs:1896 `check_fn`
- R: —

**`Infer.walk_errs`** `Vec<Msg>` (lib.rs:617). W=2, R=0.

- W: fields.rs:256 `field_said`; instances.rs:48 `check_instance`
- R: —

**`Infer.globals`** `Vec<Local>` (lib.rs:618). W=7, R=28.

- W: lambda.rs:95 `settle_globals`; lib.rs:1094 `fresh_dom`; lib.rs:1355 `finished`; member.rs:1438 `row_mut`; stmt.rs:57,65 `bind`; stmt.rs:120 `slot`
- R: lambda.rs:73,75 `own_global_sets`; lambda.rs:92,93 `settle_globals`; lib.rs:1105 `fresh_dom`; lib.rs:1377,1378,1401,1412,1434 `finished`; member.rs:1429,1431 `row`; name.rs:188,191 `closest_name`; nested.rs:207 `enter_move`; stmt.rs:53,58,76 `bind`; stmt.rs:95 `top_slot`; stmt.rs:121 `slot`; stmt.rs:134,148,153 `lookup`; stmt.rs:189,212 `scoped_block`; unify.rs:650 `literal_len`; unify.rs:879,883 `constant`

**`Infer.global_names`** `HashMap<String, LocalId>` (lib.rs:619). W=1, R=2.

- W: stmt.rs:61 `bind`
- R: name.rs:191 `closest_name`; stmt.rs:151 `lookup`

**`Infer.top_slots`** `Vec<LocalId>` (lib.rs:622). W=1, R=8.

- W: place.rs:257 `place_rest`
- R: decided.rs:125 `unexplained_top`; lib.rs:1410,1451 `finished`; lib.rs:1700 `check_fn`; stmt.rs:53,54 `bind`; stmt.rs:95 `top_slot`; unify.rs:929 `range_end`

**`Infer.top_filled`** `Vec<bool>` (lib.rs:624). W=1, R=1.

- W: stmt.rs:52 `bind`
- R: lib.rs:1410 `finished`

**`Infer.place_bound`** `bool` (lib.rs:626). W=3, R=1.

- W: place.rs:244,251,269 `place_rest`
- R: cell.rs:265 `lend_cell`

**`Infer.param_adds`** `HashMap<(FnId, usize), Vec<Member>>` (lib.rs:627). W=3, R=0.

- W: instances.rs:200 `own_adds`; lambda.rs:141,144 `settle_records`
- R: —

**`Infer.global_adds`** `HashMap<(usize, usize), Vec<Member>>` (lib.rs:629). W=3, R=0.

- W: instances.rs:203 `own_adds`; lambda.rs:147,150 `settle_records`
- R: —

**`Infer.added`** `HashMap<AddedId, (FnRef, usize)>` (lib.rs:631). W=4, R=0.

- W: instances.rs:206 `own_adds`; lambda.rs:49 `set_call`; lambda.rs:122,124 `settle_records`
- R: —

**`Infer.domains`** `Domains` (lib.rs:632). W=10, R=35.

- W: domain.rs:84,91 `counted_domain`; domain.rs:157 `place_domain`; domain.rs:184 `add_domain`; domain.rs:349,358 `domain_def`; domain.rs:496 `declare_factors`; instances.rs:256 `read_top`; lib.rs:1086 `declared_dom`; lib.rs:1108 `fresh_dom`
- R: answers.rs:21 `finish_body`; answers.rs:41 `finish_copy`; answers.rs:79,94 `finish_instance`; call.rs:539,540 `same_keys`; counted.rs:24 `anonymous_position`; counted.rs:237 `counts_from_zero`; domain.rs:156 `place_domain`; index.rs:182,187 `fit_key`; index.rs:434 `int_keyed`; instances.rs:193 `answered`; instances.rs:244 `read_top`; lib.rs:1367,1440,1482 `finished`; pattern.rs:671 `fresh_from`; range.rs:228,229 `table`; range.rs:292 `converts`; range.rs:410 `domain_from`; range.rs:442 `domain_named`; range.rs:928 `int_cuts`; stmt.rs:226 `scoped_block`; stmt.rs:1640 `memory_peak`; stmt.rs:1728 `position`; stmt.rs:1754 `cut_ordinal`; unify.rs:512 `show`; unify.rs:662 `coerce_by`; unify.rs:1079 `return_fresh`; unify.rs:1125,1129 `coerce`; variants.rs:61 `convert_value`; variants.rs:583 `set_owned_ends`

**`Infer.fresh_eq`** `Vec<(DomId, DomId)>` (lib.rs:635). W=1, R=1.

- W: unify.rs:1078 `return_fresh`
- R: lib.rs:1633 `zonk_fn`

**`Infer.as_body`** `std::cell::RefCell<AsBody>` (lib.rs:637). W=2, R=1.

- W: lib.rs:1637,1644 `zonk_fn`
- R: unify.rs:243 `zonk`

**`Infer.none_lets`** `HashSet<VarRef>` (lib.rs:639). W=1, R=1.

- W: stmt.rs:830 `let_bind`
- R: pattern.rs:268 `is_none_value`

**`Infer.ranges`** `HashMap<cpl_ty::ty::BodyRange, RangeInfo>` (lib.rs:640). W=2, R=2.

- W: domain.rs:810 `value_range_as`; instances.rs:242 `read_top`
- R: instances.rs:230 `top_written`; unify.rs:24 `range_info`

**`Infer.top_ranges`** `HashMap<SourceId, RangeInfo>` (lib.rs:643). W=1, R=1.

- W: domain.rs:800 `value_range_as`
- R: unify.rs:23 `range_info`

**`Infer.consts`** `HashMap<cpl_base::ids::ItemNo, (Local, TypedFn)>` (lib.rs:646). W=1, R=3.

- W: top.rs:175 `library_const`
- R: answers.rs:52 `finish_const`; member.rs:1430 `row`; top.rs:89 `library_const`

**`Infer.const_busy`** `HashSet<decls::ConstId>` (lib.rs:647). W=2, R=1.

- W: top.rs:102,176 `library_const`
- R: top.rs:93 `library_const`

**`Infer.checks_kept`** `Checks` (lib.rs:649). W=5, R=3.

- W: stmt.rs:193 `scoped_block`; stmt.rs:1416 `with_stmt`; stmt.rs:1460,1462 `block_keeping`; unify.rs:43 `nested`
- R: stmt.rs:190 `scoped_block`; stmt.rs:1396 `with_stmt`; unify.rs:45 `nested`

**`Infer.checks`** `Checks` (lib.rs:651). W=0, R=1.

- W: —
- R: unify.rs:43 `nested`

**`Infer.ctx_made`** `HashSet<u64>` (lib.rs:655). W=1, R=0.

- W: lib.rs:1577 `copy_under`
- R: —

**`Infer.ctx_pending`** `Vec<(FnId, u64, Vec<CtxFrame>, Vec<CtxSetting>)>` (lib.rs:656). W=2, R=0.

- W: instances.rs:210 `asked_copies`; lib.rs:1578 `copy_under`
- R: —

**`Infer.b`** `Body` (lib.rs:659). W=343, R=377.

- `b` stands for every `self.b.*` access: see the Body section.

**`Infer.log`** `cpl_base::log::Log<'a>` (lib.rs:660). W=0, R=5.

- W: —
- R: call.rs:255 `overload_for`; decided.rs:28 `body_log`; decided.rs:31 `decides`; lib.rs:1523 `impls`; report.rs:52 `err_help_at`

### Body

**`Body.doms`** `HashMap<Sym, Ty>` (lib.rs:664). W=7, R=5.

- W: defaults.rs:44 `default_arg`; domain.rs:86 `counted_domain`; domain.rs:146 `declare_domain`; domain.rs:336 `domain_def`; domain.rs:376 `refuse_domain`; lib.rs:1887 `check_fn`; pattern.rs:660 `bind_fresh`
- R: call.rs:1536 `b_doms`; defaults.rs:32,34 `default_arg`; lib.rs:1690 `check_fn`; resolved.rs:279 `binds_domain`

**`Body.types`** `HashMap<Sym, Ty>` (lib.rs:666). W=4, R=1.

- W: domain.rs:272,280,307 `domain_stmt`; stmt.rs:406 `local_decl`
- R: lib.rs:814 `made_type`

**`Body.block_doms`** `Vec<DomId>` (lib.rs:668). W=4, R=3.

- W: domain.rs:147 `declare_domain`; domain.rs:177 `declare_anonymous`; domain.rs:304 `domain_stmt`; stmt.rs:202 `scoped_block`
- R: lib.rs:1255,1366 `finished`; stmt.rs:188 `scoped_block`

**`Body.owned`** `HashMap<(VarRef, Vec<String>), DomId>` (lib.rs:671). W=3, R=4.

- W: lib.rs:1888 `check_fn`; pattern.rs:765 `hand_down`; pattern.rs:780 `own_fresh`
- R: lib.rs:1691 `check_fn`; pattern.rs:746 `owned_at`; pattern.rs:761 `hand_down`; resolved.rs:472 `resolve_owned_paths`

**`Body.memo_clears`** `HashMap<VarRef, VarRef>` (lib.rs:673). W=2, R=2.

- W: lib.rs:1889 `check_fn`; memo.rs:216 `memo_fn`
- R: lib.rs:1692 `check_fn`; member.rs:1407 `memo_clear`

**`Body.decl`** `Option<FnId>` (lib.rs:674). W=2, R=37.

- W: lib.rs:1684,1883 `check_fn`
- R: call.rs:180 `rejected_defaults`; call.rs:368 `call_of`; decided.rs:25 `body_log`; domain.rs:155 `place_domain`; domain.rs:248 `domain_info`; expr.rs:280 `fnref`; expr.rs:908 `trait_own_call`; fields.rs:65 `shapes`; fields.rs:291 `param_fields_ctor`; lambda.rs:12 `dom_key`; lambda.rs:28 `body_of`; lambda.rs:60 `set_call`; lambda.rs:401 `lambda_of`; lambda.rs:622 `lambda_id`; member.rs:267 `bound_static`; memo.rs:93 `memo_fn`; name.rs:95 `name`; name.rs:186 `closest_name`; nested.rs:65 `declare_nested`; oblige.rs:659,662 `blanket`; oblige.rs:674 `bounds_of`; recipe.rs:100 `recipe`; recipe.rs:155 `fn_item_value`; shapes.rs:39 `opt_mut_param`; stmt.rs:90 `top_code`; stmt.rs:118 `slot`; stmt.rs:1213 `lend_stmt`; unify.rs:381,412 `unify_set`; unify.rs:941 `range_end`; unify.rs:976 `within`; unify.rs:1234,1297,1366 `coerce`; view.rs:142 `template_of`; view.rs:156 `read_as_array`

**`Body.arrays`** `Vec<(usize, Ty)>` (lib.rs:677). W=1, R=1.

- W: view.rs:159 `read_as_array`
- R: unify.rs:88 `shallow`

**`Body.shown`** `Option<Vec<Sym>>` (lib.rs:680). W=4, R=3.

- W: defaults.rs:29,43 `default_arg`; variants.rs:220,235 `construct`
- R: defaults.rs:31 `default_arg`; unify.rs:513 `show`; variants.rs:219 `construct`

**`Body.konst`** `Option<cpl_base::ids::ItemNo>` (lib.rs:683). W=0, R=2.

- W: —
- R: lambda.rs:28 `body_of`; stmt.rs:90 `top_code`

**`Body.generics`** `Vec<Sym>` (lib.rs:684). W=6, R=20.

- W: defaults.rs:42 `default_arg`; growing.rs:181,209 `grows_of`; lib.rs:1693,1890 `check_fn`; variants.rs:234 `construct`
- R: call.rs:320 `call_of`; call.rs:1549 `with_body_scope`; defaults.rs:19,27 `default_arg`; domain.rs:644 `static_axis`; expr.rs:949 `call_value_of`; fields.rs:308 `names_built`; growing.rs:174 `grows_of`; lambda.rs:489 `lambda_ty`; member.rs:265 `bound_static`; member.rs:452 `named_type_static`; name.rs:93 `name`; range.rs:69 `axis_of`; range.rs:434,455 `domain_named`; stmt.rs:1517,1547 `body_ty_open`; unify.rs:513 `show`; variants.rs:212,218 `construct`

**`Body.n_sets`** `usize` (lib.rs:685). W=2, R=1.

- W: lib.rs:1695,1891 `check_fn`
- R: lambda.rs:490 `lambda_ty`

**`Body.locals`** `Vec<Local>` (lib.rs:686). W=6, R=16.

- W: cell.rs:321 `lend_cell`; lib.rs:1696,1730,1731 `check_fn`; stmt.rs:21 `add_local`; stmt.rs:124 `slot`
- R: lib.rs:1865 `check_fn`; member.rs:1428 `row`; member.rs:1437 `row_mut`; name.rs:187 `closest_name`; nested.rs:208 `enter_move`; shapes.rs:43 `opt_mut_param`; shapes.rs:69 `opt_mut_cond`; stmt.rs:32 `add_local`; stmt.rs:125 `slot`; stmt.rs:136 `lookup`; stmt.rs:167 `self_expr`; stmt.rs:188,216 `scoped_block`; synth.rs:251 `local_value`; top.rs:131 `library_const`; unify.rs:649 `literal_len`

**`Body.syms`** `BodySyms` (lib.rs:688). W=1, R=41.

- W: lib.rs:1706 `check_fn`
- R: call.rs:318 `call_of`; call.rs:1547 `with_body_scope`; defaults.rs:18 `default_arg`; domain.rs:81 `counted_domain`; domain.rs:145 `declare_domain`; domain.rs:153 `place_domain`; domain.rs:267 `domain_stmt`; domain.rs:335 `domain_def`; domain.rs:375 `refuse_domain`; domain.rs:413,441,442,443 `domain_let`; domain.rs:642 `static_axis`; expr.rs:948 `call_value_of`; fields.rs:307 `names_built`; lib.rs:814 `made_type`; member.rs:264 `bound_static`; member.rs:452,464 `named_type_static`; members.rs:81 `type_base`; name.rs:92 `name`; pattern.rs:658 `bind_fresh`; pattern.rs:754,755,760 `hand_down`; place.rs:241 `place_rest`; range.rs:67 `axis_of`; range.rs:432,453 `domain_named`; resolved.rs:278 `binds_domain`; stmt.rs:100 `top_at`; stmt.rs:145 `lookup`; stmt.rs:405 `local_decl`; stmt.rs:808,809,810 `let_parts`; stmt.rs:1519,1526 `body_ty_open`; variants.rs:160,211 `construct`

**`Body.scopes`** `Vec<HashMap<String, LocalId>>` (lib.rs:689). W=51, R=14.

- W: call.rs:1345,1367 `check_jagged`; cell.rs:317,330 `lend_cell`; defaults.rs:40 `default_arg`; expr.rs:1524,1526 `coalesce`; expr.rs:1591,1605,1630,1635,1653 `compare`; lambda.rs:267 `lambda_of`; lib.rs:1707,1893 `check_fn`; list.rs:150,162 `list_literal`; list.rs:234 `comp_of`; list.rs:256 `fill_over`; list.rs:391,410 `map_literal`; loops.rs:196 `walk_each`; loops.rs:358,403 `for_loop`; pair.rs:133,142 `through_lender`; question.rs:109,111 `question`; recipe.rs:75,77 `recipe`; recipe.rs:162,185 `fn_item_value`; resolved.rs:236 `close_scope`; shapes.rs:66 `opt_mut_cond`; stmt.rs:15 `scope`; stmt.rs:173 `open_scope`; stmt.rs:457 `cond_binding`; stmt.rs:598,600 `matched_value`; stmt.rs:1291,1294 `stmt_kind`; stmt.rs:1694,1717 `checked_as`; unify.rs:1008,1027 `held_parts`; unify.rs:1396,1412 `coerce`; variants.rs:231 `construct`; variants.rs:438,451,543 `match_`
- R: defaults.rs:25 `default_arg`; lambda.rs:342 `lambda_of`; lambda.rs:497 `itself`; name.rs:190 `closest_name`; nested.rs:139 `names_set`; question.rs:55 `extent`; question.rs:94 `question`; stmt.rs:14,17,18 `scope`; stmt.rs:85 `at_top`; stmt.rs:130 `lookup`; stmt.rs:441 `items_placed`; variants.rs:217 `construct`

**`Body.top_depth`** `usize` (lib.rs:692). W=1, R=2.

- W: stmt.rs:443 `items_placed`
- R: stmt.rs:85 `at_top`; stmt.rs:441 `items_placed`

**`Body.self_local`** `Option<LocalId>` (lib.rs:693). W=7, R=5.

- W: defaults.rs:26,41 `default_arg`; lib.rs:1709,1714,1892 `check_fn`; variants.rs:223,232 `construct`
- R: from_op.rs:80 `trait_dispatch`; lib.rs:1769,1863 `check_fn`; stmt.rs:164 `self_expr`; synth.rs:24 `synth_body`

**`Body.made`** `Option<VarRef>` (lib.rs:695). W=2, R=1.

- W: variants.rs:224,233 `construct`
- R: stmt.rs:156 `self_expr`

**`Body.obligations`** `Vec<(Ty, decls::TraitRef, SourceId, Origin)>` (lib.rs:697). W=19, R=20.

- W: call.rs:627 `call_fn`; call.rs:1072 `args`; member.rs:314 `bound_giving`; member.rs:594 `type_static`; member.rs:643 `call_by_return`; member.rs:1258 `member_on`; nest.rs:103 `open`; oblige.rs:87,102,131,238 `solve`; oblige.rs:475 `meet`; oblige.rs:608 `take_impl`; probe.rs:33 `rewind`; probe.rs:44 `unsay`; range.rs:1003 `ordinal`; range.rs:1024 `domain_count`; stmt.rs:1601 `fill`; variants.rs:84 `convert_value`
- R: counted.rs:170 `count_of`; domain.rs:55 `counted_domain`; domain.rs:573 `key_run`; expr.rs:210 `operator_call`; expr.rs:446 `op_call`; from_op.rs:113 `bounds_on`; list.rs:72 `new_list`; member.rs:669 `method_bounds`; memo.rs:227 `oblige_table`; nest.rs:119 `reopen`; oblige.rs:25 `oblige`; oblige.rs:78,250 `solve`; oblige.rs:324 `fn_impl`; oblige.rs:381 `domain_var`; oblige.rs:389 `obliged`; probe.rs:22 `mark`; stmt.rs:1560 `body_ty_open`; variants.rs:25 `int_as_struct`; variants.rs:197 `construct`

**`Body.input_parts`** `std::collections::HashSet<VarRef>` (lib.rs:699). W=1, R=1.

- W: unify.rs:1011 `held_parts`
- R: stmt.rs:1667 `is_input`

**`Body.let_ranges`** `std::collections::HashMap<VarRef, (i64, i64)>` (lib.rs:701). W=3, R=9.

- W: domain.rs:786 `value_range_as`; lib.rs:1703 `check_fn`; stmt.rs:836 `let_bind`
- R: domain.rs:762 `value_range_as`; lib.rs:1698,1701 `check_fn`; question.rs:174 `held_in`; stmt.rs:834 `let_bind`; top.rs:109,144 `library_const`; unify.rs:857 `proved_store`; unify.rs:1215 `coerce`

**`Body.ret`** `Ty` (lib.rs:702). W=3, R=6.

- W: lambda.rs:337,387 `lambda_of`; lib.rs:1740 `check_fn`
- R: from_op.rs:99 `trait_dispatch`; lambda.rs:328 `lambda_of`; lib.rs:1741 `check_fn`; stmt.rs:1214 `lend_stmt`; stmt.rs:1299 `stmt_kind`; unify.rs:1053 `fresh_pairs`

**`Body.region`** `Option<(bool, Ty)>` (lib.rs:704). W=5, R=3.

- W: lambda.rs:330,388 `lambda_of`; lib.rs:1735,1868,1886 `check_fn`
- R: loops.rs:434 `yield_all`; stmt.rs:1179 `lend_stmt`; stmt.rs:1321 `stmt_kind`

**`Body.loops`** `u32` (lib.rs:706). W=9, R=8.

- W: lambda.rs:389 `lambda_of`; loops.rs:277,281 `for_clauses`; loops.rs:445,451 `yield_all`; stmt.rs:1266,1268,1290,1295 `stmt_kind`
- R: fields.rs:130 `fields_walk`; fields.rs:261 `exits_a_walk`; labels.rs:32 `framed_loop`; labels.rs:76 `continue_here`; labels.rs:86,98 `break_to`; lambda.rs:331 `lambda_of`; stmt.rs:1181 `lend_stmt`

**`Body.fields_at`** `Option<u32>` (lib.rs:708). W=2, R=2.

- W: fields.rs:130,226 `fields_walk`
- R: fields.rs:261 `exits_a_walk`; resolved.rs:231 `recording`

**`Body.loop_frames`** `Vec<labels::Frame>` (lib.rs:710). W=4, R=7.

- W: labels.rs:29,41 `framed_loop`; labels.rs:106 `break_to`; lambda.rs:390 `lambda_of`
- R: labels.rs:58 `frame_hits`; labels.rs:63 `leave_broken`; labels.rs:85,87,89,107 `break_to`; lambda.rs:332 `lambda_of`

**`Body.framed`** `Option<u32>` (lib.rs:712). W=2, R=1.

- W: labels.rs:37,39 `framed_loop`
- R: stmt.rs:1258 `stmt_kind`

**`Body.allow_region`** `bool` (lib.rs:714). W=9, R=6.

- W: loops.rs:46,53 `walk_value`; loops.rs:421,423 `walk_iter`; loops.rs:442,444 `yield_all`; member.rs:1090 `member`; pair.rs:102,104 `lender_root`
- R: call.rs:602 `call_fn`; call.rs:678 `bound_call`; member.rs:851 `bound_trait_call`; member.rs:1083 `member`; member.rs:1208 `member_on`; pair.rs:15 `form_of`

**`Body.no_view`** `bool` (lib.rs:716). W=2, R=1.

- W: call.rs:1126,1128 `args`
- R: view.rs:17 `view_as`

**`Body.indexed_again`** `Option<(Span, Span)>` (lib.rs:718). W=3, R=0.

- W: expr.rs:824,832,835 `index_one`
- R: —

**`Body.kept`** `Option<VarRef>` (lib.rs:720). W=2, R=1.

- W: assign.rs:529,535 `keep_expr`
- R: assign.rs:533 `keep_expr`

**`Body.recur`** `Option<String>` (lib.rs:723). W=7, R=0.

- W: lambda.rs:215 `lambda_of`; memo.rs:189,198 `memo_fn`; nested.rs:114,118 `nested_fn`; stmt.rs:1006,1010 `let_value`
- R: —

**`Body.moving`** `bool` (lib.rs:725). W=2, R=1.

- W: expr.rs:660 `lambda_expr`; nested.rs:115 `nested_fn`
- R: nested.rs:203 `enter_move`

**`Body.move_floor`** `Option<VarRef>` (lib.rs:727). W=2, R=2.

- W: lambda.rs:391 `lambda_of`; nested.rs:206 `enter_move`
- R: nested.rs:204 `enter_move`; nested.rs:216 `owned_capture_written`

**`Body.selves`** `Vec<(String, LambdaId, usize)>` (lib.rs:728). W=3, R=2.

- W: lambda.rs:344,348,393 `lambda_of`
- R: lambda.rs:341 `lambda_of`; lambda.rs:496 `itself`

**`Body.group`** `Vec<(u32, Option<String>, LambdaId)>` (lib.rs:731). W=4, R=8.

- W: memo.rs:105 `memo_fn`; nested.rs:76,81 `declare_nested`; stmt.rs:196 `scoped_block`
- R: lambda.rs:346 `lambda_of`; memo.rs:42,86,89 `memo_fn`; name.rs:34 `ahead`; nested.rs:103 `nested_fn`; nested.rs:152 `captures_set`; stmt.rs:187 `scoped_block`

**`Body.ahead`** `Vec<(LambdaId, String, Span, std::collections::BTreeSet<VarRef>)>` (lib.rs:734). W=2, R=1.

- W: name.rs:36 `ahead`; nested.rs:156 `captures_set`
- R: nested.rs:153 `captures_set`

**`Body.nested`** `Option<LambdaId>` (lib.rs:735). W=5, R=0.

- W: lambda.rs:217 `lambda_of`; memo.rs:188,197 `memo_fn`; nested.rs:113,117 `nested_fn`
- R: —

**`Body.list_doms`** `Vec<(Ty, usize, Span)>` (lib.rs:738). W=3, R=4.

- W: counted.rs:119 `settle_list_doms`; nest.rs:104 `open`; unify.rs:711 `coerce_by`
- R: counted.rs:141 `call_list_mark`; counted.rs:209 `coerce_recv`; nest.rs:119 `reopen`; stmt.rs:1226 `stmt`

**`Body.recv_doms`** `Option<usize>` (lib.rs:740). W=3, R=0.

- W: counted.rs:142 `call_list_mark`; counted.rs:211 `coerce_recv`; stmt.rs:1241 `stmt`
- R: —

**`Body.unsolved`** `Vec<(SourceId, FnId, usize)>` (lib.rs:743). W=3, R=2.

- W: nest.rs:100 `open`; zonk.rs:58 `zonk_stmt`; zonk.rs:83 `zonk_called`
- R: call.rs:148 `unfixed_targs`; nest.rs:116 `reopen`

**`Body.defaulted`** `Vec<(StructId, Vec<Ty>)>` (lib.rs:746). W=2, R=2.

- W: call.rs:616 `call_fn`; nest.rs:101 `open`
- R: lib.rs:1653 `close_body`; nest.rs:116 `reopen`

**`Body.default_int`** `Vec<Ty>` (lib.rs:749). W=4, R=3.

- W: call.rs:1251 `args`; lambda.rs:200 `unwritten_param`; nest.rs:102 `open`; probe.rs:36 `rewind`
- R: nest.rs:119 `reopen`; oblige.rs:57 `solve`; probe.rs:25 `mark`

**`Body.rejects`** `Vec<(SourceId, formal::Rejected)>` (lib.rs:752). W=2, R=2.

- W: call.rs:1243 `args`; nest.rs:97 `open`
- R: call.rs:170 `rejected_defaults`; nest.rs:116 `reopen`

**`Body.calls`** `Vec<(SourceId, FnId, Vec<Ty>)>` (lib.rs:754). W=2, R=2.

- W: lib.rs:1881 `check_fn`; zonk.rs:86 `zonk_called`
- R: lib.rs:1468 `finished`; lib.rs:1679 `check_fn`

**`Body.recorded`** `resolved::Recorded` (lib.rs:756). W=13, R=10.

- W: defaults.rs:38 `default_arg`; probe.rs:35,37 `rewind`; resolved.rs:225 `resolve`; resolved.rs:239 `close_scope`; resolved.rs:243 `scoped_since`; resolved.rs:254 `read_unbound`; resolved.rs:269,273 `bound_lambda`; resolved.rs:325 `unrecorded`; resolved.rs:500 `resolved_since`; unify.rs:42 `nested`; variants.rs:229 `construct`
- R: defaults.rs:24 `default_arg`; expr.rs:893 `call`; probe.rs:24,26 `mark`; resolved.rs:213 `names_len`; resolved.rs:231 `recording`; resolved.rs:266 `bound_lambda`; resolved.rs:323 `unrecorded`; resolved.rs:401 `check_refused_args`; variants.rs:216 `construct`

**`Body.unmet_said`** `std::collections::HashSet<(SourceId, Ty, TraitId)>` (lib.rs:759). W=3, R=0.

- W: nest.rs:98 `open`; nest.rs:117 `reopen`; oblige.rs:223 `solve`
- R: —

**`Body.left_parts`** `HashSet<SourceId>` (lib.rs:761). W=3, R=0.

- W: expr.rs:609 `leaves_from_parts`; nest.rs:99 `open`; nest.rs:118 `reopen`
- R: —

**`Body.refused_names`** `Vec<String>` (lib.rs:763). W=3, R=3.

- W: probe.rs:34 `rewind`; probe.rs:45 `unsay`; probe.rs:50 `refuse_name`
- R: name.rs:136 `name`; probe.rs:23 `mark`; probe.rs:49 `refuse_name`

**`Body.assigning`** `Option<Span>` (lib.rs:765). W=4, R=2.

- W: assign.rs:119,121 `assign`; name.rs:122 `name`; probe.rs:38 `rewind`
- R: name.rs:121 `name`; probe.rs:27 `mark`

**`Body.filter_is`** `Option<Vec<(String, Span, Span)>>` (lib.rs:768). W=1, R=2.

- W: stmt.rs:618 `if_then`
- R: stmt.rs:605 `matched_value`; stmt.rs:620 `if_then`

**`Body.is_only`** `Vec<(String, Span, Span)>` (lib.rs:771). W=2, R=2.

- W: stmt.rs:622,625 `if_then`
- R: name.rs:151 `unscoped`; stmt.rs:621 `if_then`

**`Body.joining`** `bool` (lib.rs:773). W=6, R=4.

- W: ifs.rs:20,35,37,52 `if_chain`; variants.rs:486,508 `match_`
- R: ifs.rs:19 `if_chain`; unify.rs:1337,1387 `coerce`; variants.rs:444 `match_`

**`Body.item`** `ItemId` (lib.rs:774). W=15, R=58.

- W: defaults.rs:39 `default_arg`; domain.rs:748 `top_ranges_after`; entry.rs:132 `call_root`; growing.rs:180,208 `grows_of`; lib.rs:1217,1223,1244,1349,1397,1428 `finished`; lib.rs:1708 `check_fn`; stmt.rs:428 `items_placed`; synth.rs:21 `synth_body`; variants.rs:230 `construct`
- R: call.rs:323 `call_of`; call.rs:626 `call_fn`; call.rs:1071,1237 `args`; call.rs:1552 `with_body_scope`; counted.rs:170 `count_of`; decided.rs:112 `unexplained_errors`; defaults.rs:22 `default_arg`; domain.rs:573 `key_run`; domain.rs:746 `top_ranges_after`; entry.rs:117 `call_root`; expr.rs:213 `operator_call`; expr.rs:449 `op_call`; expr.rs:608 `leaves_from_parts`; getter.rs:40 `getter_called`; growing.rs:174,197 `grows_of`; lambda.rs:17 `dom_key`; lib.rs:1395 `finished`; lib.rs:1504 `text`; list.rs:72 `new_list`; member.rs:316 `bound_giving`; member.rs:596 `type_static`; member.rs:645 `call_by_return`; member.rs:669 `method_bounds`; member.rs:1261 `member_on`; memo.rs:226 `oblige_table`; name.rs:131 `name`; name.rs:157,166,172 `unscoped`; name.rs:204 `import_fix`; name.rs:225 `old_optional_spelling`; oblige.rs:25 `oblige`; pattern/destructure.rs:63 `destructure_said`; place.rs:12,21 `let_keyword`; place.rs:242 `place_rest`; question.rs:136 `question_in_cond`; range.rs:72 `axis_of`; range.rs:458 `domain_named`; range.rs:1005 `ordinal`; range.rs:1026 `domain_count`; report.rs:43 `err_help`; resolved.rs:224 `resolve`; resolved.rs:238 `close_scope`; resolved.rs:253 `read_unbound`; stmt.rs:101 `top_at`; stmt.rs:1531,1559 `body_ty_open`; stmt.rs:1598 `fill`; top.rs:24 `const_value`; variants.rs:24 `int_as_struct`; variants.rs:86 `convert_value`; variants.rs:196,214 `construct`; zonk.rs:57 `zonk_stmt`; zonk.rs:81 `zonk_called`

**`Body.module`** `ModId` (lib.rs:776). W=5, R=70.

- W: defaults.rs:37 `default_arg`; lib.rs:1689,1885 `check_fn`; member.rs:776 `ctx_read`; variants.rs:228 `construct`
- R: call.rs:130 `call_named`; call.rs:205 `overloaded_value`; call.rs:319 `call_of`; call.rs:854 `free_form_call`; call.rs:867 `free_form_tests`; call.rs:901 `fold_form`; call.rs:1476 `names_io`; call.rs:1482 `io_args`; call.rs:1538 `b_doms`; call.rs:1548 `with_body_scope`; cell.rs:468 `method_on`; defaults.rs:20 `default_arg`; domain.rs:268 `domain_stmt`; domain.rs:643 `static_axis`; expr.rs:1124 `self_form_unfit`; expr.rs:1130 `declared`; fields.rs:20 `reflected`; fields.rs:304 `names_built`; has_bound.rs:32 `has_bound`; lambda.rs:461 `filled`; lambda.rs:520 `defaulted_fn_value`; lookup.rs:51 `extension`; member.rs:60 `method_call`; member.rs:225,228 `hidden_by_member`; member.rs:358 `trait_call`; member.rs:445,451 `named_type_static`; member.rs:609,610,613 `returned_by`; member.rs:739,763,766 `ctx_read`; member.rs:793 `module_member`; member.rs:978,995 `member`; member.rs:1210,1285,1345 `member_on`; member.rs:1412 `memo_clear`; members.rs:61 `type_named`; members.rs:83 `type_base`; members.rs:118 `statics_of`; members.rs:158 `member_names`; members.rs:176 `member_answer`; memo.rs:45 `memo_fn`; missing.rs:86 `free_fn_help`; name.rs:15 `traps`; name.rs:29 `hidden`; name.rs:75,79,118 `name`; name.rs:192 `closest_name`; name.rs:241 `pattern_variant`; parts.rs:70 `per_part_call`; pattern.rs:448 `refute_ctor`; pattern/optional.rs:17 `present_pattern`; range.rs:68 `axis_of`; range.rs:381 `struct_at`; range.rs:448,454,465 `domain_named`; stmt.rs:141 `lookup`; stmt.rs:1472 `ctx_frames`; stmt.rs:1527 `body_ty_open`; targs.rs:27,32 `generic_value`; variants.rs:213 `construct`; variants.rs:425 `scoped_variant`

**`Body.tries`** `Vec<question::Extent>` (lib.rs:778). W=3, R=1.

- W: question.rs:56,61 `extent`; question.rs:117 `question`
- R: question.rs:93 `question`

**`Body.assumed`** `Vec<(usize, TraitRef)>` (lib.rs:780). W=2, R=2.

- W: ifs.rs:98,109 `if_arm`
- R: ifs.rs:95 `if_arm`; oblige.rs:697 `bounds_of`

**`Body.rhs_extent`** `Option<Span>` (lib.rs:781). W=1, R=2.

- W: stmt.rs:1239 `stmt`
- R: expr.rs:508 `expr`; stmt.rs:1237 `stmt`

**`Body.frames`** `Vec<CtxFrame>` (lib.rs:783). W=5, R=6.

- W: lib.rs:1861 `check_fn`; stmt.rs:194 `scoped_block`; stmt.rs:1419,1422,1427 `with_stmt`
- R: call.rs:1487 `io_args`; lib.rs:1535 `ctx_copy`; lib.rs:1712 `check_fn`; member.rs:761 `ctx_read`; stmt.rs:191 `scoped_block`; stmt.rs:1421 `with_stmt`

**`Body.tys`** `Vars<Option<Ty>>` (lib.rs:785). W=9, R=8.

- W: has_bound.rs:77 `widened_targ`; nest.rs:91 `open`; nest.rs:109,111 `reopen`; oblige.rs:410 `poison`; unify.rs:60 `new_ty`; unify.rs:452,461,470 `unify_now`
- R: decided.rs:134,135 `decider`; has_bound.rs:67 `widened_targ`; nest.rs:89 `open`; unify.rs:81 `shallow`; unify.rs:112 `shallow_var`; unify.rs:143 `note_read`; unify.rs:350 `own_var`

**`Body.sets`** `Vars<SetVar>` (lib.rs:786). W=6, R=17.

- W: lambda.rs:159 `written_members`; nest.rs:92 `open`; nest.rs:110,112 `reopen`; unify.rs:63 `new_set`; unify.rs:380 `unify_set`
- R: lambda.rs:55 `set_call`; lambda.rs:79 `own_global_sets`; nest.rs:89 `open`; unify.rs:66,69 `root`; unify.rs:156 `shallow_set`; unify.rs:289,313 `zonk_set`; unify.rs:356 `own_set`; unify.rs:368,369,377,385,391,395 `unify_set`; unify.rs:1292,1342 `coerce`

**`Body.foreign`** `u32` (lib.rs:788). W=4, R=1.

- W: nest.rs:93 `open`; nest.rs:113 `reopen`; unify.rs:351 `own_var`; unify.rs:357 `own_set`
- R: lib.rs:1660 `foreign_text`

**`Body.foreign_reads`** `std::cell::Cell<u32>` (lib.rs:791). W=4, R=1.

- W: lib.rs:1661 `foreign_text`; nest.rs:94 `open`; nest.rs:114 `reopen`; unify.rs:150 `read_foreign`
- R: unify.rs:150 `read_foreign`

**`Body.records`** `(Vec<LambdaId>, Vec<AddedId>)` (lib.rs:793). W=3, R=2.

- W: lambda.rs:50 `set_call`; lambda.rs:193 `new_lambda`; nest.rs:96 `open`
- R: lambda.rs:111 `settle_records`; nest.rs:115 `reopen`

**`Body.adds`** `Adds` (lib.rs:796). W=3, R=4.

- W: lambda.rs:101 `param_add`; lambda.rs:105 `global_add`; nest.rs:95 `open`
- R: lambda.rs:129 `settle_records`; nest.rs:115 `reopen`; unify.rs:401,414 `unify_set`

**`Body.impl_memo`** `decls::ImplMemo` (lib.rs:798). W=0, R=1.

- W: —
- R: lib.rs:1522 `impls`

**`Body.index_reads`** `std::cell::RefCell<HashMap<(Ty, usize), Option<decls::Member>>>` (lib.rs:801). W=1, R=1.

- W: index.rs:362 `read_member`
- R: index.rs:357 `read_member`

**`Body.decided`** `decided::Decided` (lib.rs:802). W=3, R=4.

- W: decided.rs:38,48 `deciding`; decided.rs:62 `solved`
- R: decided.rs:39 `deciding`; decided.rs:52 `decided`; decided.rs:61 `solved`; decided.rs:140 `decider`

### Checker

**`Checker.cx`** `Infer<'a>` (lib.rs:950). W=8, R=6.

- W: answers.rs:15 `finish_body`; answers.rs:32 `finish_walks`; answers.rs:39 `finish_copy`; answers.rs:73 `finish_instance`; lib.rs:1086 `declared_dom`; lib.rs:1091 `fresh_dom`; lib.rs:1134 `tool_fn`; lib.rs:1162 `sized`
- R: answers.rs:9 `finish_ret`; answers.rs:51,52,53,58 `finish_const`; lib.rs:1150 `misdeclared`

**`Checker.errs`** `usize` (lib.rs:952). W=2, R=0.

- W: lib.rs:1151 `misdeclared`; lib.rs:1177 `sized`
- R: —

**`Checker.top`** `Vec<ItemId>` (lib.rs:953). W=1, R=0.

- W: lib.rs:1184 `top`
- R: —

**`Checker.values`** `Vec<SourceId>` (lib.rs:954). W=1, R=0.

- W: lib.rs:1191 `value`
- R: —

**`Checker.structs`** `Vec<StructId>` (lib.rs:955). W=1, R=0.

- W: lib.rs:1156 `fields`
- R: —

**`Checker.root`** `Option<entry::Rooted>` (lib.rs:957). W=1, R=0.

- W: lib.rs:1140 `tool_fn`
- R: —

## Appendix B. Callees of each spine fn (scanner edges)

- `assign` [78] assign.rs:94 → at[3], fill_place[58], unparen[9], assign_parts[65], cell_path[17], probe_ty[6], hoist[24], write[59], expr[17], combine[14], coerce[373], hoist_indices[61], cell_of[7], cell_set[24], through_cell[33]
- `call_named` [25] call.rs:119 → named[3], err[3], error_node[7], call_of[224]
- `call_of` [224] call.rs:269 → overload_for[24], error_node[7], body_ty_open[59], err[3], resolve_alias[5], new_ty[3], owned_named[9], b_doms[7], fresh_sets[37], arg_expr[8], convert_value[54], block[11], ranged_targ[12], resolve[6], convert_ctor[19], fnref[36], call_fn[112], tests_form[17], tests_args[32], coerce_recv[6], recv_arg[19], new_set[3], fields_ctor[103], construct[111], held_to[15]
- `call_fn` [112] call.rs:551 → place_form[18], shaped[22], error_node[7], ret_ty[4], shallow[32], made_param[6], runtime_ranged[7], int_parts[10], lifts_after[4], unify[14], formals[37], fresh_sets[37], err[3], oblige[15], solve[212], args[276], same_keys[29], pure[13], temp[7], lend_args[69], recipe[125], block[11]
- `call_value` [80] call.rs:714 → shallow[32], clo_sig[32], err[3], show[10], formals[37], flat_args[10], error_node[7], lend_args[69], block[11]
- `args` [276] call.rs:993 → resolve_labels[11], pack_variadic[50], call_list_mark[4], err[3], int_literal[16], domain_var[9], open_lambda[6], solve[212], lent_index[15], cuts_view[17], at[3], hoist_place[10], mut_arg[36], error_node[7], formal_arg[7], arg_expr[8], free_vars[108], is_error[3], unrecorded[6], hoist_indices[61], pure[13], temp[7], settle_defaults[15], default_arg[42], check_jagged[25], settle_list_doms[9]
- `binary` [95] expr.rs:24 → is_error[3], error_node[7], shallow[32], int_conversion[13], impls[8], op_rhs[20], lifts_beside[3], coerce[373], err[3], bool_bits[21], operator_trait[16], operator_call[34], position_arith[29], declares_operators[3], show[10]
- `op_call` [132] expr.rs:367 → err[3], temp[7], shallow[32], bound_traits[3], blanket[10], method_in[3], reach[26], coerce[373], trait_ctx[6], impls[8], fnref[36], ret_ty[4], recv_arg[19], show[10], block[11]
- `expr` [17] expr.rs:506 → at[3], extent[37], deciding[16], expr_as_typed[81], decided[9], shallow[32]
- `expr_as_typed` [81] expr.rs:523 → at[3], literal[47], names_none[3], none_value[32], error_node[7], name_value[15], expr[17], tuple[36], list[4], map_literal[74], comp_of[22], table[107], record_update[81], without[29], record_value[14], generic_value[60], op_value[39], block_expr[6], field_fn[30], prefix[48], binds_names[9], matched_value[15], bin_expr[20], compare[124], range[47], call[6], index_value[39], field_value[13], question[34], unwrap_expr[24], keep_expr[29], fill_expr[33], lambda_expr[19], if_expr[26], match_[116], leaving[10], no_value[3], unbuilt_expr[6]
- `index_one` [67] expr.rs:823 → unparen[9], at[3], expr[17], is_error[3], error_node[7], is_table[8], text[3], err_help[3], shallow[32], coerce[373], open_slice[46], key_of[10], range_keyed[7], range_over[3], ranged_key[23], index_fn[12], index_call[46], literal_key[33], index_arg[44], elem[35]
- `call` [6] expr.rs:892 → call_value_of[155], check_refused_args[21]
- `call_value_of` [155] expr.rs:932 → error_node[7], args[276], lookup[26], param_fields_ctor[21], trait_own_call[31], at[3], owned_domain[6], domain_from[25], member[249], generic_method[28], declared[6], core_convert[10], domain_named[42], built_from[3], domain_of_name[6], bare_variant[4], resolve[6], variant[22], call_named[25], free_form_call[5], free_form_tests[37], fold_form[8], names_io[4], io_args[19], self_form_unfit[4], declared_base[7], written_types[8], returned_by_generic[11], body_ty[3], call_by_return[27], block[11], shallow[32], returned_by[24], err_help[3], expr[17], call_value[80]
- `compare` [124] expr.rs:1551 → error_node[7], err[3], unparen[9], names_none[3], expr[17], none_value[32], is_error[3], presence[21], ordered[31], type_path[45], resolve_domain_path[13], membership[19], coerce[373], link_operands[12], temp[7]
- `if_chain` [72] ifs.rs:10 → names_none[3], gives_none[12], traps[7], if_arm[31], join_ty[13], arm_body[7], shallow[32], coerce[373]
- `check_instance` [24] instances.rs:34 → concrete[21], body_key[6], copy_of[6], nested[10]
- `settle_records` [43] lambda.rs:110 → zonk[51], zonk_fnref[3], written_members[11]
- `lambda_of` [212] lambda.rs:206 → enter_move[11], shallow[32], optional_of[6], fn_impl_for[21], obliged[3], parts[9], err[3], at[3], bind_name[6], unwritten_param[6], bind_named[5], temp[7], bound_slot[6], new_ty[3], lambda_id[21], let_pattern[10], traps[7], falls_through[15], lambda_effect[26], lambda_value[9], coerce[373], block[11], close_scope[7], lambda_ty[5]
- `finished` [287] lib.rs:1200 → statements[8], hoisted[26], top_item[23], top_ranges_after[8], dividers[31], at[3], err[3], case_count[14], is_memo[7], multitest[6], leaves_from_parts[17], place_last[20], items_placed[24], const_name[7], let_name[15], call_root[28], close_body[7], foreign_text[10], zonk[51], per_test_leaks[24], err_help[3], report_decided[20], own_global_sets[17], settle_records[43], settle_globals[8], asked_copies[5], own_adds[11], zonk_stmt[64], unfixed_targs[18], rejected_defaults[28], unexplained_top[13], const_errors[38], resolved_since[26], scoped_since[3], made_lambdas[8], top_written[8]
- `zonk_fn` [16] lib.rs:1630 → zonk[51], holds_dom[9], zonk_expr[91], report_decided[20]
- `close_body` [7] lib.rs:1651 → solve[212], settle_defaults[15]
- `check_fn` [236] lib.rs:1669 → fresh_open[19], names_len[3], add_local[16], const_errors[38], assumed_defaults[21], fresh_sets[37], ground[9], open_holes[10], leaves_from_parts[17], traps[7], falls_through[15], error_node[7], block[9], tail_block[23], domain_op[17], err[3], coerce[373], yields_in[3], at[3], scoped_block[56], yield_all[20], lend_stmt[47], shallow[32], extent[37], expr[17], synth_body[156], trait_dispatch[31], close_body[7], zonk_fn[16], settle_records[43], unfixed_targs[18], unexplained_errors[25], rejected_defaults[28], names_since[3], concrete[21], foreign_text[10]
- `for_loop` [105] loops.rs:307 → at[3], unparen[9], reflected[15], fields_walk[116], err_help[3], bind_name[6], walk_iter[19], bind_named[5], temp[7], domain_named_at[5], scoped_block[56], close_scope[7], expr[17], ord_ends[16], endpoint_struct[19], range_from[22], walk_value[80], coerce[373], binary[95]
- `method_call` [37] member.rs:47 → recv_ty[8], error_node[7], member_named[3], err_help[3], err[3], show[10], call_member[45]
- `call_member` [45] member.rs:95 → form_of[11], fnref[36], oblige[15], solve[212], recv_fixes_error[5], coerce[373], mut_recv[7], ret_ty[4]
- `trait_call` [42] member.rs:344 → bare_name[6], lookup[26], named[3], arg_expr[8], shallow[32], impls[8], is_error[3], show[10], err[3], error_node[7], fnref[36], mut_recv[7], recv_arg[19], call_method[20]
- `type_static` [81] member.rs:518 → show[10], takes[3], bound_giving[41], two_traits_give[21], lacked_trait_help[31], err_help[3], error_node[7], domain_param[6], bound_traits[3], unbound_static[42], static_call[60], member_of[3], impls[8], err[3]
- `static_call` [60] member.rs:673 → reach[26], err[3], new_ty[3], resolve_member[5], trait_sets[6], formals[37], method_bounds[15], trait_ret_in[9], flat_args[10], trait_ctx[6], lend_args[69], block[11]
- `member` [249] member.rs:904 → ctx_read[45], no_targs[11], module_member[55], bare_name[6], memo_clear[17], var_ty[3], call_value[80], call_of[224], domain_member[42], owned_domain[6], type_static[81], bound_static[24], named_type_static[63], trait_call[42], type_base[22], struct_named[3], lookup[26], variant_named[3], resolve_member[5], body_ty_open[59], variant[22], block[11], struct_const[13], member_of[3], walks_for[6], walks_at[11], err[3], overload_for[24], error_node[7], fnref[36], call_fn[112], mark[11], unrecorded[6], expr[17], recv_ty[8], member_named[3], extension[17], at[3], lent_recv[39], member_on[222], shallow[32], temp[7], through_cell[33]
- `member_on` [222] member.rs:1179 → recv_ty[8], error_node[7], member_named[3], clo_sig[32], new_set[3], coerce[373], named[3], bound_giving[41], bound_trait_call[65], unknown[3], unify[14], text[3], two_traits_give[21], member_called[9], impls[8], new_ty[3], member_of[3], err[3], is_ambiguous[3], two_imports[11], extension[17], extends[13], hidden_by_member[29], overload_for[24], written_targs[29], ranged_targ[12], fnref[36], fresh_sets[37], fits_self[14], coerce_recv[6], method_read_bare[4], resolve_member[5], recv_arg[19], call_method[20], held_to[15], operator_by_name[30], err_help[3], no_targs[11], call_value[80], array_member[10], no_member[69]
- `name` [96] name.rs:45 → itself[11], read_unbound[6], lookup[26], resolve[6], self_expr[16], impls[8], shallow[32], named[3], const_read[10], fn_named[3], never[3], todo_trap[13], fnref[36], fn_item_value[60], domain_named[42], domain_read[4], scoped_variant[7], variant[22], ahead[13], is_ambiguous[3], two_imports[11], old_optional_spelling[17], refuse_name[5], err[3], unscoped[38], no_value[3]
- `solve` [212] oblige.rs:52 → shallow[32], unify[14], unknown[3], trace_bound[15], zonk[51], concrete[21], impls[8], took_head[11], met_as[14], meet[113], widened_targ[18], mentions_error[3], poison[12], show[10], row_missing[18], err_help_at[15], unmet_field[20], text[3], stated[9], fitting[7], ambiguous[8]
- `meet` [113] oblige.rs:457 → meets_copy[10], bound_traits[3], stated[9], unknown[3], show[10], err_help_at[15], param_impl[29], impls[8], new_ty[3], take_impl[50], blanket[10], unify[14], fitting[7], ambiguous[8], followed[18], mentions_error[3]
- `unify` [14] report.rs:7 → unify_now[65], body_log[7], show[10]
- `scoped_block` [56] stmt.rs:180 → open_scope[3], captures_set[48], close_scope[7], doms_in[11], zonk[51], top_code[3], err[3]
- `block` [9] stmt.rs:236 → at[3], error_node[7], scoped_block[56], entries[94]
- `tail_block` [23] stmt.rs:254 → at[3], scoped_block[56], entries[94], tail_value[22]
- `entries` [94] stmt.rs:278 → declare_nested[53], is_memo[7], memo_fn[196], nested_fn[48], domain_stmt[60], local_decl[25], err[3], at[3], shallow[32], place_binding[18], place_last[20], place_block[26], if_stmt[27], coerce[373], tail_value[22], stmt[19]
- `let_bind` [30] stmt.rs:817 → memory_peak[34], bind[46], bound_lambda[18], is_none_value[19], known_range[41], var_ty[3], let_keyword[12], row_mut[7], fresh_args[14], own_fresh[18]
- `let_value` [64] stmt.rs:981 → unparen[9], none_word[3], array_id[3], expr[17], mark_owned[8], shallow[32], fits[12], fill[55], coerce[373], clo_sig[32], new_set[3], shallow_set[12]
- `stmt` [19] stmt.rs:1225 → at[3], unparen[9], stmt_kind[124], settle_list_doms[9]
- `stmt_kind` [124] stmt.rs:1244 → at[3], err[3], let_stmt[61], expr_stmt[12], assign[78], framed_loop[40], cond[3], block[9], close_scope[7], for_clauses[20], expr[17], coerce[373], temp[7], exits_a_walk[7], break_to[29], continue_here[8], yield_all[20], lend_stmt[47], bool_cond[22], assert_text[18], if_stmt[27], with_stmt[54], block_keeping[10]
- `top_item` [23] top.rs:65 → stmt[19], const_stmt[29], domain_stmt[60], is_memo[7], memo_fn[196]
- `library_const` [91] top.rs:88 → err[3], body_ty[3], expr[17], coerce[373], close_body[7], zonk_expr[91], resolved_since[26], scoped_since[3], zonk_stmt[64], zonk[51], settle_records[43], unfixed_targs[18], rejected_defaults[28], foreign_text[10]
- `nested` [10] unify.rs:38 → check_fn[236]
- `unify_set` [68] unify.rs:360 → shallow_set[12], own_set[5], param_add[3], global_add[3]
- `unify_now` [65] unify.rs:443 → shallow_var[11], shallow[32], own_var[5], occurs[15], solved[5], const_int[9], unify[14], unify_set[68]
- `coerce_by` [71] unify.rs:656 → literal_len[12], shallow[32], show[10], err[3], fnref[36], ret_ty[4], coerce[373], unify[14], own_domain[22], block[11]
- `coerce` [373] unify.rs:1085 → shallow[32], fresh_pairs[20], zonk[51], retag[15], unify[14], return_fresh[22], optional_of[6], some[13], coercion[11], coerce_by[71], int_conversion[13], impls[8], int_as_struct[16], int_cut_into[4], int_cut_as[14], position_int[16], position[24], err[3], is_tuple[3], int_parts[10], held_parts[39], domain_fn_of[51], show[10], checked_between[14], range_info[11], proved_store[20], ends_known[16], range_end[46], clo_sig[32], shallow_set[12], param_add[3], global_add[3], unify_result[4], unify_set[68], temp[7], reading[6], read_through[9], mentions_error[3], narrows_cells[21], text[3], err_help[3]
- `match_` [116] variants.rs:430 → error_node[7], expr[17], shallow[32], held[22], refute[113], space[45], err[3], at[3], bool_cond[22], arm_body[7], close_scope[7], arm_leaves[3], traps[7], coerce[373], join_ty[13], both[18], useful[89], show_space[20]
- `zonk_expr` [91] zonk.rs:88 → zonk[51], zonk_called[12], zonk_arg[5], zonk_set[61], zonk_fnref[3], zonk_stmt[64]
