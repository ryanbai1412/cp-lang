**(1) Verdict: right direction, but not ready to implement.** Item-grain queries, the signature firewall, content-hashed ids and an artifact keyed by schema hash are all shapes that will last a year. Rev 2 still has four problems that block I3:
- Three interfaces disagree with each other.
- Program-keyed registries and impls defeat the std artifact.
- Keeping the 17 Decls-shaped views leaves two interfaces forever.
- Synthesized items have no ids or owner.

Proposed end state, 9 queries:
- `item_tree(file)`, `scope(module)`, `signature(item)`, `result_type(scc)`
- `module_index(module)`, `members(head, name)`, `impls_for(trait, head)`
- `role(program, role)`, `top(program)`

`lookup_member` and `solve` become pure functions over `items::Cx`. Everything else is deleted, not moved.

**(2) Objections**

1. **HIGH: three interfaces disagree.**
   - Evidence: the items.md §2 code block has `impls_of`, `role`, `interface_hash`, `lookup_member`, `solve`. The §2a table has `item_facts`, `top`, `registry(program, kind)`, `impls(program)`, `impls_named`, `impls_headed`, `marks`. check.md §3 says `body` reads "items' memoized `members(head, name)` and `impls_for(trait, head)` (items.md 2a)", and neither name exists in items.md.
   - Change: replace the §2 block with the 9 queries above as the one complete list. Every row of 2a's Query column must name one of them. check.md §3 stays as is (it already uses `members`/`impls_for`).

2. **HIGH: program-keyed `registry` and `impls` defeat the artifact and the target "std never reruns".**
   - Evidence: `impls(program)` depends on "every impl item's signature", std's included. `registry(program, kind)` likewise. Every program rebuilds std's share of these, and in the editor each open file is a program (`ItemId.file`, ids.rs:16-21).
   - An artifact cannot hold a per-program value, so §10's items section cannot contain impls or registries. Std's impls and marks are then re-derived per program, against §1's last bullet.
   - Change (also answers open question 1): replace the `registries`, `impls and coherence` and `derived indexes` rows with:
     - `module_index(module) -> Arc<ModuleIndex>`: the impls, marks, role claims and overload groups one module declares. For a library it is read verbatim from the artifact.
     - `members(head, name)` and `impls_for(trait, head)`: the union over the program's module indexes, cut off by value.
     - `role(program, r)`: the only program-level resolution (conflict, missing, `hiding`). Coherence diagnostics come from `impls_for`.
   - Delete `registry`, `RegistryKind`, `impls`, `impls_of`, `impls_named`, `impls_headed` and `marks`.

3. **HIGH: keeping the 17 view traits with a `DbItems` implementer.**
   - Evidence:
     - The traits are named after `Decls` fields (`TypeTables`, `RoleRows`, `Marks`, `MarkSearches`, `RoleStructs`, `Shapes`, `Texts`; research §2).
     - They return borrows: `fn f(&self, FnId) -> &FnDecl` (views.rs:209-215), `domain_params -> &[usize]` (305). An adapter over `Arc<Signature>` queries can only hand those out through its own cache with interior mutability. That is a second lock beside cpl-db's (today one `Mutex<State>`, db.rs:254), against p1.9's goals.
     - Four adapters (`Tables`, `Choice`, `Loaded`, `DbBodies`) exist only to imitate those borrowed tables.
     - check.md §3 says `body` reads five things (`resolve`, `signature`, `members`, `impls_for`, `role`), not about 150 methods.
     - db.md §2a already says the layer interface is a `Cx` trait the driver implements with queries. Views plus `DbItems` would be a second, permanent interface.
   - Change: replace §2b with: "`items::Cx` has one method per query in §2; `check::Cx: items::Cx` adds the checker's queries; the driver implements both with `Db::get`. At I3 each view trait becomes an extension trait with a blanket impl (`impl<C: items::Cx + ?Sized> Shapes for C`) returning `Arc`/owned values, so call sites move file by file. I7 deletes them (gate: 0 view traits, 0 adapters). There is no `DbItems` type."

4. **HIGH: synthesized items and generated names have no ids or owner.**
   - Evidence: collect creates items that no source item declares:
     - record structs (`(lo:, hi:)`, records.rs) and tuple structs (`tuples: usize -> StructId`)
     - enums rewritten as structs, and memo fns
     - derived impls (`derive_each`, `laws::derived`, `domain_impls`, `enum_conversions`); a derived impl waits on its fields' impls in rounds (collect step 7)
     - fresh domains named by a program-wide counter: `format!("${}", d.fresh_doms.len())` (domains.rs:104). That name depends on order, which breaks invariant 2 once items are computed independently.
   - Change: add §2c "Synthesized items":
     - Each has an `ItemId` keyed by (origin item, kind, k), or by content (record field list, tuple arity, hashed with `ItemNo::of_key`), so record and tuple structs need no table.
     - Derived impls come from the origin's `signature`. Their bounds are settled lazily in `impls_for` as a fixpoint query (`Query::bottom`, like db.md §5c `grown`).
     - A fresh domain is keyed by (item, slot).
     - Delete rather than move: `records`, `tuples`, `member_types`, `unseen_records`, `seen`, `fresh_doms`, `dom_keys`, `dom_made`, `dom_seen`.

