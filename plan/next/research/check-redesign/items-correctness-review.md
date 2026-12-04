**(1) Verdict: not ready to implement.** The direction is right: stable ids (`ItemNo` and `DomId` are content-hashed, ids.rs:158-170, ty.rs:90-97), so invariant 2 holds. But five things block it:
- Row 2a leaves 24 of the 81 fields unplaced.
- `signature` has a dependency cycle with registries and impls.
- The `members`/`impls_for` queries check.md depends on are missing.
- Keys have no program.
- The I3 gate cannot pass as sequenced.

The line numbers below are items.md at b148f5819 (same as HEAD).

**(2) Objections**

1. **[High] 2a is not exhaustive (items.md:69-76, 78).**
   - "..." hides 24 fields: `program, core, tuples, sugar, errors, rejected_bodies, refused_fns, fresh_doms, dom_keys, dom_seen, dom_random, ranges_after, dom_made, role_members, memo_clears, op_fns, pattern_fns, input_fns, interactor_fns, top_dom_names, seen, unseen_records, impls_unheaded, core_types` (research App. A).
   - Two fields land twice: `records` (:70 "record shapes" and :73) and `roles` (:73 and `role()` at :57).
   - Change: replace every "..." with the full field list.
     - `program, seen, unseen_records` go to the new `modules` row (see 2).
     - `core, core_types, tuples, sugar, role_members, op_fns, pattern_fns, input_fns, interactor_fns` go to registry.
     - `memo_clears, rejected_bodies, refused_fns` go to signature (the research classes them per item).
     - `fresh_doms, dom_keys, top_dom_names, ranges_after` go to top.
     - `dom_random` goes to impls; `impls_unheaded` goes to derived.
     - Delete `errors` (per-query diagnostics, db.md §10) and the scratch fields `dom_seen, dom_made`.
     - Define `role(program, r)` as a projection of `registry(program, Roles)`.
   - Rewrite :78 to: "Every field lands in exactly one row or is named as deleted."

2. **[High] Two queries are missing.**
   - **The module set.** Roles and `member_types` are pruned by reachability (collect.rs:271-281). Program-keyed registries need the import closure.
     - Add: `modules(program) -> Arc<[ModuleId]>`, depending on the imports in `item_tree` and on `ModuleFile`.
   - **Per-item syntax.** Rows 1-2 read "the item's own syntax" and "body syntax", but §2 has only `item_tree(file)`.
     - Add: `item_syntax(item)`, cut off by a hash that ignores trivia (check.md:111-112). Without it, the comment row in 4a fails.

3. **[High] `signature` has undeclared dependencies and a cycle.**
   - `fresh_results` rewrites a fn's `ret` from `roles.domain` and `sugar.range_literal` (domains.rs:5-29).
   - `infer_values` mutates `fns` from `structs` and `impls` (value_params.rs:15-19).
   - Registries and impls read every signature (:73-74), so the dependencies form a cycle.
   - "signatures it names" (:69) also fans out transitively.
   - Scope has the same problem:
     - Memo keys are inserted into views from `memo_homes` (collect.rs:1160-1170).
     - `export_free_forms` reads trait methods.
   - Change:
     - Split `signature` in two. `signature_syntax(item)` reads `item_syntax` and `scope`, and registries and impls read only it. `signature(item)` reads `signature_syntax`, `registry(Roles|Sugar)`, and the `signature_syntax` of the items it names.
     - Add: "A signature reads no other item's final signature, except to expand an alias."
     - Add: "`scope` reads only names, marks and imports from `item_tree`."

4. **[High] Record shapes leak body facts to other items.**
   - Struct shapes written in bodies create `records` and `tuples` entries (research §3b step 4, §6a; names.rs:120).
   - 2a puts the shapes in `item_facts` and `records` in a registry. So adding `(a: 1, b: 2)` in one body changes a program registry that every body reads.
   - `domain_params`/`ordered_params` are read only for the fn being checked (oblige.rs:659, 682: `self.b.decl`), so those are fine.
   - Change:
     - Add `record(fields)`, keyed structurally, with no registry behind it.
     - Invariant 1 lists every channel from a body to another item (`result_type`, record shapes), each with a counter.

5. **[High] `members(head, name)` and `impls_for(trait, head)` are unspecified.**
   - check.md:93 and :104 cite "items.md 2a" for them, but 2a has only `impls_named` and `impls_headed`.
   - `lookup_member(&Ty, ..)` and `solve(&Bound, &BoundEnv)` (:55-56) cannot be memoized by a stable key.
   - Add to §2:
     ```
     pub fn members(cx, program: ProgramId, head: Head, name: Sym) -> Arc<[Candidate]>; // Head = Struct(StructId)|Core(CoreType)|Unheaded; inherent, then impls headed `head`, then unheaded; ordered by item path; reads impls(program), signature of each
     pub fn impls_for(cx, program, tr: TraitId, head: Head) -> Arc<[ImplId]>;          // reads impls_of(program, tr)
     ```
   - Then: "`lookup_member` and `solve` are unmemoized functions over these. The checker passes a head; items never sees a `Var`."

6. **[High] No key carries the program.**
   - Affected: `impls_of(tr)` (:54, :75), `marks(kind)`, `lookup_member`, `solve`.
   - One session can hold two programs (ids.rs:11-14 has a `file` field so two `main`s stay distinct), and their impl sets differ.
   - Change: add `program: ProgramId` to each key.

