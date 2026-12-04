# cpl-items `Decls`: fields, views, consumers, hash order, invalidation

Research only. Checkout `9422d3021` (origin/main, 2026-12-03). No code changed. I ran one probe test in the tree and then removed it.

**How I found readers and writers.** I generated a rust-analyzer LSIF index of the workspace (`rust-analyzer lsif .`) and took every reference to each `Decls` field and view method from it. A reference counts as a "fill" when its line assigns or mutates the field: `=`, `push`, `insert`, `extend`, `entry`, `retain`, `place(..)`, a struct-literal init, or `&mut`. This is a heuristic, so a few fills can show up as reads, and the reverse. Line numbers are 1-based at the commit above. I call out inference as **(inference)**.

## 0. Headline facts

- **Only `cpl-driver` holds a `Decls`.** Only `cpl-check`, `cpl-driver` and `cpl-lower` depend on `cpl-items` (their `Cargo.toml`). `cpl-link`, `cpl-own` and `cpl-api` don't depend on `cpl-items` at all: link and own get items facts through driver adapters, and the API goes through the driver.
- **Where a `Decls` comes from.** Exactly two queries produce one, `Declared` ("decls", key `FileId` root) and `StdDeclared` ("std_declared", key `()`), at `cpl-driver/src/front/queries.rs:21-48`. Every other query calls `declared(db, scope)` (`queries.rs:51`) and gets the whole `Arc<Decls>`.
- **Field count.** `Decls` (`decls.rs:598-775`) has 81 fields: 78 `pub` plus the private `dom_seen`, `dom_made` and the `Keyed` internals. 39 of them are `HashMap`/`HashSet`.
- **Views.** `views.rs` defines **17** traits (`TypeTables`, `RoleRows`, `Marks`, `MarkSearches`, `RoleStructs`, `Shapes`, `Lines`, `Texts`, `ItemErrors`, `Items`, `Signatures`, `Names`, `FnFacts`, `DomFacts`, `TopLevel`, `ImplChoice`, `Bodies`). Two more sit next to it: `Methods` (`views/methods.rs:7`) and `Paths` (`paths.rs:7`, a supertrait of `Items`).
  - `Decls` implements all of them except `Lines`, `Bodies` and `ImplChoice`.
  - No db adapter implements any per-item view. The only non-`Decls` implementers are:
    - `DbBodies` (`cpl-driver/src/check_cx.rs:41,65`) for `Lines` and `Bodies`, backed by the per-item `ItemOf`/`ItemLine` queries;
    - `Loaded` (`modules.rs:323,344`) for `Lines` and `Bodies`;
    - `Tables` (`decls/tyconv/tables.rs:49-83`, a snapshot of Arc'd tables) for `Texts`, `TypeTables`, `RoleStructs` and `Shapes`;
    - `Choice` (`decls/impls.rs:935`) for `ImplChoice`, over `Impls { items: &dyn Items, .. }`.
- **Check gets every view from one `Decls`.** `CheckCx::views()` (`check_cx.rs:85-104`) fills all 12 view slots of `check::Views` (`cpl-check/src/lib.rs:961-977`) with the same `&Decls`. It also hands over `syms: &self.d.syms` and `program: self.d.program` directly.
- **What a one-line body edit costs today (measured, §6).**
  - `decls` recomputes the whole program's `Decls` on every program edit, including adding a comment.
  - Equality early cutoff then keeps signatures equal, so only 1 `body`, 1 `lowered` and 1 `uses` rerun.
  - But `lends` reruns 17 times, and `top`, `own_check` and `marked_globals` rerun once each.
  - Any signature edit changes the one `Decls` value, so everything that read `declared()` reruns: 46 of 89 `body`, 45 `lends`, 37 `lowered` and 35 `uses` in a 3-fn program.

## 2. View traits: methods, fields read, implementers, callers

The fields each `impl X for Decls` reads come from `views.rs:190-772`, `views/methods.rs:24-47` and `paths.rs:11-21`. Per-method callers by crate (LSIF) are in Appendix B.

| Trait (views.rs line) | Methods | `Decls` fields its impl reads | Other implementers | Callers outside cpl-items |
|---|---|---|---|---|
| `TypeTables` (22) | alias, konst, core_type, top_value, operator, getter | aliases, consts, core_types, top_values, op_fns, operators, traits(.methods), fns, roles.domain, syms | `Tables` | check (call.rs:311, top.rs:92), lower (konst.rs:9); `Views.tables` |
| `RoleRows` (40) | role_trait, role_fn, marked, binary/unary_operator, operator_traits, operator_method, literal_trait, walk, own_walk, role_member, is_operator_trait, operator_of | roles, sugar, input_fns, index_fns, pattern_fns, from_op, coercions, view_fns, op_fns, operators, literals, role_members, traits, fns | — | check (~67 calls), lower (doms.rs, lib.rs:1117), driver inputs.rs |
| `Marks` (72) | role_fns, marked_fns | roles.trace, input_fns, index_fns, pattern_fns, from_op, coercions, view_fns | — | driver consts.rs:496, lib.rs:880 (role_fns); `marked_fns` only through `RoleRows::marked` |
| `MarkSearches` (81) | index_fns, index_key, index_view, coercion, view, marked_from_op, traces, pattern_of | marks_by | — | check (index.rs, counted.rs, view.rs, from_op.rs, pattern/optional.rs), driver lib.rs:830 |
| `RoleStructs` (104) | role_struct | roles, sugar | `Tables` | check (28), driver inputs.rs:188 |
| `Shapes` (127) | n_sets, value_params, n_params, struct_defaults, owned_params, by_arity, tuple, record, record_fields, field_names, member, variant, variants, with_defaults_of (default) | struct_sets, structs, struct_defaults, struct_arity, tuples, records, syms, member_types | `Tables` | check (call.rs, member.rs, range.rs, expr.rs, cell.rs …) |
| `Lines` (168) | program_line | — (no `Decls` impl) | `DbBodies`, `Loaded` | lower (intrinsic.rs:59, konst.rs:31, lib.rs:272,494) |
| `Texts` (173) | text | syms | `Tables` | check (27), driver inputs.rs |
| `ItemErrors` (179) | fn/struct/trait/module_errors | item_errors, module_errors | — | check lib.rs:1588-1600 |
| `Items` (206, `: Texts + Paths`) | ranges_after, f, s, t, struct_ids, imp, impl_row, context_key, context, top_name, impls_by_trait, dom_rows, ranked, impls_named, live, fns_of, impl_traits, fn/struct/trait/context_place | ranges_after, top_ranges, fns, structs, traits, impls, contexts, top_values, dom_keys (+ `dom_home`: module_names, program, roles, impls), impls_by_trait, impls_ranked, impls_by_member, item_fns, impls_by_head, impls_unheaded, seen, unseen_records (`live`) | — | check (~300 calls, mostly f/s/t), driver (inputs.rs, lib.rs, dump.rs), lower (lib.rs, show.rs, doms.rs) |
| `Signatures` (252, `: TypeTables + Items + RoleRows`) | sym, traits_with | syms, traits | — | check answers.rs:136, instances.rs:144; driver inputs.rs; lower (`LowerInputs: Signatures + FnFacts`, lower lib.rs:201) |
| `Names` (263) | named, export, is_ambiguous, free_form, fn_named*, struct_named*, top_value, names, exporters, module_name, of_program, statements | views, exports, ambiguous, free_forms, program, within, top_values, module_names, core, of_std, statements | — | check (expr.rs, member.rs, name.rs, has_bound.rs, memo.rs), driver index.rs:672, inputs.rs:298; `statements` has no caller found |
| `FnFacts` (299) | writes_cache, overloads, domain_params, value_params, ordered_params, memo_clear, ret_hole, refused, body_rejected, arg_may_be_domain, place_pair | fns, structs, program (`writes_cache`), overloads, domain_params, ordered_params, memo_clears, ret_holes, refused_fns, rejected_bodies, roles + impls_by_trait (`arg_may_be_domain`), place_pairs | — | check (oblige.rs, call.rs, member.rs, unify.rs, pair.rs, lib.rs), lower lib.rs:240, driver said.rs:38, linked.rs:242 |
| `DomFacts` (325) | top_dom, top_dom_name, fresh_dom, seen | top_doms, top_dom_names, fresh_doms, seen | — | check (domain.rs:155, lib.rs:1326, pattern.rs, unify.rs, expr.rs:376) |
| `TopLevel` (338) | top_values | program, top_values | — | check lib.rs:1004, driver linked/lowered.rs:89 |
| `ImplChoice` (361) | impl_for, impls_on | — (no `Decls` impl) | `Choice` (impls.rs:935) over `Impls{items: &dyn Items, rows, memo, log}` | check types.rs:148,162; link through driver `LinkView` (inputs.rs:209-231) |
| `Bodies` (371) | item, source, text (default) | — | `DbBodies`, `Loaded` | check (answers.rs, lib.rs, multitest.rs, name.rs), driver consts.rs:173,276, own via driver |
| `Methods` (methods.rs:7) | methods_named, method_names, shaped, traits_declaring, renamed_from, trait_fns | methods, syms, structs(.shaped), traits, fns (`renamed_from` scans every fn) | — | check (lookup.rs:67, members.rs:141, member.rs, missing.rs, counted.rs, domain.rs, laws.rs, list.rs) |
| `Paths` (paths.rs:7) | path | fns, structs, traits, impls, consts, contexts (`key_of`) | — | driver show.rs:18; `ItemPaths` wraps `&dyn Items` |

**How check, lower, link and own receive the views (driver adapters).**

- **check:** `CheckCx` (check_cx.rs:79-110) passes 12 trait objects, all the same `&Decls`.
- **lower:** `LowerInputs` (lower lib.rs:201) is `Signatures + FnFacts` over `&Decls`. `cpl-lower/src/doms.rs:8-13` builds a `cpl_items::decls::Impls { .. }` literal itself.
- **link:** `LinkView` (driver inputs.rs:209) holds `&dyn Items` and `&dyn Names` (both a `Decls`), plus a `Choice` and the `Rows`.
- **own:** `OwnView` (driver inputs.rs:15) is `&dyn Signatures`. `cpl-own` sees only `cpl_own::Cx` (`inputs.rs:70`).
- **api:** reaches items only through driver queries.

**Whole-program methods hidden inside "per-item" traits.** These read every item or a whole index, so a per-item query can't answer them as they are:

| Method | What it reads |
|---|---|
| `Items::struct_ids` | every struct |
| `Items::impl_traits` | `impls_by_head` + `impls_unheaded`, or every trait for a `Var` |
| `Items::impls_by_trait`, `ranked`, `impls_named` | whole-program indexes |
| `Items::dom_rows` | `dom_keys`, roles |
| `Signatures::traits_with` / `Methods::traits_declaring` | scan every trait |
| `Methods::renamed_from` | scans every fn |
| `Methods::method_names` | every library method |
| `Names::exporters` | every module |
| `Marks::*` | the module doc calls it "a whole-program input" (views.rs:69-71) |
| `Paths::path` | `key_of` across six tables |

## 3. Per item vs whole program vs derived; fill passes

### 3a. Classification

The classification is **(inference)** from each field's type, its doc comment and its fill sites.

| Class | Fields |
|---|---|
| **Per item**: an entry depends on one declaration (plus the names it resolves) | fns, structs, traits, consts, contexts, aliases, impls (each ImplDecl; the set is whole-program), item_errors, refused, struct_sets, struct_defaults, domain_params, ordered_params, memo_clears, free_forms, rejected_bodies, refused_fns, place_pairs, ret_holes, fresh_slots, operator_methods, item_type_names, use_names, decorator_names |
| **Per module** | views, ambiguous, exports, module_names, of_std, within, module_errors, seen |
| **Program top level** (one program-wide item list) | program, statements, top_values, top_doms, top_dom_names, top_ranges, ranges_after, fresh_doms, dom_keys, dom_made, dom_seen |
| **Whole-program registries**: a scan of every item for a role/mark | core, roles, sugar, tuples, member_types, records, unseen_records, core_types, operators, literals, op_fns, coercions, view_fns, from_op, pattern_fns, input_fns, index_fns, test_fns, interactor_fns, memo_homes, role_members, methods (library methods by name, R11.3.4), overloads (per module name group), syms |
| **Impls / coherence** (whole program) | impls set, absent, misdeclared (unmet bounds), dom_rows_made, dom_random, enum_rows, struct_arity (per module name group) |
| **Derived caches/indexes** (pure functions of other fields) | impls_by_trait, impls_by_member, impls_by_head, impls_unheaded (`index_impls`, merge.rs:532), impls_ranked (`rank_impls`, impls.rs:189), marks_by (`MarkIndex::of`, marks.rs), item_fns (index of fns by item), top_dom_names, methods (index) |
| **Diagnostics** | errors, misdeclared, module_errors, item_errors, refused, absent |

### 3b. Fill order for a program: `collect` → `layer(Kind::Program)` (decls/collect.rs:110, 188-1118)

1. **Start from std.** `d` = clone of std's prepared `Decls` (collect.rs:206-227); `impls_ranked = None` (229).
2. **Module tables.** `place` every keyed table by module (240-246); then `core` (248), `of_std` (253), `within` (262), `module_errors` resize (270) and `seen` (271). It prunes `roles.recipe` and `member_types` of unseen structs (275-281).
3. **Forms.** Read forms per module; `top_values` (326) and top-var module errors (313).
4. **Records and derived forms.** Record shapes, derived forms (`derive_each`, `laws::derived`, `domain_impls`, `enum_conversions`) (354-545), then `memo_homes` (549).
5. **Pass 1, names.** Enums become structs (553-591); `name_struct`/`name_trait` push `structs`/`traits` (611, 615); aliases and memo fns are queued.
6. **Views, first time.** `export_free_forms` (751), `remake_views(first=false)` (761), then program domains → `top_doms` and `top_ranges` (763), `export_free_forms` (780), aliases built (781-815), `see_aliases` (815).
7. **Bodies of declarations.** Struct fields to a fixed point (830), defaults (847), then rounds over traits → fns → impls → derived impls, a derived impl waiting on its fields' impls (861-967). This step fills fns, impls (`push_impl`), consts, contexts, `methods`, `overloads`, `item_errors`, `item_type_names`, `struct_sets`, `struct_defaults` and `struct_arity`.
8. **Views, second time.** `export_free_forms` (972), `remake_views(first=true)` (982), `record_uses` → `use_names` (983), `record_decorators` → `decorator_names` (984).
9. **Facts that need bodies of declarations.**
   - `domain_params`/`ordered_params` read **fn bodies** (`domains.rs:120`, `bodies` map at collect.rs:986-990); `infer_values` (992); `fresh_results` → fresh_doms/fresh_slots/ret_holes (993).
   - unmet impl bounds → `misdeclared` (995-998); trace clash (1001-1013).
   - dead impls are removed from `impls_by_*` (1016-1021); `@memo_table` (1026); `role_members` (1048).
10. **Errors.** Item errors move to `errors` for program modules (1060-1087).
11. **Derived indexes.** `rank_impls()` → `impls_ranked` (1088); `MarkIndex::of` → `marks_by` (1089); `top_dom_names` (1090-1096).

**Std path.**
- `StdDecls` (driver front/std_decls.rs:7) = `read::prepare_read` in one pass over every module's `std_read` → `prepare_std` (collect.rs:81), then `by_place_frozen` (merge.rs:186).
- A by-groups path is kept for tests only (`StdGroupDecls`, `#[cfg(test)]`, std_decls.rs:27-45):
  1. `prepare_group` builds a `layer` per import component (merge.rs:56).
  2. `merged` joins them (merge.rs:127, `Decls::merged` 284), and then:
     - **indexes:** `index_impls` (532), `rank_impls`, `MarkIndex::of` (merge.rs:524-527);
     - **unions:** `item_fns`, `methods`, `overloads` and `dom_made` are unioned per key and sorted by row (merge.rs:312-360).
  3. `layer(Derives::Rest)` adds "std_derived", the derives no group could make (merge.rs:93-110).

**Fields filled in several passes:**

- `views`: steps 6 and 8, plus memo keys at collect.rs:1158-1170.
- `impls` and `impls_by_*`: steps 7 and 9, then pruned in step 9 (1016-1021), indexed in merge, re-ranked in step 11.
- `fns`: steps 7 and 9 (`fresh_results` edits fn decls, domains.rs:9,22), plus `add_shapes` (shapes.rs:64).
- `errors` / `misdeclared` / `module_errors`: through steps 3-10 (18 and 15 write sites).
- `roles`: 31 write sites, across mark collection, pruning (275) and merge (`merged_roles`).
- `top_doms`: step 6, plus 6 sites.
- `syms`: 26 write sites, interned throughout.
- `marks_by`: collect.rs:1089 and merge.rs:527.

## 4. Consumers reaching into `Decls` directly instead of through a view

**Direct field reads in non-test driver code (LSIF).**

| File | Fields read directly |
|---|---|
| check_cx.rs | `syms`@102, `program`@103 (handed to check as raw `&Syms` and `ModId`) |
| consts.rs | `statements`@255,303 |
| dump.rs | `roles`@171 |
| index.rs (editor index) | fns@194, consts@182,365,582, aliases@357,386,691, module_names@185, overloads@444, traits@690, top_doms@635,702 |
| index/items.rs | statements@57 |
| index/kinds.rs | fns@106, structs@113, consts@126, aliases@121,182,204, top_doms@122, syms@199 |
| index/shows.rs | fns@24, structs@28,31, traits@147, consts@43,44,45,201, aliases@35, top_doms@38 |
| index/types.rs | fns@12, structs@19, impls@122, item_type_names@65, use_names@26, decorator_names@46, module_names@32, aliases@125 |
| lib.rs | misdeclared@757, dom_keys@748, fresh_doms@751, test_fns@760, interactor_fns@763, structs@769,770, errors@811,874, fns@829,1044, impls@1047, statements@1057 |
| linked.rs | statements@114 (`Top` seeds check with `&d.statements`), fns@306,309,310 (`Growing`), fns@341,347 (`OwnCheck`) |
| linked/lowered.rs | program@89, syms@98 |
| std_said.rs | fns@120,170, module_names@114,163, statements@186, errors@140,190 |

Driver tests read 14 more fields directly (fns 11, traits 8, statements 6, structs 5, impls 3, …).

**Inherent `Decls` methods (not view methods) called from the driver:**

| Method | Call sites |
|---|---|
| `Decls::f` | 24 non-test sites (dump, index/*, lib.rs:830,1045,1051, std_said) |
| `Decls::s` | 19 sites (dump, index/*) |
| `Decls::text` | 16 sites |
| `Decls::of_program` | lib.rs:830,1048 |
| `Decls::seen` | lib.rs:770 |
| `Decls::fns_of`, `sym`, `trait_impls` | tests only |

**Whole-`Decls` handoffs inside the driver.** Each of these passes a `&Decls` or `Arc<Decls>` as one value:

- `front()` (lib.rs:800-830) iterates `d.fns.ids()`.
- `Reached::program(&keyed, build, &*d, root)` (lib.rs:822).
- `inst_labels(prog, &Decls)` (dump.rs:190).
- `index.rs:624-662`, `index/*` (editor index: kinds.rs:16,105,181,190; types.rs:7,99,121; items.rs:53; domains.rs:10).
- `consts.rs:16`.
- `crate::lend_marks(&*d, ..)` (linked.rs:483).
- `check::walks_fields(&*d, &*d, &*d, ..)` (linked.rs:196).
- `Uses::of(*f, &a, &*d, ..)` (linked.rs:243).

**Check and lower reach declaration internals through views that return whole structs.** `Items::f/s/t/imp` return `&FnDecl`/`&StructDecl`/`&TraitDecl`/`&ImplDecl`, and callers read their public fields:

- `items.t(tr).methods` (check members.rs:110,115, types.rs:160-165, variants.rs:71,610, oblige.rs:432, counted.rs:64, range.rs:115; lower lib.rs:1118; driver inputs.rs:308-316);
- `sd.methods/shaped/fields/generics` (members.rs:108-155);
- `fd.self_mode/ret/params/intrinsic`.

Check names 24 `cpl_items::decls::` types: TraitRef 40, Named 39, Member 29, FnDecl 22, Role 20, Owner 12, Body 10, TypeName 9, …, ImplMemo 2, ImplDecl 2, Rows 1, Impls 1. Lower builds `decls::Impls { .. }` itself (lower doms.rs:13), and so does the driver (inputs.rs:218).

## 5. The 158 hash-order exceptions in cpl-items

**What the rule counts.** The `[hash-order]` entries in `arch-allow.toml:226+` are line counts from `xtask/src/arch.rs:430-436`: any line in a rank 3-10 crate that contains `HashMap` or `HashSet` and doesn't start with `use `. So the count covers declarations, types and constructors, not only iteration.

| File | Count |
|---|---|
| decls.rs | 59 |
| collect.rs | 23 |
| merge.rs | 15 |
| tyconv.rs | 11 |
| impls.rs | 9 |
| modules.rs | 9 |
| tyconv/tables.rs | 8 |
| layer.rs | 7 |
| names.rs | 6 |
| structs.rs | 3 |
| trait_impl.rs | 3 |
| domains.rs | 2 |
| synth.rs | 2 |
| sym.rs | 1 |
| **Total** | **158** |

The full line list is in Appendix C.

**The maps are std `HashMap`/`HashSet` with `RandomState`** (`use std::collections::HashMap`). Their order differs per map instance and per process, so any leak is nondeterministic. The guard test `slow_equal_programs_from_two_databases_give_equal_decls` (driver tests/decls_query.rs:59) compares two independently built `Decls` for equality. It catches a hash-order leak only into a `Vec` field, on the programs it covers.

**What the 158 lines are:**

- 39 `Decls` field types (decls.rs:602-774) and 7 in decl structs: `StructDecl.methods/consts/shaped` (228-232), `TraitDecl.methods` (258), `ImplDecl.methods` (436), `ItemErrors.fns/structs/traits` (572-574);
- `View = HashMap<Sym, Named>` (1058);
- `Syms.texts` (sym.rs:11);
- `Tables` copies (tyconv/tables.rs:13-22);
- the rest are locals: scopes, own/public names, writers, memo `RefCell<HashMap>` in `ImplMemo`/`Choice` (impls.rs:303,923), bind substitutions.

### Iteration sites over hash containers and whether order reaches output

**Order-free (checked):**

- the merge unions per key are sorted by row (merge.rs:312-356) and `dom_made` takes the max per key;
- `top_dom_names` keeps the least text (collect.rs:1090-1096);
- `export_free_forms` sorts (collect.rs:1187-1188), and so does `free_names` `found` (1249-1250);
- `memo_homes` is sorted (1160-1163);
- `modules::cycle` sorts its starts (modules.rs:316-317);
- `impl_traits` sorts by trait row (views.rs:461);
- `method_names` sorts by text (methods.rs:29-30);
- `domain_params` is sorted by row (domains.rs:389-390);
- the `impls_by_*` `retain` keeps each Vec in order (collect.rs:1021);
- `rank_impls` collects into a keyed map (impls.rs:198);
- `member_types` is filtered into a map (collect.rs:279-281);
- `Syms::join` and `layer.rs` `ats` (max) are keyed;
- `index_impls` dedups names per impl but pushes into per-name Vecs in impl order (merge.rs:532-546);
- `exports()` (decls.rs:1217) turns a `HashSet` into a `Vec` but only feeds keyed inserts with per-name answers.

**`Names::names` returns `views[m]` in hash order** (views.rs:751-753). Callers:

| Caller | Order-safe? |
|---|---|
| check member.rs:613 | yes: `min_by_key(trait_place)` |
| members.rs:158 | yes: sorted at members.rs:37 |
| name.rs:192 | yes: `closest` breaks ties by text (cpl-diag lib.rs:955) |
| driver index.rs:672 and `top_doms.keys()` at index.rs:702 | partly: offers are stable-sorted by name only (index.rs:715), so offers that share a name keep hash order **(inference: possible order leak into completions)** |

**Latent leaks via `TraitDecl.methods` iteration.** Each returns the first match in hash order; each is unique only as long as std keeps one candidate:

| Site | Takes the first… | Why it is unique today |
|---|---|---|
| `Decls::walk_of` (decls.rs:886) | `find` yielding method; feeds `RoleRows::walk`/`own_walk` | the iteration trait has one walk and one `each` |
| check variants.rs:71 | `.methods.iter().next()` of the Convert role trait | std `Into` declares one fn, `std/convert.cp:9-11` |
| check variants.rs:610 | `.next()` of `FromInt` | one fn, `std/ops.cp:109-110` |
| lower lib.rs:1118, check counted.rs:64 | `find` the method with intrinsic `Domain(Ord)` | the intrinsic is unique |
| driver inputs.rs:312 | `find_map` by fn id | the fn id is unique |

**Outside cpl-items, the same maps are walked by:** check types.rs:160-165 (sorted at 168), oblige.rs:432 (`min_by_key(fn_place)`), members.rs:110-115 (collects candidates, then filters).

**Verdict (inference).** I found no hash order that reaches compiler output today. The risks are:

- the five "first in hash order" sites above, which are unique only by std's current shape;
- equal-name completion offers.

Most of the 158 count is type and constructor lines, not iteration.

## 6. What a one-line edit in one fn body invalidates today

### 6a. Trace through the queries (from the code)

**Step 1: the program file changes.**
- `parse(file)` and `item_nodes`/`items` rerun.
- `Declared(root)` reruns `decls::collect` over every program module on top of the cached std `Prepared`. Its key is the root and its value is the whole `Decls`.
- `collect` reads the edited item: `domain_params`/`ordered_params` read **fn bodies** (collect.rs:986-991, domains.rs:120). Records and derived forms read body-written record shapes. So a body edit can change `Decls`, by design for R04.4.30/R04.2.31 and records.
- Early cutoff compares the whole `Decls` value by equality: `Shared<Decls>`, test `a_body_edit_leaves_decls_equal`, tests/decls_query.rs:31-35.

**Step 2: who reads `declared()`.** These all depend on the single `Decls` value: `Top` (linked.rs:101), `Ret` (158), `PerInstance` (194), `Uses` (241), `Growing` (304-310, plus `StdDeclared`), `OwnCheck` (334-347), `marked()`/`Lends` (462), `fresh_inside` → every `Body`/`Instance` (496), consts.rs (135-248), const_queries.rs:21, lowered.rs (42-114), index.rs:181, lib.rs:810 `front()`, std_said.rs.

**Step 3: what each answer depends on.** Per-item answers (`body`, `lowered`) are keyed by `FnId`, but each one depends on all of `Decls`. So if `Decls` is equal, every query that reads only `Decls` plus its own item keeps its answer. If `Decls` changes at all, every one of them reruns. There is no narrower dependency than "the whole `Decls`".

**Step 4: queries that read whole module text.** `Top` reads `crate::front::load(db, root)` (linked.rs:102), the whole loaded program. `DbBodies::source` falls back to the whole module text (check_cx.rs:72-76). So `top` reruns on any edit to the program file.

### 6b. Experiment: query executions per edit kind

I added a throwaway test, `crates/cpl-driver/src/tests/zz_probe.rs` (now removed), built on `early_cutoff.rs`. It does `alone(BASE)` → `compile` → edit → `compile` and diffs `db.computed()`. `BASE` has three fns `f`/`g`/`h` and `print(h(3))`; the build is `Build::program(None, Checks::CHECKED)`. Cells are computes after the edit; the cold column is the first build.

| Query | Cold | Body edit (`f(y) * 2` → `f(y) * 20 + 1`) | Signature edit (`h` gains `w: Int = 0`) | Comment after last item |
|---|---|---|---|---|
| parse / items / item_nodes | 66 | 1 / 1 / 1 | 1 / 1 / 1 | 1 (parse, item_nodes) |
| **decls** | 2 | **1** (equal, cut off) | **1** (changed) | **1** |
| top | 2 | 1 | 1 | 1 |
| body | 89 | **1** | **46** | 0 |
| uses | 67 | 1 | 35 | 0 |
| lowered | 71 | 1 | 37 | 0 |
| lends | 84 | **17** | 45 | **16** |
| own_check | 2 | 1 | 1 | 0 |
| marked_globals | 4 | 1 | 2 | 1 |
| growing / lowered_top / marked_top | 2/2/2 | 0 | 1/1/1 | 0 |
| item / item_at | 2847 | 4 / 4 | 4 / 4 | 0 |
| item_line / line_starts | 3 / 1 | 3 / 1 | 3 / 1 | 3 / 1 |
| std_* (decls, parsed, read, …) | 1-64 | 0 | 0 | 0 |

**What the numbers show:**

- **`decls` recomputes on every program edit, even a comment.** Equality cutoff is the only thing protecting a body edit.
- **A signature edit to one program fn reruns half of all bodies**, std bodies included, because they all read the one changed `Decls`.
- **`lends` reruns about 16 times on a body edit or a trailing comment.** **(Inference:)** the `lends` keys with `tops = true` read `MarkedGlobals`/`read_globals` (linked.rs:467-473). `MarkedGlobals` reran, and `Top` reruns on any edit, so the likely cause is a value in that chain that is not equal across edits, such as spans or line positions. I didn't confirm the exact field. The next step is `cargo xtask query FILE lends --deps`.
- `top` reruns on any edit because it loads whole module text.

### 6c. What a per-item design would have to keep (facts, not design)

- Body-dependent facts live inside `Decls`: `domain_params`/`ordered_params` (from bodies) and record shapes written in bodies. Their invariant is `items.md` §4.1.
- Equality of the whole `Decls` is checked on every edit. Its cost was not measured here.
- `top_values`/`statements` come from program top-level statements, which are bodies.

---

## Appendix A — every `Decls` field: type, fills, readers

Reads inside the filling fns are dropped. "via views" means read inside an `impl <View> for Decls` method (views.rs, methods.rs, paths.rs), named `Trait::method`. "driver direct" means non-test driver code; a test count follows. "cpl-items internal" means the other in-crate readers.

#### `fns`: `Keyed<FnId, FnDecl>` — decls.rs:599
- filled: decls.rs::add_fn:1744, decls/collect.rs::layer:209,240,992, decls/collect/merge.rs::by_place_frozen:188, decls/collect/merge.rs::merged:406, decls/domains.rs::fresh_results:9,22, decls/shapes.rs::add_shapes:64
- via views: `Paths::path` (:13), `Items::f` (:391), `Items::fn_place` (:440), `TypeTables::getter` (:506), `FnFacts::value_params` (:693), `Methods::renamed_from` (:42)
- driver direct: index.rs:194 (index), index/kinds.rs:106 (items), index/shows.rs:24 (new), index/types.rs:12 (signature_types), lib.rs:829 (front), lib.rs:1044 (units), linked.rs:306 (compute), linked.rs:309 (compute), linked.rs:310 (compute), linked.rs:341 (compute), linked.rs:347 (compute), std_said.rs:120 (std_group_said), std_said.rs:170 (std_unchecked_in); tests: 11
- cpl-items internal (non-view): decls.rs::trait_fns:840, decls.rs::operator_method_of:850, decls.rs::f:931, decls/collect.rs::free_names:1236, decls/collect/merge.rs::merged_roles:245, decls/domains.rs::fill_holes:98,101, decls/domains.rs::domain_params:204,205,206,211,217,220,221,222, decls/domains.rs::trait_dom:259,260,261, decls/domains.rs::place_domains:353,354,355,358,359, decls/domains.rs::by_struct:390,392,402,403,404, decls/marks.rs::of:42,44,67,86,92,98, decls/structs.rs::trait_body:327,335, decls/trait_impl.rs::trait_impl:456,493,494, decls/trait_impl.rs::traces_meet:686, show.rs::show:11

#### `item_fns`: `HashMap<ItemId, Vec<FnId>>` — decls.rs:602
- filled: decls.rs::add_fn:1740, decls/collect/merge.rs::merged:407, decls/shapes.rs::add_shapes:60
- via views: —
- driver direct: —; tests: 1
- cpl-items internal (non-view): decls.rs::fns_of:928

#### `structs`: `Keyed<StructId, StructDecl>` — decls.rs:603
- filled: decls/collect.rs::layer:210,241, decls/collect/merge.rs::by_place_frozen:189, decls/collect/merge.rs::merged:408, decls/names.rs::name_struct:142, decls/structs.rs::struct_body:206
- via views: `Paths::path` (:14), `Items::s` (:397), `Items::struct_ids` (:403), `Items::struct_place` (:443), `Shapes::value_params` (:645), `Shapes::n_params` (:648), `Shapes::owned_params` (:654), `Shapes::field_names` (:669), `Shapes::variant` (:675), `Shapes::variants` (:678), `Methods::shaped` (:34)
- driver direct: index/kinds.rs:113 (items), index/shows.rs:28 (new), index/shows.rs:31 (new), index/types.rs:19 (signature_types), lib.rs:769 (checker), lib.rs:770 (checker); tests: 5
- cpl-items internal (non-view): decls.rs::field:912, decls.rs::s:938, decls/domains.rs::keys:40,47, decls/domains.rs::domain_param_of:76,80, decls/domains.rs::fill_holes:101, decls/domains.rs::domain_params:224, decls/domains.rs::by_struct:393, decls/impls.rs::add_domain_rows:165, decls/inherent.rs::inherent_impl:80, decls/inherent.rs::shaped_impl:118, decls/names.rs::word_names:39, decls/trait_impl.rs::impl_generics:75, decls/trait_impl.rs::trait_impl:242, decls/trait_impl.rs::not_members:649, decls/tyconv/tables.rs::?:31, show.rs::show:12

#### `traits`: `Keyed<TraitId, TraitDecl>` — decls.rs:604
- filled: decls/collect.rs::layer:211,242, decls/collect/merge.rs::by_place_frozen:190, decls/collect/merge.rs::merged:409, decls/names.rs::name_trait:268
- via views: `Paths::path` (:15), `Items::t` (:400), `Items::trait_place` (:446), `Items::impl_traits` (:460), `Signatures::traits_with` (:471), `TypeTables::getter` (:506)
- driver direct: index.rs:690 (module_offers), index/shows.rs:147 (generic); tests: 8
- cpl-items internal (non-view): decls.rs::trait_fns:837, decls.rs::operator_method_of:849, decls.rs::domain_getters:859, decls.rs::walk_of:886, decls.rs::push_impl:1046, decls.rs::add_fn:1347, decls/bounds.rs::bound_ref:42,46,75,111,123, decls/collect.rs::export_free_forms:1181, decls/collect.rs::impl_names:1577,1583, decls/collect/merge.rs::index_impls:540, decls/domains.rs::is_domain:86, decls/domains.rs::domain_params:129,131, decls/domains.rs::trait_dom:249, decls/hidden.rs::hidden_params:16,17,18,20,30,37,38, decls/impls.rs::may_hold_in:38, decls/impls.rs::meets:79, decls/impls.rs::field_trait:94, decls/structs.rs::trait_body:290,291,295,310,311,328,337,341,342, decls/trait_impl.rs::trait_impl:108,165,166,174,195,303,373,384,400,435,456,466, decls/trait_impl.rs::not_members:619,637, show.rs::show:13

#### `impls`: `Keyed<ImplId, ImplDecl>` — decls.rs:605
- filled: decls.rs::push_impl:1053, decls/collect.rs::layer:214,245, decls/collect/merge.rs::by_place_frozen:191, decls/collect/merge.rs::merged:410
- via views: `Paths::path` (:16), `Items::imp` (:406), `Items::impl_row` (:409), `Items::live` (:434)
- driver direct: index/types.rs:122 (item_generics), lib.rs:1047 (units); tests: 3
- cpl-items internal (non-view): decls.rs::trait_impls:1023, decls/collect.rs::has_derived:181, decls/collect/merge.rs::index_impls:533, decls/domains.rs::domain_at:63, decls/domains.rs::domain_params:235, decls/impls.rs::may_hold_in:47, decls/impls.rs::random_written:113, decls/impls.rs::add_domain_rows:163,167, decls/impls.rs::rank_impls:193,195, decls/trait_impl.rs::trait_impl:336,411,413,414,423, show.rs::show:14

#### `item_type_names`: `Vec<(ModId, ItemId, TypeNames)>` — decls.rs:607
- filled: decls/collect/merge.rs::merged:461, decls/inherent.rs::inherent_impl:19, decls/trait_impl.rs::trait_impl:501, decls/tyconv/scope.rs::see:162
- via views: —
- driver direct: index/types.rs:65 (signature_types)
- cpl-items internal (non-view): —

#### `use_names`: `Vec<(ModId, ItemId, UseNames)>` — decls.rs:609
- filled: decls/collect/merge.rs::merged:462
- via views: —
- driver direct: index/types.rs:26 (signature_types)
- cpl-items internal (non-view): decls/imports.rs::record_uses:76

#### `decorator_names`: `Vec<(ModId, ItemId, DecoratorNames)>` — decls.rs:611
- filled: decls/collect/merge.rs::merged:463, decls/decorated.rs::record_decorators:28
- via views: —
- driver direct: index/types.rs:46 (signature_types)
- cpl-items internal (non-view): —

#### `views`: `Layer<Arc<View>>` — decls.rs:614
- filled: decls/collect.rs::layer:948,955, decls/collect.rs::remake_views:1154,1158,1169, decls/collect/merge.rs::by_place_frozen:192, decls/collect/merge.rs::merged:411, views/tests.rs::the_declarations_are_the_signatures_view:10
- via views: `Names::named` (:735), `Names::names` (:752)
- driver direct: —
- cpl-items internal (non-view): decls.rs::named:952, decls.rs::free_form:966, decls.rs::add_fn:1332, decls/collect.rs::has_derived:174, decls/structs.rs::struct_sets:30, decls/structs.rs::struct_defaults:70, decls/structs.rs::struct_body:103, decls/structs.rs::trait_body:233, decls/trait_impl.rs::impl_generics:74, decls/trait_impl.rs::trait_impl:99,101, decls/tyconv.rs::type_names:295

#### `ambiguous`: `Vec<HashSet<Sym>>` — decls.rs:617
- filled: decls/collect.rs::remake_views:1159, decls/collect/merge.rs::merged:421
- via views: `Names::is_ambiguous` (:741)
- driver direct: —
- cpl-items internal (non-view): decls.rs::is_ambiguous:961

#### `module_names`: `Vec<String>` — decls.rs:618
- filled: decls/collect.rs::layer:236, decls/collect/merge.rs::merged:424
- via views: `Names::exporters` (:755), `Names::module_name` (:762)
- driver direct: index.rs:185 (index), index/types.rs:32 (signature_types), std_said.rs:114 (std_group_said), std_said.rs:163 (std_unchecked_in); tests: 2
- cpl-items internal (non-view): decls/collect.rs::collect:117, decls/impls.rs::dom_home:117, show.rs::show:10

#### `of_std`: `Vec<bool>` — decls.rs:620
- filled: decls/collect.rs::layer:253, decls/collect/merge.rs::merged:425
- via views: `Names::exporters` (:756)
- driver direct: —; tests: 1
- cpl-items internal (non-view): —

#### `within`: `Vec<Option<ModId>>` — decls.rs:622
- filled: decls/collect.rs::layer:262, decls/collect/merge.rs::merged:426
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::of_program:996

#### `exports`: `Vec<Arc<HashMap<Sym, (Named, bool)>>>` — decls.rs:625
- filled: decls/collect.rs::remake_views:1150, decls/collect/merge.rs::merged:429
- via views: `Names::export` (:738), `Names::exporters` (:757)
- driver direct: —
- cpl-items internal (non-view): decls.rs::export:956

#### `program`: `ModId` — decls.rs:626
- filled: decls/collect.rs::layer:232,690, decls/collect/merge.rs::merged:432
- via views: `TopLevel::top_values` (:344), `Names::top_value` (:747), `Names::statements` (:768)
- driver direct: check_cx.rs:103 (views), linked/lowered.rs:89 (read_globals); tests: 1
- cpl-items internal (non-view): decls.rs::doms_in:792, decls.rs::of_program:993, decls/impls.rs::dom_home:119

#### `core`: `Option<ModId>` — decls.rs:629
- filled: decls/collect.rs::layer:248, decls/collect/merge.rs::merged:433
- via views: `Names::exporters` (:756)
- driver direct: —
- cpl-items internal (non-view): decls/collect.rs::remake_views:1131

#### `statements`: `Vec<ItemId>` — decls.rs:631
- filled: decls/collect.rs::collect:129, decls/collect/merge.rs::merged:434
- via views: `Names::statements` (:769)
- driver direct: consts.rs:255 (const_reads), consts.rs:303 (new), index/items.rs:57 (memo_fns), lib.rs:1057 (units), linked.rs:114 (compute), std_said.rs:186 (std_unchecked_in); tests: 6
- cpl-items internal (non-view): —

#### `module_errors`: `Vec<Vec<Msg>>` — decls.rs:633
- filled: decls.rs::module_or_program_errors:800, decls/collect.rs::layer:270,308,313,562,571,579,635,699,818,1085, decls/collect.rs::remake_views:1141, decls/collect/merge.rs::merged:435
- via views: `ItemErrors::module_errors` (:201)
- driver direct: —; tests: 1
- cpl-items internal (non-view): —

#### `item_errors`: `ItemErrors` — decls.rs:634
- filled: decls/collect/merge.rs::merged:438
- via views: `ItemErrors::fn_errors` (:192), `ItemErrors::struct_errors` (:195), `ItemErrors::trait_errors` (:198)
- driver direct: —; tests: 1
- cpl-items internal (non-view): decls.rs::add_fn:1797, decls/collect.rs::layer:1065,1071,1076,1080, decls/structs.rs::struct_defaults:97, decls/structs.rs::struct_body:155, decls/trait_impl.rs::trait_impl:257,263

#### `refused`: `Vec<Unbuilt>` — decls.rs:636
- filled: decls/collect.rs::layer:697, decls/collect/merge.rs::merged:439
- via views: —
- driver direct: —
- cpl-items internal (non-view): show.rs::show:18

#### `consts`: `Keyed<ConstId, LibConst>` — decls.rs:637
- filled: decls/collect.rs::layer:212,243,658, decls/collect/merge.rs::by_place_frozen:193, decls/collect/merge.rs::merged:440, decls/names.rs::name_struct:131
- via views: `Paths::path` (:17), `TypeTables::konst` (:492)
- driver direct: index.rs:182 (index), index.rs:365 (of), index.rs:582 (var), index/kinds.rs:126 (items), index/shows.rs:43 (new), index/shows.rs:44 (new), index/shows.rs:45 (new), index/shows.rs:201 (const_)
- cpl-items internal (non-view): decls/tyconv/tables.rs::?:30, show.rs::show:15

#### `contexts`: `Keyed<ContextId, ContextDecl>` — decls.rs:638
- filled: decls/collect.rs::layer:213,244,679, decls/collect/merge.rs::by_place_frozen:194, decls/collect/merge.rs::merged:441
- via views: `Paths::path` (:18), `Items::context_key` (:412), `Items::context` (:415), `Items::context_place` (:449)
- driver direct: —
- cpl-items internal (non-view): —

#### `struct_sets`: `Arc<HashMap<StructId, usize>>` — decls.rs:639
- filled: decls/collect.rs::layer:838, decls/collect/merge.rs::merged:442
- via views: `Shapes::n_sets` (:642)
- driver direct: —
- cpl-items internal (non-view): decls/tyconv/tables.rs::?:36

#### `struct_defaults`: `Arc<HashMap<StructId, Vec<Option<Ty>>>>` — decls.rs:641
- filled: decls/collect/merge.rs::merged:445, decls/structs.rs::struct_defaults:96
- via views: `Shapes::struct_defaults` (:651)
- driver direct: —
- cpl-items internal (non-view): decls/tyconv/tables.rs::?:37

#### `struct_arity`: `Arc<HashMap<StructId, Vec<(StructId, usize)>>>` — decls.rs:644
- filled: decls/collect/merge.rs::merged:448, decls/names.rs::name_struct:67
- via views: `Shapes::by_arity` (:657)
- driver direct: —
- cpl-items internal (non-view): decls/collect.rs::layer:737, decls/tyconv/tables.rs::?:38

#### `tuples`: `Arc<HashMap<usize, StructId>>` — decls.rs:646
- filled: decls/collect/merge.rs::merged:451, decls/names.rs::name_struct:87
- via views: `Shapes::tuple` (:660)
- driver direct: —
- cpl-items internal (non-view): decls/collect.rs::product:1276, decls/tyconv/tables.rs::?:39

#### `member_types`: `Arc<HashMap<Sym, StructId>>` — decls.rs:648
- filled: decls/collect.rs::layer:281, decls/collect/merge.rs::merged:452, decls/names.rs::name_struct:125
- via views: `Shapes::member` (:672)
- driver direct: —
- cpl-items internal (non-view): decls/tyconv/tables.rs::?:43

#### `sugar`: `Sugar` — decls.rs:650
- filled: decls.rs::add_fn:1645,1646, decls/collect/merge.rs::merged:455, decls/names.rs::name_struct:95,96,97,98
- via views: `RoleStructs::role_struct` (:512), `RoleRows::role_fn` (:549)
- driver direct: —
- cpl-items internal (non-view): decls/collect/merge.rs::merged_sugar:217,220, decls/domains.rs::fresh_results:14, decls/tyconv/tables.rs::?:40

#### `roles`: `Roles` — decls.rs:652
- filled: decls.rs::add_fn:1643,1644,1647,1648,1649,1650,1651, decls/collect/merge.rs::merged:456, decls/names.rs::name_struct:92,93,94,99,100, decls/names.rs::name_trait:202,203,204,205,206,207,208,209,210,211,212,213,214,215,216,217,218,219
- via views: `TypeTables::getter` (:505), `RoleStructs::role_struct` (:512), `RoleRows::role_trait` (:519), `RoleRows::role_fn` (:542), `Marks::role_fns` (:623)
- driver direct: dump.rs:171 (census); tests: 1
- cpl-items internal (non-view): decls.rs::domain_getters:856, decls.rs::iteration_walk:881, decls.rs::iteration_own_walk:894, decls.rs::arg_may_be_domain:1029, decls/collect.rs::layer:275,276,1001,1028,1033, decls/collect/merge.rs::merged_roles:234,237,240,242, decls/domains.rs::fresh_results:7, decls/domains.rs::domain_params:122,130, decls/impls.rs::random_written:111, decls/impls.rs::push_rows:124, decls/impls.rs::add_domain_rows:161, decls/indexed.rs::params:15, decls/indexed.rs::apply:46, decls/marks.rs::of:96, decls/structs.rs::struct_body:156, decls/trait_impl.rs::trait_impl:229, decls/tyconv/tables.rs::?:41

#### `records`: `Arc<HashMap<Vec<String>, StructId>>` — decls.rs:655
- filled: decls/collect/merge.rs::merged:457, decls/names.rs::name_struct:120
- via views: `Shapes::record` (:663), `Shapes::record_fields` (:666)
- driver direct: —
- cpl-items internal (non-view): decls/collect.rs::product:1283, decls/tyconv/tables.rs::?:42

#### `aliases`: `Keyed<AliasId, AliasDecl>` — decls.rs:656
- filled: decls/collect.rs::layer:215,246,813, decls/collect/merge.rs::by_place_frozen:195, decls/collect/merge.rs::merged:458
- via views: `TypeTables::alias` (:489)
- driver direct: index.rs:357 (of), index.rs:386 (shown), index.rs:691 (module_offers), index.rs:691 (module_offers), index/kinds.rs:121 (items), index/kinds.rs:182 (alias), index/kinds.rs:204 (builds), index/shows.rs:35 (new), index/types.rs:125 (item_generics)
- cpl-items internal (non-view): decls/rests.rs::walk_path:103, decls/tyconv/scope.rs::see:131,132, decls/tyconv/tables.rs::?:29, show.rs::show:16

#### `errors`: `Vec<Msg>` — decls.rs:657
- filled: decls.rs::add_fn:1670, decls/collect.rs::layer:307,561,570,578,1066,1072,1081,1086, decls/collect/merge.rs::merged:459, decls/names.rs::name_struct:69,86,103,112, decls/names.rs::name_trait:222,227,236,267
- via views: —
- driver direct: lib.rs:811 (front), lib.rs:874 (front), std_said.rs:140 (std_group_said), std_said.rs:190 (std_unchecked_in)
- cpl-items internal (non-view): decls/overload.rs::join_overloads:211, show.rs::show:17

#### `misdeclared`: `Vec<(SourceId, cpl_diag::Code, String)>` — decls.rs:659
- filled: decls.rs::add_fn:1716,1732, decls/collect.rs::layer:934,998,1038, decls/collect.rs::impl_names:1588,1597, decls/collect/merge.rs::merged:460, decls/inherent.rs::inherent_impl:86, decls/overload.rs::join_overloads:217, decls/trait_impl.rs::trait_impl:322,353,374,385,401
- via views: —
- driver direct: lib.rs:757 (checker)
- cpl-items internal (non-view): —

#### `absent`: `Vec<Absent>` — decls.rs:662
- filled: decls/collect/merge.rs::merged:464, decls/trait_impl.rs::trait_impl:417,421
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `rejected_bodies`: `std::collections::HashSet<FnId>` — decls.rs:665
- filled: decls.rs::add_fn:1717, decls/collect/merge.rs::merged:465
- via views: `FnFacts::body_rejected` (:708)
- driver direct: —
- cpl-items internal (non-view): —

#### `refused_fns`: `std::collections::HashSet<FnId>` — decls.rs:668
- filled: decls/collect.rs::layer:1077, decls/collect/merge.rs::merged:466
- via views: `FnFacts::refused` (:705)
- driver direct: —
- cpl-items internal (non-view): —

#### `methods`: `HashMap<Sym, Vec<FnId>>` — decls.rs:671
- filled: decls/collect.rs::layer:950, decls/collect/merge.rs::merged:467
- via views: `Methods::methods_named` (:26), `Methods::method_names` (:29)
- driver direct: —
- cpl-items internal (non-view): —

#### `overloads`: `HashMap<FnId, Vec<FnId>>` — decls.rs:674
- filled: decls/collect/merge.rs::merged:468, decls/overload.rs::join_overloads:199
- via views: `FnFacts::overloads` (:687)
- driver direct: index.rs:444 (overload_group)
- cpl-items internal (non-view): —

#### `place_pairs`: `std::collections::BTreeMap<FnId, FnId>` — decls.rs:677
- filled: decls/collect/merge.rs::merged:469, decls/overload.rs::join_overloads:203,204
- via views: `FnFacts::place_pair` (:714)
- driver direct: —
- cpl-items internal (non-view): decls/overload.rs::clash_pair:177

#### `top_doms`: `HashMap<Sym, Ty>` — decls.rs:680
- filled: decls/collect.rs::layer:776, decls/collect.rs::product:1306, decls/collect/merge.rs::merged:472, decls/domains.rs::fill_holes:105, decls/names.rs::name_struct:184, decls/result.rs::fresh_doms:131
- via views: `DomFacts::top_dom` (:720)
- driver direct: index.rs:635 (top_domain), index.rs:702 (module_offers), index/kinds.rs:122 (items), index/shows.rs:38 (new)
- cpl-items internal (non-view): decls.rs::doms_in:793

#### `fresh_doms`: `Vec<(cpl_ty::ty::DomId, String)>` — decls.rs:683
- filled: decls/collect/merge.rs::merged:473, decls/domains.rs::fill_holes:102, decls/names.rs::name_struct:181, decls/result.rs::fresh_doms:128
- via views: `DomFacts::fresh_dom` (:726)
- driver direct: lib.rs:751 (checker)
- cpl-items internal (non-view): —

#### `dom_keys`: `Vec<cpl_ty::ty::DomId>` — decls.rs:686
- filled: decls.rs::new_dom:396, decls/collect/merge.rs::merged:475
- via views: `Items::dom_rows` (:418)
- driver direct: lib.rs:748 (checker)
- cpl-items internal (non-view): decls/impls.rs::add_domain_rows:139,149,150,158

#### `dom_seen` (private): `HashSet<cpl_ty::ty::DomId>` — decls.rs:687
- filled: decls.rs::new_dom:395, decls/collect/merge.rs::merged:522
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `dom_rows_made`: `usize` — decls.rs:689
- filled: decls/collect/merge.rs::merged:474, decls/impls.rs::add_domain_rows:158
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `dom_random`: `Vec<cpl_ty::ty::DomId>` — decls.rs:692
- filled: decls/collect/merge.rs::merged:476, decls/impls.rs::add_domain_rows:146,155
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `top_ranges`: `Arc<Vec<TopRange>>` — decls.rs:694
- filled: decls.rs::add_fn:1810, decls/collect/merge.rs::merged:477
- via views: `Items::ranges_after` (:387)
- driver direct: —
- cpl-items internal (non-view): —

#### `ranges_after`: `Arc<HashMap<ItemId, Vec<SourceId>>>` — decls.rs:696
- filled: decls.rs::add_fn:1808, decls/collect/merge.rs::merged:480
- via views: `Items::ranges_after` (:385)
- driver direct: —
- cpl-items internal (non-view): —

#### `enum_rows`: `Vec<StructId>` — decls.rs:698
- filled: decls/collect/merge.rs::merged:483, decls/impls.rs::add_domain_rows:184
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `dom_made` (private): `HashMap<ItemId, u32>` — decls.rs:700
- filled: decls.rs::new_dom:388, decls/collect/merge.rs::merged:523
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `fresh_slots`: `Vec<(FnId, Vec<usize>)>` — decls.rs:702
- filled: decls.rs::add_fn:1685, decls/collect/merge.rs::merged:484, decls/domains.rs::fresh_results:21
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `ret_holes`: `Vec<FnId>` — decls.rs:704
- filled: decls.rs::add_fn:1688, decls/collect/merge.rs::merged:485
- via views: `FnFacts::ret_hole` (:702)
- driver direct: —
- cpl-items internal (non-view): decls/domains.rs::fresh_results:8

#### `top_values`: `Arc<Vec<TopValue>>` — decls.rs:706
- filled: decls/collect.rs::layer:326, decls/collect/merge.rs::merged:486
- via views: `TopLevel::top_values` (:345), `Items::top_name` (:394), `TypeTables::top_value` (:498), `Names::top_value` (:748)
- driver direct: —; tests: 1
- cpl-items internal (non-view): decls.rs::add_fn:1804,1807, decls/tyconv/tables.rs::?:32

#### `operators`: `Vec<(Sym, TraitId)>` — decls.rs:709
- filled: decls/collect/merge.rs::merged:487, decls/names.rs::name_trait:260
- via views: `RoleRows::is_operator_trait` (:582), `RoleRows::operator_of` (:585)
- driver direct: —
- cpl-items internal (non-view): decls.rs::operator_traits_of:827, decls.rs::operator_fns:872, decls.rs::add_fn:1604

#### `operator_methods`: `HashMap<TraitId, Sym>` — decls.rs:712
- filled: decls/collect/merge.rs::merged:488, decls/names.rs::name_trait:261
- via views: —
- driver direct: —
- cpl-items internal (non-view): —

#### `literals`: `Vec<(Sym, TraitId)>` — decls.rs:715
- filled: decls/collect/merge.rs::merged:489, decls/names.rs::name_trait:247
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::literal_trait_of:820

#### `domain_params`: `HashMap<FnId, Vec<usize>>` — decls.rs:717
- filled: decls/collect/merge.rs::merged:490, decls/domains.rs::domain_params:239, decls/domains.rs::trait_dom:271,283, decls/domains.rs::place_domains:371, decls/domains.rs::by_struct:410
- via views: `FnFacts::domain_params` (:690)
- driver direct: —
- cpl-items internal (non-view): —

#### `ordered_params`: `HashMap<FnId, Vec<usize>>` — decls.rs:719
- filled: decls/collect/merge.rs::merged:491, decls/domains.rs::domain_params:217
- via views: `FnFacts::ordered_params` (:696)
- driver direct: —
- cpl-items internal (non-view): —

#### `coercions`: `Vec<FnId>` — decls.rs:722
- filled: decls.rs::add_fn:1627, decls/collect/merge.rs::merged:492
- via views: `Marks::marked_fns` (:633)
- driver direct: —
- cpl-items internal (non-view): decls/marks.rs::of:66

#### `view_fns`: `Vec<FnId>` — decls.rs:724
- filled: decls.rs::add_fn:1630, decls/collect/merge.rs::merged:493
- via views: `Marks::marked_fns` (:634)
- driver direct: —
- cpl-items internal (non-view): decls/marks.rs::of:85

#### `memo_homes`: `HashMap<Sym, (usize, Sym)>` — decls.rs:727
- filled: decls/collect.rs::layer:549, decls/collect/merge.rs::merged:494
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::memo_word:907, decls/collect.rs::remake_views:1160, decls/decorated.rs::decorator_names:60

#### `role_members`: `HashMap<cpl_syntax::grammar::RoleMember, (Sym, FnId)>` — decls.rs:729
- filled: decls/collect.rs::layer:1055, decls/collect/merge.rs::merged:495
- via views: `RoleRows::role_member` (:579)
- driver direct: —
- cpl-items internal (non-view): —

#### `memo_clears`: `HashMap<FnId, FnId>` — decls.rs:731
- filled: decls/collect/merge.rs::merged:496
- via views: `FnFacts::memo_clear` (:699)
- driver direct: —
- cpl-items internal (non-view): —

#### `from_op`: `Vec<FnId>` — decls.rs:733
- filled: decls.rs::add_fn:1591, decls/collect/merge.rs::merged:497
- via views: `Marks::marked_fns` (:632)
- driver direct: —
- cpl-items internal (non-view): decls/marks.rs::of:91

#### `op_fns`: `Vec<(Sym, FnId)>` — decls.rs:736
- filled: decls.rs::add_fn:1620, decls/collect/merge.rs::merged:498
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::operator_fn_of:807, decls.rs::operator_fns:874

#### `pattern_fns`: `Vec<FnId>` — decls.rs:739
- filled: decls.rs::add_fn:1633, decls/collect/merge.rs::merged:499
- via views: `Marks::marked_fns` (:631)
- driver direct: —
- cpl-items internal (non-view): decls/marks.rs::of:97

#### `input_fns`: `Vec<FnId>` — decls.rs:742
- filled: decls.rs::add_fn:1673, decls/collect/merge.rs::merged:500
- via views: `Marks::marked_fns` (:629)
- driver direct: —
- cpl-items internal (non-view): —

#### `test_fns`: `Vec<(FnId, SourceId)>` — decls.rs:744
- filled: decls.rs::add_fn:1791, decls/collect/merge.rs::merged:501
- via views: —
- driver direct: lib.rs:760 (checker)
- cpl-items internal (non-view): —

#### `interactor_fns`: `Vec<(FnId, SourceId)>` — decls.rs:747
- filled: decls.rs::add_fn:1794, decls/collect/merge.rs::merged:502
- via views: —
- driver direct: lib.rs:763 (checker)
- cpl-items internal (non-view): —

#### `index_fns`: `Vec<FnId>` — decls.rs:749
- filled: decls.rs::add_fn:1580, decls/collect/merge.rs::merged:503
- via views: `Marks::marked_fns` (:630)
- driver direct: —
- cpl-items internal (non-view): decls/marks.rs::of:43,51

#### `marks_by`: `MarkIndex` — decls.rs:751
- filled: decls/collect.rs::layer:1089, decls/collect/merge.rs::merged:504,527
- via views: `MarkSearches::index_fns` (:592), `MarkSearches::index_key` (:598), `MarkSearches::index_view` (:601), `MarkSearches::coercion` (:604), `MarkSearches::view` (:607), `MarkSearches::marked_from_op` (:610), `MarkSearches::traces` (:613), `MarkSearches::pattern_of` (:616)
- driver direct: —
- cpl-items internal (non-view): —

#### `top_dom_names`: `HashMap<cpl_ty::ty::DomId, Sym>` — decls.rs:753
- filled: decls/collect.rs::layer:1092, decls/collect/merge.rs::merged:505
- via views: `DomFacts::top_dom_name` (:723)
- driver direct: —
- cpl-items internal (non-view): —

#### `free_forms`: `HashMap<FnId, (TraitId, Sym)>` — decls.rs:756
- filled: decls.rs::add_fn:1585, decls/collect/merge.rs::merged:506
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::free_form:967, decls/collect.rs::export_free_forms:1180,1196, decls/collect.rs::free_names:1237

#### `seen`: `Vec<bool>` — decls.rs:758
- filled: decls/collect.rs::layer:271, decls/collect/merge.rs::merged:507
- via views: —
- driver direct: —; tests: 1
- cpl-items internal (non-view): decls.rs::seen:1004

#### `unseen_records`: `HashSet<StructId>` — decls.rs:760
- filled: decls/collect.rs::layer:407, decls/collect/merge.rs::merged:508
- via views: —
- driver direct: —
- cpl-items internal (non-view): decls.rs::live:1015

#### `impls_by_trait`: `HashMap<TraitId, Vec<ImplId>>` — decls.rs:762
- filled: decls.rs::push_impl:1040, decls/collect.rs::layer:1021, decls/collect/merge.rs::merged:512, decls/collect/merge.rs::index_impls:534
- via views: `Items::impls_by_trait` (:425), `Items::impl_traits` (:453)
- driver direct: —
- cpl-items internal (non-view): decls.rs::trait_impls:1022, decls/collect.rs::has_derived:180, decls/impls.rs::random_written:111, decls/impls.rs::add_domain_rows:161, decls/impls.rs::rank_impls:198

#### `impls_by_member`: `HashMap<Sym, Vec<ImplId>>` — decls.rs:763
- filled: decls.rs::push_impl:1050, decls/collect.rs::layer:1021, decls/collect/merge.rs::merged:513, decls/collect/merge.rs::index_impls:544
- via views: `Items::impls_named` (:431)
- driver direct: —
- cpl-items internal (non-view): —

#### `impls_by_head`: `HashMap<StructId, Vec<TraitId>>` — decls.rs:766
- filled: decls.rs::push_impl:1042, decls/collect/merge.rs::merged:514, decls/collect/merge.rs::index_impls:536
- via views: `Items::impl_traits` (:454)
- driver direct: —
- cpl-items internal (non-view): —

#### `impls_unheaded`: `Vec<TraitId>` — decls.rs:767
- filled: decls.rs::push_impl:1043, decls/collect/merge.rs::merged:515, decls/collect/merge.rs::index_impls:537
- via views: `Items::impl_traits` (:455)
- driver direct: —
- cpl-items internal (non-view): —

#### `syms`: `Syms` — decls.rs:769
- filled: decls.rs::add_fn:1334, decls/collect.rs::layer:225,227,289,290,298,318,425,485,491,537,542,548,588,645,799, decls/collect.rs::remake_views:1142,1143,1147, decls/collect/merge.rs::merged:516, decls/inherent.rs::inherent_impl:29,54, decls/inherent.rs::shaped_impl:101, decls/trait_impl.rs::impl_generics:67, decls/trait_impl.rs::trait_impl:451,456
- via views: `Signatures::sym` (:468), `Texts::text` (:479), `TypeTables::getter` (:506), `Shapes::record` (:663), `Shapes::record_fields` (:666), `Methods::method_names` (:30), `Methods::renamed_from` (:40)
- driver direct: check_cx.rs:102 (views), index/kinds.rs:199 (builds), linked/lowered.rs:98 (read_globals)
- cpl-items internal (non-view): decls.rs::sym:898, decls.rs::text:901, decls.rs::named:952, decls/bounds.rs::bound_ref:76, decls/collect.rs::export_free_forms:1188,1190, decls/collect.rs::free_names:1214,1250, decls/collect.rs::product:1294,1301,1305, decls/domains.rs::fill_holes:104, decls/domains.rs::domain_params:133, decls/domains.rs::struct_places:334, decls/hidden.rs::hidden_params:23,26,44,50, decls/indexed.rs::params:29, decls/names.rs::word_names:46, decls/names.rs::name_struct:124,183, decls/names.rs::name_trait:231,242,253, decls/rests.rs::bare:37, decls/rests.rs::walk_path:96, decls/result.rs::fresh_doms:130,132, decls/structs.rs::trait_body:226,230, decls/tyconv/tables.rs::?:33, views/tests.rs::the_declarations_are_the_signatures_view:8

#### `core_types`: `Arc<HashMap<Sym, CoreType>>` — decls.rs:771
- filled: decls/collect.rs::layer:227, decls/collect/merge.rs::merged:517
- via views: `TypeTables::core_type` (:485)
- driver direct: —
- cpl-items internal (non-view): decls/tyconv/tables.rs::?:44

#### `impls_ranked`: `Option<HashMap<TraitId, Vec<ImplId>>>` — decls.rs:774
- filled: decls.rs::push_impl:1038, decls/collect.rs::layer:229, decls/collect/merge.rs::merged:521, decls/impls.rs::rank_impls:201
- via views: `Items::ranked` (:428)
- driver direct: —
- cpl-items internal (non-view): —

## Appendix B — view method callers by crate (LSIF; first 4 sites outside cpl-items shown)

#### TypeTables
- `alias` (decl@views.rs:23 impl:Decls@views.rs:488): cpl-items 5, cpl-check 1 — cpl-check: call.rs:311
- `konst` (decl@views.rs:24 impl:Decls@views.rs:491): cpl-items 2, cpl-check 1, cpl-lower 1 — cpl-check: top.rs:92; cpl-lower: konst.rs:9
- `core_type` (decl@views.rs:26 impl:Decls@views.rs:484): cpl-items 2
- `top_value` (decl@views.rs:28 impl:Decls@views.rs:494): cpl-items 5
- `operator` (decl@views.rs:33 impl:Decls@views.rs:501): cpl-items 1
- `getter` (decl@views.rs:35 impl:Decls@views.rs:504): cpl-items 2

#### RoleRows
- `role_trait` (decl@views.rs:42 impl:Decls@views.rs:517): cpl-check 31, cpl-items 6, cpl-lower 3, cpl-driver 1 — cpl-check: counted.rs:52, counted.rs:63, counted.rs:87, counted.rs:88; cpl-lower: doms.rs:22, doms.rs:24, lib.rs:1117; cpl-driver: inputs.rs:33
- `role_fn` (decl@views.rs:44 impl:Decls@views.rs:540): cpl-check 10, cpl-driver 1 — cpl-check: answers.rs:119, call.rs:1475, expr.rs:1283, expr.rs:1362; cpl-driver: inputs.rs:172
- `marked` (decl@views.rs:46 impl:Decls@views.rs:554): cpl-check 3 — cpl-check: call.rs:1612, pattern/optional.rs:18, stmt.rs:1666
- `binary_operator` (decl@views.rs:48 impl:Decls@views.rs:557): cpl-check 1 — cpl-check: from_op.rs:45
- `unary_operator` (decl@views.rs:50 impl:Decls@views.rs:560): no callers found
- `operator_traits` (decl@views.rs:52 impl:Decls@views.rs:563): cpl-check 7, cpl-driver 1 — cpl-check: cell.rs:66, expr.rs:124, expr.rs:147, expr.rs:182; cpl-driver: inputs.rs:147
- `operator_method` (decl@views.rs:54 impl:Decls@views.rs:566): cpl-check 8 — cpl-check: cell.rs:67, expr.rs:122, expr.rs:149, expr.rs:184
- `literal_trait` (decl@views.rs:56 impl:Decls@views.rs:569): cpl-check 2, cpl-driver 1 — cpl-check: list.rs:28, stmt.rs:1585; cpl-driver: inputs.rs:171
- `walk` (decl@views.rs:58 impl:Decls@views.rs:572): cpl-check 2 — cpl-check: loops.rs:50, loops.rs:145
- `own_walk` (decl@views.rs:60 impl:Decls@views.rs:575): cpl-check 1 — cpl-check: loops.rs:48
- `role_member` (decl@views.rs:62 impl:Decls@views.rs:578): cpl-check 1 — cpl-check: memo.rs:52
- `is_operator_trait` (decl@views.rs:64 impl:Decls@views.rs:581): cpl-driver 1 — cpl-driver: index.rs:510
- `operator_of` (decl@views.rs:66 impl:Decls@views.rs:584): cpl-check 1 — cpl-check: member.rs:203

#### Marks
- `role_fns` (decl@views.rs:74 impl:Decls@views.rs:621): cpl-driver 2 — cpl-driver: consts.rs:496, lib.rs:880
- `marked_fns` (decl@views.rs:76 impl:Decls@views.rs:627): cpl-items 1

#### MarkSearches
- `index_fns` (decl@views.rs:84 impl:Decls@views.rs:590): cpl-check 2 — cpl-check: index.rs:253, index.rs:471
- `index_key` (decl@views.rs:87 impl:Decls@views.rs:597): cpl-check 1 — cpl-check: index.rs:53
- `index_view` (decl@views.rs:89 impl:Decls@views.rs:600): cpl-check 1 — cpl-check: index.rs:70
- `coercion` (decl@views.rs:91 impl:Decls@views.rs:603): cpl-check 3 — cpl-check: counted.rs:195, counted.rs:204, index.rs:243
- `view` (decl@views.rs:93 impl:Decls@views.rs:606): cpl-check 1 — cpl-check: view.rs:17
- `marked_from_op` (decl@views.rs:95 impl:Decls@views.rs:609): cpl-check 2 — cpl-check: from_op.rs:104, from_op.rs:129
- `traces` (decl@views.rs:97 impl:Decls@views.rs:612): cpl-driver 1 — cpl-driver: lib.rs:830
- `pattern_of` (decl@views.rs:99 impl:Decls@views.rs:615): cpl-check 1 — cpl-check: pattern/optional.rs:60

#### RoleStructs
- `role_struct` (decl@views.rs:106 impl:Decls@views.rs:511): cpl-check 28, cpl-items 3, cpl-driver 1 — cpl-check: call.rs:605, call.rs:658, counted.rs:190, entry.rs:112; cpl-driver: inputs.rs:188

#### Shapes
- `n_sets` (decl@views.rs:129 impl:Decls@views.rs:641): cpl-items 4, cpl-check 2 — cpl-check: range.rs:207, range.rs:391
- `value_params` (decl@views.rs:131 impl:Decls@views.rs:644): cpl-check 1, cpl-items 1 — cpl-check: call.rs:303
- `n_params` (decl@views.rs:133 impl:Decls@views.rs:647): cpl-items 2
- `struct_defaults` (decl@views.rs:135 impl:Decls@views.rs:650): cpl-check 2, cpl-items 2 — cpl-check: call.rs:615, call.rs:1459
- `owned_params` (decl@views.rs:138 impl:Decls@views.rs:653): cpl-items 1
- `by_arity` (decl@views.rs:140 impl:Decls@views.rs:656): cpl-check 3, cpl-items 1 — cpl-check: call.rs:288, member.rs:996, members.rs:62
- `tuple` (decl@views.rs:143 impl:Decls@views.rs:659): cpl-check 17, cpl-items 2 — cpl-check: call.rs:918, call.rs:920, call.rs:926, cell.rs:189
- `record` (decl@views.rs:145 impl:Decls@views.rs:662): cpl-check 2, cpl-items 2 — cpl-check: domain.rs:502, range.rs:342
- `record_fields` (decl@views.rs:147 impl:Decls@views.rs:665): cpl-items 2, cpl-check 1 — cpl-check: expr.rs:1698
- `field_names` (decl@views.rs:149 impl:Decls@views.rs:668): cpl-check 1, cpl-items 1 — cpl-check: expr.rs:1214
- `member` (decl@views.rs:151 impl:Decls@views.rs:671): cpl-check 1, cpl-items 1 — cpl-check: range.rs:400
- `variant` (decl@views.rs:153 impl:Decls@views.rs:674): cpl-items 2, cpl-check 1 — cpl-check: expr.rs:1205
- `variants` (decl@views.rs:155 impl:Decls@views.rs:677): cpl-items 1
- `with_defaults_of` (decl@views.rs:157): cpl-check 6, cpl-items 1 — cpl-check: call.rs:360, member.rs:513, member.rs:988, member.rs:1011

#### Lines
- `program_line` (decl@views.rs:170): cpl-lower 4 — cpl-lower: intrinsic.rs:59, konst.rs:31, lib.rs:272, lib.rs:494

#### Texts
- `text` (decl@views.rs:174 impl:Decls@views.rs:478): cpl-check 27, cpl-items 3, cpl-driver 2 — cpl-check: assign.rs:437, counted.rs:155, domain.rs:551, expr.rs:1215; cpl-driver: inputs.rs:185, inputs.rs:332

#### ItemErrors
- `fn_errors` (decl@views.rs:181 impl:Decls@views.rs:191): cpl-check 1 — cpl-check: lib.rs:1588
- `struct_errors` (decl@views.rs:183 impl:Decls@views.rs:194): cpl-check 1 — cpl-check: lib.rs:1590
- `trait_errors` (decl@views.rs:185 impl:Decls@views.rs:197): cpl-check 1 — cpl-check: lib.rs:1598
- `module_errors` (decl@views.rs:187 impl:Decls@views.rs:200): cpl-check 1 — cpl-check: lib.rs:1600

#### Items
- `ranges_after` (decl@views.rs:208 impl:Decls@views.rs:384): cpl-check 1 — cpl-check: domain.rs:745
- `f` (decl@views.rs:209 impl:Decls@views.rs:390): cpl-check 130, cpl-driver 32, cpl-items 18, cpl-lower 5 — cpl-check: answers.rs:102, answers.rs:122, call.rs:154, call.rs:217; cpl-driver: inputs.rs:72, inputs.rs:83, inputs.rs:115, inputs.rs:139; cpl-lower: intrinsic.rs:8, lib.rs:235, lib.rs:794, lib.rs:866
- `s` (decl@views.rs:210 impl:Decls@views.rs:396): cpl-check 87, cpl-driver 9, cpl-items 9, cpl-lower 3 — cpl-check: assign.rs:432, call.rs:101, call.rs:101, call.rs:346; cpl-driver: inputs.rs:50, inputs.rs:93, inputs.rs:176, inputs.rs:179; cpl-lower: lib.rs:90, show.rs:22, show.rs:28
- `t` (decl@views.rs:211 impl:Decls@views.rs:399): cpl-check 52, cpl-items 20, cpl-driver 9, cpl-lower 2 — cpl-check: call.rs:673, cell.rs:278, counted.rs:64, expr.rs:376; cpl-driver: inputs.rs:40, inputs.rs:132, inputs.rs:136, inputs.rs:309; cpl-lower: lib.rs:1118, show.rs:23
- `struct_ids` (decl@views.rs:213 impl:Decls@views.rs:402): cpl-lower 1 — cpl-lower: lib.rs:187
- `imp` (decl@views.rs:215 impl:Decls@views.rs:405): cpl-check 10, cpl-driver 5, cpl-items 5, cpl-lower 2 — cpl-check: call.rs:374, cell.rs:70, expr.rs:440, lib.rs:378; cpl-driver: inputs.rs:144, inputs.rs:173, lib.rs:783, dump.rs:176; cpl-lower: lib.rs:237, show.rs:25
- `impl_row` (decl@views.rs:217 impl:Decls@views.rs:408): cpl-items 1
- `context_key` (decl@views.rs:220 impl:Decls@views.rs:411): cpl-check 2 — cpl-check: instances.rs:160, lib.rs:1571
- `context` (decl@views.rs:222 impl:Decls@views.rs:414): cpl-check 2 — cpl-check: member.rs:744, stmt.rs:1475
- `top_name` (decl@views.rs:224 impl:Decls@views.rs:393): cpl-check 1 — cpl-check: unify.rs:1542
- `impls_by_trait` (decl@views.rs:226 impl:Decls@views.rs:424): cpl-check 2, cpl-items 2 — cpl-check: lib.rs:376, memo.rs:224
- `dom_rows` (decl@views.rs:230 impl:Decls@views.rs:417): cpl-check 2, cpl-driver 1, cpl-lower 1 — cpl-check: domain.rs:187, instances.rs:253; cpl-driver: inputs.rs:335; cpl-lower: doms.rs:12
- `ranked` (decl@views.rs:232 impl:Decls@views.rs:427): cpl-items 1
- `impls_named` (decl@views.rs:234 impl:Decls@views.rs:430): cpl-items 1
- `live` (decl@views.rs:236 impl:Decls@views.rs:433): cpl-items 2, cpl-check 1, cpl-driver 1 — cpl-check: lib.rs:377; cpl-driver: lib.rs:784
- `fns_of` (decl@views.rs:238 impl:Decls@views.rs:436): cpl-check 2, cpl-items 1 — cpl-check: key.rs:22, lib.rs:1688
- `impl_traits` (decl@views.rs:241 impl:Decls@views.rs:451): cpl-check 2, cpl-items 2 — cpl-check: members.rs:113, members.rs:145
- `fn_place` (decl@views.rs:245 impl:Decls@views.rs:439): cpl-check 3, cpl-driver 3, cpl-lower 1 — cpl-check: from_op.rs:133, lambda.rs:131, oblige.rs:434; cpl-driver: inputs.rs:19, inputs.rs:235, lib.rs:559; cpl-lower: lib.rs:1702
- `struct_place` (decl@views.rs:246 impl:Decls@views.rs:442): cpl-driver 2 — cpl-driver: inputs.rs:22, inputs.rs:238
- `trait_place` (decl@views.rs:247 impl:Decls@views.rs:445): cpl-check 2, cpl-driver 2, cpl-items 1 — cpl-check: member.rs:623, member.rs:1247; cpl-driver: inputs.rs:25, inputs.rs:241
- `context_place` (decl@views.rs:248 impl:Decls@views.rs:448): cpl-check 2 — cpl-check: lib.rs:1565, lib.rs:1566

#### Signatures
- `sym` (decl@views.rs:254 impl:Decls@views.rs:467): cpl-check 2, cpl-driver 2 — cpl-check: answers.rs:136, instances.rs:144; cpl-driver: inputs.rs:147, inputs.rs:171
- `traits_with` (decl@views.rs:257 impl:Decls@views.rs:470): cpl-items(test) 1, cpl-items 1

#### Names
- `named` (decl@views.rs:264 impl:Decls@views.rs:734): cpl-check 4, cpl-items 4 — cpl-check: expr.rs:1193, has_bound.rs:32, instances.rs:144, memo.rs:325
- `export` (decl@views.rs:266 impl:Decls@views.rs:737): cpl-check 1, cpl-items 1 — cpl-check: member.rs:803
- `is_ambiguous` (decl@views.rs:268 impl:Decls@views.rs:740): cpl-check 1 — cpl-check: expr.rs:1202
- `free_form` (decl@views.rs:271 impl:Decls@views.rs:743): cpl-check 3 — cpl-check: call.rs:854, expr.rs:1124, member.rs:609
- `fn_named` (decl@views.rs:272): cpl-check 3 — cpl-check: answers.rs:137, expr.rs:1196, lib.rs:1141
- `struct_named` (decl@views.rs:278): cpl-check 1 — cpl-check: expr.rs:1199
- `top_value` (decl@views.rs:285 impl:Decls@views.rs:746): cpl-check 1 — cpl-check: stmt.rs:146
- `names` (decl@views.rs:287 impl:Decls@views.rs:751): cpl-check 3, cpl-items 2, cpl-driver 1 — cpl-check: member.rs:613, members.rs:158, name.rs:192; cpl-driver: index.rs:672
- `exporters` (decl@views.rs:289 impl:Decls@views.rs:754): cpl-check 1, cpl-driver(test) 1 — cpl-check: name.rs:202; cpl-driver(test): tests/libraries.rs:91
- `module_name` (decl@views.rs:291 impl:Decls@views.rs:761): cpl-check 2, cpl-items 1, cpl-driver(test) 1 — cpl-check: lib.rs:1586, name.rs:203; cpl-driver(test): tests/libraries.rs:95
- `of_program` (decl@views.rs:293 impl:Decls@views.rs:764): cpl-driver 1 — cpl-driver: inputs.rs:298
- `statements` (decl@views.rs:295 impl:Decls@views.rs:767): no callers found

#### FnFacts
- `writes_cache` (decl@views.rs:301 impl:Decls@views.rs:683): cpl-check 3, cpl-lower 1 — cpl-check: call.rs:515, cell.rs:404, member.rs:124; cpl-lower: lib.rs:240
- `overloads` (decl@views.rs:303 impl:Decls@views.rs:686): cpl-check 3, cpl-items 1 — cpl-check: call.rs:206, lookup.rs:38, resolved.rs:310
- `domain_params` (decl@views.rs:305 impl:Decls@views.rs:689): cpl-check 2 — cpl-check: oblige.rs:659, oblige.rs:682
- `value_params` (decl@views.rs:307 impl:Decls@views.rs:692): cpl-check 5 — cpl-check: member.rs:267, name.rs:97, unify.rs:941, unify.rs:976
- `ordered_params` (decl@views.rs:309 impl:Decls@views.rs:695): cpl-check 2 — cpl-check: oblige.rs:662, oblige.rs:683
- `memo_clear` (decl@views.rs:311 impl:Decls@views.rs:698): cpl-check 1 — cpl-check: member.rs:1415
- `ret_hole` (decl@views.rs:313 impl:Decls@views.rs:701): cpl-check 2, cpl-driver 2 — cpl-check: lib.rs:1738, unify.rs:33; cpl-driver: said.rs:38, linked.rs:242
- `refused` (decl@views.rs:315 impl:Decls@views.rs:704): cpl-check 2 — cpl-check: call.rs:563, lib.rs:1744
- `body_rejected` (decl@views.rs:317 impl:Decls@views.rs:707): cpl-check 1 — cpl-check: lib.rs:1744
- `arg_may_be_domain` (decl@views.rs:319 impl:Decls@views.rs:710): cpl-check 1 — cpl-check: oblige.rs:384
- `place_pair` (decl@views.rs:321 impl:Decls@views.rs:713): cpl-check 2 — cpl-check: pair.rs:11, pair.rs:87

#### DomFacts
- `top_dom` (decl@views.rs:327 impl:Decls@views.rs:719): cpl-check 1, cpl-items 1 — cpl-check: domain.rs:155
- `top_dom_name` (decl@views.rs:329 impl:Decls@views.rs:722): cpl-check 1 — cpl-check: lib.rs:1326
- `fresh_dom` (decl@views.rs:331 impl:Decls@views.rs:725): cpl-check 3 — cpl-check: pattern.rs:709, pattern.rs:792, unify.rs:1052
- `seen` (decl@views.rs:333 impl:Decls@views.rs:728): cpl-check 1 — cpl-check: expr.rs:376

#### TopLevel
- `top_values` (decl@views.rs:339 impl:Decls@views.rs:343): cpl-check 1, cpl-driver 1 — cpl-check: lib.rs:1004; cpl-driver: linked/lowered.rs:89

#### ImplChoice
- `impl_for` (decl@views.rs:364): cpl-check 1 — cpl-check: types.rs:148
- `impls_on` (decl@views.rs:366): cpl-check 1 — cpl-check: types.rs:162

#### Bodies
- `item` (decl@views.rs:373): cpl-check 6, cpl-driver 2, cpl-items 1 — cpl-check: answers.rs:123, lib.rs:1340, lib.rs:1748, multitest.rs:38; cpl-driver: consts.rs:173, consts.rs:276
- `source` (decl@views.rs:375): cpl-check 3 — cpl-check: multitest.rs:22, multitest.rs:28, name.rs:204
- `text` (decl@views.rs:377): cpl-check 1 — cpl-check: lib.rs:1504

#### Methods
- `methods_named` (decl@views/methods.rs:10 impl:Decls@views/methods.rs:25): cpl-check 1, cpl-items 1 — cpl-check: lookup.rs:67
- `method_names` (decl@views/methods.rs:13 impl:Decls@views/methods.rs:28): cpl-check 1 — cpl-check: members.rs:141
- `shaped` (decl@views/methods.rs:15 impl:Decls@views/methods.rs:33): cpl-items 1
- `traits_declaring` (decl@views/methods.rs:17 impl:Decls@views/methods.rs:36): cpl-check 4 — cpl-check: member.rs:173, member.rs:392, member.rs:553, missing.rs:45
- `renamed_from` (decl@views/methods.rs:19 impl:Decls@views/methods.rs:39): cpl-check 1 — cpl-check: missing.rs:111
- `trait_fns` (decl@views/methods.rs:21 impl:Decls@views/methods.rs:44): cpl-check 6 — cpl-check: counted.rs:153, domain.rs:531, laws.rs:160, list.rs:29

#### Paths
- `path` (decl@paths.rs:8 impl:Decls@paths.rs:12): cpl-items 1, cpl-driver 1 — cpl-driver: show.rs:18

## Appendix C — the 158 hash-order lines (file:line: text)

```
decls.rs:228:    pub methods: HashMap<Sym, FnId>,
decls.rs:230:    pub consts: HashMap<Sym, ConstId>,
decls.rs:232:    pub shaped: HashMap<Sym, Vec<FnId>>,
decls.rs:258:    pub methods: HashMap<Sym, FnId>,
decls.rs:436:    pub methods: HashMap<Sym, FnId>,
decls.rs:572:    pub fns: HashMap<FnId, Vec<Msg>>,
decls.rs:573:    pub structs: HashMap<StructId, Vec<Msg>>,
decls.rs:574:    pub traits: HashMap<TraitId, Vec<Msg>>,
decls.rs:602:    pub item_fns: HashMap<ItemId, Vec<FnId>>,
decls.rs:617:    pub ambiguous: Vec<HashSet<Sym>>,
decls.rs:625:    pub exports: Vec<Arc<HashMap<Sym, (Named, bool)>>>,
decls.rs:639:    pub struct_sets: Arc<HashMap<StructId, usize>>,
decls.rs:641:    pub struct_defaults: Arc<HashMap<StructId, Vec<Option<Ty>>>>,
decls.rs:644:    pub struct_arity: Arc<HashMap<StructId, Vec<(StructId, usize)>>>,
decls.rs:646:    pub tuples: Arc<HashMap<usize, StructId>>,
decls.rs:648:    pub member_types: Arc<HashMap<Sym, StructId>>,
decls.rs:655:    pub records: Arc<HashMap<Vec<String>, StructId>>,
decls.rs:665:    pub rejected_bodies: std::collections::HashSet<FnId>,
decls.rs:668:    pub refused_fns: std::collections::HashSet<FnId>,
decls.rs:671:    pub methods: HashMap<Sym, Vec<FnId>>,
decls.rs:674:    pub overloads: HashMap<FnId, Vec<FnId>>,
decls.rs:680:    pub top_doms: HashMap<Sym, Ty>,
decls.rs:687:    dom_seen: HashSet<cpl_ty::ty::DomId>,
decls.rs:696:    pub ranges_after: Arc<HashMap<ItemId, Vec<SourceId>>>,
decls.rs:700:    dom_made: HashMap<ItemId, u32>,
decls.rs:712:    pub operator_methods: HashMap<TraitId, Sym>,
decls.rs:717:    pub domain_params: HashMap<FnId, Vec<usize>>,
decls.rs:719:    pub ordered_params: HashMap<FnId, Vec<usize>>,
decls.rs:727:    pub memo_homes: HashMap<Sym, (usize, Sym)>,
decls.rs:729:    pub role_members: HashMap<cpl_syntax::grammar::RoleMember, (Sym, FnId)>,
decls.rs:731:    pub memo_clears: HashMap<FnId, FnId>,
decls.rs:753:    pub top_dom_names: HashMap<cpl_ty::ty::DomId, Sym>,
decls.rs:756:    pub free_forms: HashMap<FnId, (TraitId, Sym)>,
decls.rs:760:    pub unseen_records: HashSet<StructId>,
decls.rs:762:    pub impls_by_trait: HashMap<TraitId, Vec<ImplId>>,
decls.rs:763:    pub impls_by_member: HashMap<Sym, Vec<ImplId>>,
decls.rs:766:    pub impls_by_head: HashMap<StructId, Vec<TraitId>>,
decls.rs:771:    pub core_types: Arc<HashMap<Sym, CoreType>>,
decls.rs:774:    pub impls_ranked: Option<HashMap<TraitId, Vec<ImplId>>>,
decls.rs:791:    fn doms_in(&self, m: ModId) -> HashMap<Sym, Ty> {
decls.rs:794:            false => HashMap::new(),
decls.rs:855:    pub fn domain_getters(&self) -> Arc<HashMap<Sym, FnId>> {
decls.rs:923:    pub fn member(&self, members: &HashMap<Sym, FnId>, name: &str) -> Option<FnId> {
decls.rs:1047:        let mut seen = HashSet::new();
decls.rs:1058:pub type View = HashMap<Sym, Named>;
decls.rs:1070:    own: &'a Layer<HashMap<String, Named>>,
decls.rs:1071:    public: &'a Layer<HashSet<String>>,
decls.rs:1074:    prelude: &'a HashMap<String, String>,
decls.rs:1084:    ambiguous: &mut HashSet<String>,
decls.rs:1085:) -> HashMap<String, Named> {
decls.rs:1097:    mut ambiguous: Option<&mut HashSet<String>>,
decls.rs:1098:) -> HashMap<String, Named> {
decls.rs:1111:    let mut v = HashMap::new();
decls.rs:1127:    let mut imported: HashMap<String, Named> = HashMap::new();
decls.rs:1203:fn export_map(sc: &Scopes, t: usize) -> HashMap<String, (Named, bool)> {
decls.rs:1204:    let mut m: HashMap<String, (Named, bool)> = (sc.own[t].iter())
decls.rs:1227:    let mut seen = HashSet::new();
decls.rs:1366:    let doms: HashMap<Sym, Ty> = d.doms_in(m);
decls.rs:1498:    let mut nth_bound: HashMap<Sym, usize> = HashMap::new();
decls/collect.rs:21:type OwnNames = Layer<HashMap<String, Named>>;
decls/collect.rs:22:type PublicNames = Layer<HashSet<String>>;
decls/collect.rs:42:    writers: HashMap<Vec<String>, Vec<ModId>>,
decls/collect.rs:99:        &HashMap::new(),
decls/collect.rs:114:    prelude: &HashMap<String, String>,
decls/collect.rs:194:    prelude: &HashMap<String, String>,
decls/collect.rs:256:            let std: HashSet<&str> = (b.d.module_names.iter().zip(&b.d.of_std))
decls/collect.rs:320:        let ids: std::collections::HashSet<_> = values.iter().map(|v| v.id).collect();
decls/collect.rs:333:        own.push(HashMap::new());
decls/collect.rs:334:        public.push(HashSet::new());
decls/collect.rs:372:    let mut writers: HashMap<Vec<String>, Vec<ModId>> = HashMap::new();
decls/collect.rs:720:    let mut asking: HashMap<*const Form, Asks> = HashMap::new();
decls/collect.rs:986:    let mut bodies = HashMap::new();
decls/collect.rs:1016:    let dead: HashSet<ImplId> = (d.impls.ids().zip(d.impls.iter()))
decls/collect.rs:1139:        let mut ambiguous = HashSet::new();
decls/collect.rs:1144:        let mut ambiguous: HashSet<Sym> = ambiguous.into_iter().map(|(s, ())| s).collect();
decls/collect.rs:1157:            .resize(d.ambiguous.len().max(mi + 1), HashSet::new());
decls/collect.rs:1179:    let mut by: HashMap<(usize, Sym), Vec<FnId>> = HashMap::new();
decls/collect.rs:1210:fn free_names(d: &Decls, sc: &Scopes, mi: usize, v: &mut View, ambiguous: &mut HashSet<Sym>) {
decls/collect.rs:1228:    let mut traits: HashMap<TraitId, u8> = HashMap::new();
decls/collect.rs:1235:    let mut found: HashMap<Sym, (u8, Vec<FnId>)> = HashMap::new();
decls/collect.rs:1561:    let vars: HashSet<String> = (top.iter())
decls/collect.rs:1629:    homes: &HashMap<Sym, (usize, Sym)>,
decls/collect/merge.rs:33:    let mut seen = HashSet::new();
decls/collect/merge.rs:40:fn joined<K: Eq + Hash + Clone, V: Clone>(parts: &[&HashMap<K, V>]) -> HashMap<K, V> {
decls/collect/merge.rs:41:    let mut out = HashMap::new();
decls/collect/merge.rs:78:    let empty = HashMap::new();
decls/collect/merge.rs:103:    let empty = HashMap::new();
decls/collect/merge.rs:152:    let mut writers: HashMap<Vec<String>, Vec<ModId>> = HashMap::new();
decls/collect/merge.rs:308:        let maps = |get: &dyn Fn(&Decls) -> &HashMap<FnId, Vec<usize>>| {
decls/collect/merge.rs:312:        let mut item_fns: HashMap<ItemId, Vec<FnId>> = HashMap::new();
decls/collect/merge.rs:327:        let mut methods: HashMap<Sym, Vec<FnId>> = HashMap::new();
decls/collect/merge.rs:342:        let mut overloads: HashMap<FnId, Vec<FnId>> = HashMap::new();
decls/collect/merge.rs:357:        let mut dom_made: HashMap<ItemId, u32> = HashMap::new();
decls/collect/merge.rs:512:            impls_by_trait: HashMap::new(),
decls/collect/merge.rs:513:            impls_by_member: HashMap::new(),
decls/collect/merge.rs:514:            impls_by_head: HashMap::new(),
decls/collect/merge.rs:541:            let mut seen = HashSet::new();
decls/domains.rs:120:    bodies: &HashMap<FnId, cpl_syntax::ast::FnBody>,
decls/domains.rs:388:    let mut of_struct: HashMap<StructId, Vec<usize>> = HashMap::new();
decls/impls.rs:61:        let mut sub = HashMap::new();
decls/impls.rs:137:            let had: std::collections::HashSet<_> = self.dom_random.iter().cloned().collect();
decls/impls.rs:303:pub struct ImplMemo(RefCell<HashMap<BestKey, Choices>>);
decls/impls.rs:923:    memo: RefCell<HashMap<(TraitRef, Ty), Option<Chosen>>>,
decls/impls.rs:930:            memo: RefCell::new(HashMap::new()),
decls/impls.rs:1093:fn bind(head: &Ty, t: &Ty, sub: &mut HashMap<usize, Ty>) -> bool {
decls/impls.rs:1131:    bound: HashMap<(bool, usize), (bool, &'a Ty)>,
decls/impls.rs:1318:    role_row(tr, for_, HashMap::new(), at, module)
decls/impls.rs:1324:    methods: HashMap<Sym, FnId>,
decls/layer.rs:11:    changed: HashMap<usize, T>,
decls/layer.rs:19:            changed: HashMap::new(),
decls/layer.rs:77:            changed: HashMap::new(),
decls/layer.rs:110:            changed: HashMap::new(),
decls/layer.rs:129:    ats: Arc<HashMap<ItemId, u32>>,
decls/layer.rs:282:        let mut seen = std::collections::HashSet::new();
decls/layer.rs:284:        let mut ats: HashMap<ItemId, u32> = HashMap::new();
decls/names.rs:53:    own: &mut HashMap<String, Named>,
decls/names.rs:127:    let mut consts = HashMap::new();
decls/names.rs:162:            methods: HashMap::new(),
decls/names.rs:165:            shaped: HashMap::new(),
decls/names.rs:194:    own: &mut HashMap<String, Named>,
decls/names.rs:279:            methods: HashMap::new(),
decls/structs.rs:14:pub(super) fn doms(d: &mut Decls, m: ModId) -> HashMap<Sym, Ty> {
decls/structs.rs:171:    let mut methods = HashMap::new();
decls/structs.rs:313:    let mut methods = HashMap::new();
decls/trait_impl.rs:210:    let mut nth: HashMap<Sym, usize> = HashMap::new();
decls/trait_impl.rs:464:    let mut methods = HashMap::new();
decls/trait_impl.rs:614:    let (mut seen, mut todo) = (HashSet::new(), vec![tr]);
decls/tyconv.rs:18:pub(super) type Axes = HashMap<cpl_diag::Span, Ty>;
decls/tyconv.rs:30:    arity: &HashMap<StructId, Vec<(StructId, usize)>>,
decls/tyconv.rs:41:    records: &HashMap<Vec<String>, StructId>,
decls/tyconv.rs:51:    records: &HashMap<Vec<String>, StructId>,
decls/tyconv.rs:77:    pub own: &'a HashMap<Sym, Ty>,
decls/tyconv.rs:83:    pub fn of(own: &'a HashMap<Sym, Ty>) -> Doms<'a> {
decls/tyconv.rs:125:    pub(super) axes: Option<&'a HashMap<cpl_diag::Span, Ty>>,
decls/tyconv.rs:176:    let none = HashMap::new();
decls/tyconv.rs:368:pub(super) fn core_types(syms: &mut Syms) -> HashMap<Sym, CoreType> {
decls/tyconv.rs:369:    let mut out: HashMap<Sym, CoreType> = (cpl_ty::prim::Prim::ALL.into_iter())
decls/tyconv.rs:1142:    axes: &HashMap<cpl_diag::Span, Ty>,
decls/tyconv/tables.rs:13:    getters: Arc<HashMap<Sym, FnId>>,
decls/tyconv/tables.rs:14:    struct_sets: Arc<HashMap<StructId, usize>>,
decls/tyconv/tables.rs:15:    struct_defaults: Arc<HashMap<StructId, Vec<Option<Ty>>>>,
decls/tyconv/tables.rs:16:    struct_arity: Arc<HashMap<StructId, Vec<(StructId, usize)>>>,
decls/tyconv/tables.rs:17:    tuples: Arc<HashMap<usize, StructId>>,
decls/tyconv/tables.rs:20:    records: Arc<HashMap<Vec<String>, StructId>>,
decls/tyconv/tables.rs:21:    members: Arc<HashMap<Sym, StructId>>,
decls/tyconv/tables.rs:22:    core: Arc<HashMap<Sym, CoreType>>,
modules.rs:45:    starts: Arc<HashMap<ItemId, u32>>,
modules.rs:49:    pub fn new(name: &str, text: Arc<str>, starts: HashMap<ItemId, u32>) -> Text {
modules.rs:120:    let mut at: HashMap<usize, usize> = HashMap::new();
modules.rs:143:    pub prelude: HashMap<String, String>,
modules.rs:151:    pub index: HashMap<String, usize>,
modules.rs:284:    let mut out: HashMap<&str, Vec<(&str, Option<&SourceId>)>> = HashMap::new();
modules.rs:289:    type Out<'a> = HashMap<&'a str, Vec<(&'a str, Option<&'a SourceId>)>>;
modules.rs:293:        state: &mut HashMap<&'a str, u8>,
modules.rs:315:    let mut state: HashMap<&str, u8> = HashMap::new();
sym.rs:11:    texts: Arc<HashMap<Sym, Arc<str>>>,
synth.rs:846:    fn reach(e: &Expr, known: &HashMap<String, (i64, i64)>) -> Option<(i64, i64)> {
synth.rs:862:    let mut known = HashMap::new();
```