5. **MEDIUM: `item_facts` is misclassified and should not be a query.**
   - Evidence:
     - `domain_params` and `ordered_params` are read only for the fn's own body (`self.b.decl`, oblige.rs:659-683).
     - `ret_holes` and `fresh_slots` come from a written `_` in the result (decls.rs:1685-1688, domains.rs:5-12), so they are signature facts.
     - `place_pairs` comes from overload grouping (overload.rs:203), also signature.
   - Change: delete the row and the query:
     - Compute domain/ordered params inside `body(item)` from the item's own syntax, and put them in `TypedBody` for lower.
     - Move `ret_hole`, `fresh_slots` and `place_pair` into `Signature`.
     - Record shapes follow #4.
   - I4 becomes "collect stops reading bodies". §4a row 2 becomes "that item's `body`; `lends` of that item".

6. **MEDIUM: `interface_hash(module)` duplicates early cutoff.** db.md already cuts off every value by content hash, and readers depend on `signature` and `scope` values, so a module hash is a second, coarser invalidation channel.
   - Change: delete it from §2 and from invariant 1 ("leaves every `signature` unchanged").

7. **MEDIUM: the artifact contradicts §10 and db.md.**
   - Evidence:
     - §2's `pub struct Artifact { pub version: u32, .. }` contradicts §10 ("no hand-written version").
     - `ItemTables` is a second representation of the items, so invariant 6 ends up testing two code paths.
     - `ItemId` contains `file: FileId`, a process-local handle, which db.md forbids in persisted values.
   - Change: `pub struct Artifact { schema: Hash, source: Hash, modules: Vec<ModuleRecord> }`, where a `ModuleRecord` holds the serialized values of `item_tree`, `scope`, `signature` and `module_index`. It is loaded as those same queries' memos at high durability. Library items get a fixed per-library file id (or a `LibId` in place of `file`). Delete `ItemTables`.

8. **MEDIUM: "`syms` stays global" is wrong today; this answers open question 2.**
   - Evidence: `Syms` is a per-`Decls` field (`Arc<HashMap>`, `PartialEq`, `join`; sym.rs:9-35), so it is part of the `Decls` equality check. Since `Sym` is a SipHash of the text (decision 730), the table only maps id to text.
   - Change: "No query value contains a `Syms`. Text lookup is a process-global, insert-only, idempotent map outside the db, sharded by `Sym` bits. Inserting the same text twice gives the same `Sym`, so it stays pure; a collision is the existing assert. Each artifact carries its names." p1.9 needs no more than this, and wasm uses it single-threaded.

9. **MEDIUM: §2a forces moves where it should delete.**
   - Evidence: "every field lands in exactly one row" leaves no option to delete a field.
   - Change: add a row class "deleted, with reason", covering:
     - Diagnostics fields (`errors`, `module_errors`, `item_errors`, `refused`, `misdeclared`, `absent`): each query returns its own diagnostics (db.md §10, "adopt").
     - Fill-order state (`dom_rows_made`, `rejected_bodies`, `refused_fns`).
     - Indexes (`impls_by_*`, `impls_ranked`, `marks_by`, `item_fns`, `top_dom_names`): private to `members`/`impls_for`.
     - `Paths::path` and `key_of`: `ItemId` is already the path.
     - `statements`: the research found no caller.
   - Also move `item_type_names`, `use_names` and `decorator_names` from `signature` to `resolve(item)`. check.md §6 says items' recording sites go, and in `Signature` they would change the signature's value on name-only edits.

10. **MEDIUM: the I3 backing is an interim shape nobody wants.**
    - Evidence: "backed by today's collect per module" does not exist today, because collect starts by cloning std's prepared `Decls` (research §3b step 1).
    - Change: "I3: `signature(item)` and `scope(module)` read their item or module out of today's `decls(root)` and are cut off by value. Bodies read only through `items::Cx`. Gate: a signature edit reruns only its callers." This narrows dependencies right away; I5-I7 then replace the backing.

11. **LOW: `top(program)` is too coarse for CP programs, whose top level is the main code.** Every fn that reads any global reruns on any top-level statement edit.
    - Change: add `top_value(program, Sym)` keyed by name; `top(program)` keeps only the ordered list link needs.

12. **LOW: stale number.** cpl-items is 15,756 lines today (`wc`), not 14.5k. Update §6 and §9.

Commit b148f5819 isn't pushed to any remote branch. I reviewed the working-tree file, which carries the same rev 2 header.