7. **[High] "std: never" (:124) contradicts per-program roles and registries.**
   - Under invariant 4 (:110-112), a std body that reads `role(program, ..)` depends on the program.
   - `registry(program, kind)` rescans every std signature on each signature edit.
   - Change, which also answers Q1 (:206):
     - Registries are per library: `registry(lib, kind)`, stored in the artifact.
     - `registry(program, kind)` = merged library registries + program items.
     - Std bodies read only std's own registries.
     - `impls(program)` = library impl sets ∪ program impls; coherence and `misdeclared` are checked for program impls only.

8. **[High] The impl set's dependencies are incomplete (:74).**
   - Impls also come from:
     - `derive_each` (collect.rs:455), `laws::derived`, `domain_impls` and `enum_conversions`;
     - domain rows for `top` domains.
   - A derived impl "waits for its fields' types' impls" (collect.rs:860-861), so building the set needs solving over the set itself.
   - Change the row's "Depends on" to: "`signature_syntax` of impls and of derived structs and enums, and `top(program)` domains; derived impls as a monotone fixpoint (`Query::bottom`, db.md 5c); `misdeclared` after the set is built."

9. **[Medium] `result_type(scc: SccId)` (:53) is undefined.**
   - Missing: which graph, who computes it, and whether `SccId` is stable.
   - Add: `scc_of(program, item) -> SccId`, named by the smallest `ItemId` in the SCC. Its edges come from `resolve` of `-> _` items only, and the doc names its owner.

10. **[High] 4a is wrong or incomplete (:119-128).**
    - **Comment.** Target: "`parse` 1; `item_syntax`/`item_tree` rerun and cut off; `spans(item)` for items after the edit; `line_starts`; 0 `signature`/`body`/`lends`/`top`."
    - **Body edit.** Add `resolve`, `uses` and `lowered` of the item. Callers rerun only if `result_type` or a record shape changes. `top` reruns if the edit is a top-level statement.
    - **Signature edit.** Reword to "the bodies that read it or whose `members`/`impls_for` answer changed, plus the readers of any registry whose value changed". Give a number for the research program: `body` 1, std 0.
    - **New rows** (the review asked for impl edits and adding an item; neither has a row):
      - impl added or removed: `impls`, then `impls_of` for that trait only, then the bodies that asked those keys;
      - an item added: `scope` of its module and the modules importing it, `resolve` of their items, 0 bodies whose `resolve` is unchanged;
      - an edit in an imported user module.
    - **Check ids.** `incr.edit-work` duplicates `incr.blank-line-local` and `incr.body-edit-local` in checks.toml (both `built = false`). Use those, add `incr.signature-edit-local`, `incr.impl-edit-local` and `incr.add-item-local`, and register them in checks.toml and suites.toml.

11. **[High] Several 7a gates cannot be met or measured (:165-176).**
    - **I3** says "backed by today's collect per module", but no per-module collect exists. The program collect is one pass over all modules on a clone of std's `Decls` (collect.rs:206-227). While registry and impl views still read the whole `Decls`, every body reruns, so the gate fails.
      - Change: "I3: projection queries over `decls(root)` for every view: signature, scope, each registry kind, impls, members, impls_for. Each is cut off by value; `DbItems` reads only projections. Gate: `incr.signature-edit-local`." I5 then replaces how the projections are computed.
    - **I1.** The research did not confirm the cause of the `lends` reruns (research §6b). Make the step "diagnose with `cargo xtask query FILE lends --deps`, then pin", and cross-reference ownership, which owns `lends`.
    - **I2.** `top_doms` comes after views and roles (research §3b step 6). Its dependencies are top-level syntax (cut off by a trivia-free hash), `scope` and `registry(Roles)`, and its gate should read "`top` reruns 0".
    - **I5.** Add `incr.impl-edit-local` and "first-match sites: 5 to 0" to the gate.
    - **I6.** "0 reaches (arch rule)" names no check. Add `arch.no-decls-reach` to checks.toml (AGENTS.md says every rule names its check).
    - **Unowned work.** Give each of these a step:
      - role `Conflict`/`Missing` (invariant 4) and moving `member.rs`/`oblige.rs` searches here (invariant 5, §9): I5;
      - item errors at declaration (§5) and deleting `StdGroupDecls`: I7.
    - **Artifact.** The artifact, invariant 6 and the 20 ms load budget are in no step, and migration.md:62 places the std artifact in phase 3. Say: "artifact: phase 3, outside 7a."

12. **[Medium] Wrong step reference (:176).** "The checker's K9 ... is I3–I6": check.md's `Decls` step is K8 (check.md:320); K9 is layers. Change it to K8.

13. **[Low] View count (:83).** "The 17 view traits": change to "19 view traits (17 in views.rs, plus `Methods` and `Paths`)" (research §0).

14. **[Low] `interface_hash` (:58, :106) has no reader** now that dependencies are per item. Either name the reader (library dependents across artifacts) or delete it.

15. **[Low] Global interner (:76).** `syms` has 26 write sites. Add: "a `Sym` is content-addressed and never depends on intern order; the table is a cache, not query state; a collision is a CompilerBug."