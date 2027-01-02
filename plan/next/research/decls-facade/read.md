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

## S0 baselines

Taken at `8b19422b7f` on an 8-thread machine with nothing else
running. Timings taken beside another build were two to ten times
higher, so a later comparison must also run alone.

| Measure | Result | How |
|---|---|---|
| Whole tree against `a8236c254a` | 0 differences over 24577 runs of 8192 cases; link time ratio 0.967 | `cargo xtask same-ir a8236c254a` (about 25 minutes; use a prefix for a step) |
| Front end over the cases | p95 115 ms, max 633 ms over 6502 cases; the base gave 151 ms and 1531 ms | `cargo xtask front --record`, row `bench.corpus-front` |
| Cold check of the reference files | bag 1066 ms, noip02p4 737 ms | `cargo xtask work --time --record`, row `bench.check-cold` |
| Exact recheck sets after an edit | 39 tests | `cargo test -p cpl-driver early_cutoff` |
| Ranked impls and coherence diagnostics | std: 105 traits; corpus: 869 programs | `cpl-dev emitted --coherence`, compared by digest, not committed |

These have no bench row yet. They were timed three times with a
throwaway dev-profile program through `cpl_api::dev`, so they are
notes, not a gate. The first step that claims a speedup on one of
them adds its bench row first.

| Measure | Range |
|---|---|
| Cold check of `print(1)` | 652 to 790 ms |
| Cold check of the largest corpus program | 753 to 809 ms |
| Recheck after a one-line edit | 56 to 65 ms |
| Cold check of std | 20.2 to 22.4 s |
| Warm check of std | 87 to 94 ms |
