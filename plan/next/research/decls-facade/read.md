# What was read for this plan

At main `c00fe744f3`. "In full" means line by line.

**In full.** `decls.rs`, `decls/collect.rs`, `build.rs`,
`signature.rs`, `modules.rs`, `records.rs`, `sym.rs`,
`value_params.rs`, `tyconv/*`, `scope.rs`; `decls/` `names`,
`structs`, `domains`, `forms/*`, `attr_rules`, `decorated`, `marks`,
`overload`, `bounds`, `rests`, `result`, `rebuilt`,
`collect/merge`, `collect/loaded`; `impls.rs` and `impls/*`,
`trait_impl`, `impl_item`, `impl_index`, `impl_heads`, `inherent`,
`range_impl`; `solve.rs`, `cycles.rs`; `layer.rs` to line 470;
the first 260 lines of `synth.rs`. Driver: `db_items.rs`,
`db_items/read.rs`, `front.rs` (load path), `front/queries.rs`,
`front/std_decls.rs`, `front/std_answers.rs`, `front/std_index.rs`,
`linked.rs`, `reached.rs`, `found.rs`; `cpl-db` core.

**Signatures and doc comments.** The rest of `synth.rs`, `synth/*`,
`laws.rs`, `lit_union.rs`, `ops.rs`, `persist.rs`,
`module_answer.rs`, `read.rs`, `lib_facts.rs`, `sig.rs`,
`collect/{top_values, rules}.rs`, the tail of `collect.rs`,
`views.rs`; driver `front/answers.rs` (query headers and what each
reads), `front/items.rs`, `front/std_artifact.rs`, `std_said.rs`,
`db_items/*` but `read.rs`.

**Not read.** `decls/{members, method_index, decl_tables, inputs,
restate, context, probe, alias_where, fn_ty}.rs`, `views/*`,
`items.rs`, `syntax_ref.rs`, `impl_trace.rs`, `cpl-persist`, and all
tests but the two named in `steps/S0.md`.

The notes of the identity read are `read-identity.md`.
