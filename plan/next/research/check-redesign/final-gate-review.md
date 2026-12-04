Reviewing check.md/items.md rev 3 + earlier reviews against cpl-check/cpl-items code; will reply with verdict and numbered objections.
----
**(1) Verdict: not ready.** K0, K0.5, K1 (all but its std-firewall gate), I0 and I1 can start today. K2 needs one clarification (#12). I2 and I3 are blocked by #1–#5: one wrong key shared by both docs, an ownership cycle, and a stale interface block in items.md.

**(2) Objections.** Severity, evidence, then the exact text change.

**1. [blocker] The program key is missing from `body`, and nothing implements "std bodies read only std".**
- Evidence: `body(item)` is keyed by item alone (check.md:102-104), but it reads `members(program,…)`, `impls_for(program,…)` and `role(program,…)` (items.md:75-77). items.md:89 asserts "Std bodies read only std's module indexes", but no key expresses it.
- An implementer must guess: key `body` by (program, item), which breaks the std firewall, or invent something else.
- Change, items.md 2a: add `pub fn vis_of(cx, item) -> VisId; // the import closure of the item's library: std's closure for std items, the program for program items`.
- Re-key `members`, `impls_for`, `role` and `lookup_member`/`solve` on `VisId` in place of `ProgramId`.
- check.md §3: "`body(item)` reads `members(vis_of(item), head, name)`, `impls_for(vis_of(item), tr, head)`, `role(vis_of(item), r)`."
- Add: "a generic library body sees program impls only through bounds on its parameters."

**2. [blocker] `signature(item)` reads program-level roles.**
- Evidence: items.md:73 says "+ role/sugar facts". The code reads `d.roles.domain` and `d.sugar.range_literal` (cpl-items decls/domains.rs:7,14). `role` is program-keyed and `signature` has no program.
- Change, items.md:73: "`signature` reads `role(vis_of(item), Domain | RangeLiteral)`, and no other program-level value."

**3. [blocker] `scc_of`/`result_type` are owned by both docs and form a layer cycle.**
- Evidence: items.md:80-81 lists both as items queries, with "edges from resolve". But `resolve` is a check query, and `items::Cx` cannot call it (items.md:105). check.md:104-105 has check's `scc_bodies` produce `result_type`.
- items.md:53 and :81 also disagree on the value type (`TypeId` vs `Ty`).
- Change: move `scc_of` and `result_type` to `check::Cx` (check.md §3) and delete them from items.md 2a.
- items.md invariant 1: "`signature` leaves an omitted result as `Ty::Hole`; a reader of a `-> _` callee asks check's `result_type(scc_of(callee))`."

**4. [blocker] items.md still contains the superseded interface.**
- Evidence:
  - §2 (items.md:49-63) still lists `impls_of`, `lookup_member(&Ty)`, `solve(&Bound)`, `interface_hash` and `Artifact { version: u32, items: ItemTables }`.
  - §3 (:128-129) still flows through `impls_of`.
  - Invariant 1 (:142) still names `interface_hash`.
  - §6 (:188) and §9 (:228) still say 14.5k lines.
  - These contradict 2a, §10 and §11. The items-durability review's #1, #6, #7 and #12 were acknowledged in §11 but never applied.
- Change:
  - Delete :49-63, keeping only `lookup_member(cx, vis, head: Head, name) -> MemberLookup` and `solve(cx, vis, bound, env) -> Solution` as plain functions under 2a.
  - Rewrite §3 to `item_tree → scope → signature_syntax → signature; module_index → members/impls_for`.
  - Invariant 1: "leaves every `signature` unchanged".
  - Change 14.5k to 15.8k in both places.

**5. [high] Who owns a name token in a signature and in a `use` line is undefined across the three docs.**
- Evidence:
  - resolution.md:14-17: items own declaration names and signature type nodes (`ItemNames`).
  - check.md:291: "items' … recording sites go"; `resolve` covers modules, roots and decorators.
  - items.md:72: `signature_syntax` has "names resolved". items.md:99: `use_names` moves to `resolve(item)`.
  - A `use` line has no `ItemId`.
- Change, check.md §6.1: "`resolve(item)` records every name token in the item's text, header included. `signature_syntax` calls the same `resolve_header(scope, syntax)` and records nothing. `use` lines belong to `ItemId::uses(module)`, a per-module item whose `resolve` records their tokens."
- Rewrite resolution.md §1 to match. Also fix the stale parts of resolution.md:
  - :57: `Error { wanted }` becomes `Unresolved { cause: Cause, wanted: Wanted }`.
  - :121: R4's "check.md 4b.2" becomes "check.md 6.3".
  - §3 (:126-133): `Mark`/`rewind` becomes check.md 5.4's undo logs.
  - §4 (:137-141): becomes "a copy's `Sink` has no resolution map".

**6. [high] A punned token cannot be recorded.**
- Evidence: `f(x:)` and `S(x:)` are one node. The label is type-dependent (goes to `Sink`, check.md:283-285), the value is lexical (goes to `NameFacts`). "A node in `NameFacts` cannot be inserted in `Sink`" (:285) makes this either a panic or a lost `also`. The simplicity review's O4 evidence was never answered.
- Bare self fields are in neither list, yet they need `lookup_member` on `self` (cpl-check name.rs:58-75).
- Change, check.md:283-286: add "bare `self` fields" to the `Sink` list. Add: "a punned token's value is in `NameFacts`; its label is written once through `Sink::resolve_also(node, r)`, filling `Resolved::also`, the only second write allowed."

**7. [high] Migration wiring breaks the process rules.**
- `step.open` allows one open step (AGENTS.md rules), but p1.11 "runs beside p1.10" (migration.md:49).
- Neither step is in the Order line (migration.md:30-32).
- "p1.10a–l" names 12 sub-steps for 14 K rows (check.md:301), with no letter mapping.
- p1.9's change column (migration.md:47) says no `Rc`/`RefCell` in layer crates, yet K5, which runs after p1.9, is what removes cpl-check's cells (check.md:319). p1.9 cannot exit.
- Cross-step dependencies are unstated:
  - K7's `resolve` reads `scope` (built in I2/I3).
  - K1's std-firewall gate (check.md:313, :97) cannot pass before I3/I5, since std bodies read the whole `Arc<Decls>` today.
  - K8's gate is already met at I3.
- Change:
  - Make it one step, "p1.10 checker+items", with one interleaved list: K0, K0.5, I0, I1, K1, K2, I2, K3a–c, I3, K4, K5, I4, K6a, K6b, I5, K7, I6, K8, I7, K9.
  - Add it to the Order line after p1.9.
  - Move the std-firewall gate from K1 to I5.
  - In the p1.9 row: "cpl-check excepted; p1.10 K5 closes it".

**8. [high] checks.toml rows are not moved to the steps that build them** (check-durability review #4).
- `recover.stable-before`, `recover.stable-cross-item`, `recover.missing-typed`, `recover.no-internal` and `perf.hostile-growth` still say `step = "p2.2"`. `incr.blank-line-local` and `incr.body-edit-local` still say `p2.1`. Yet K0 and I0 build them (checks.toml ~1436-1538).
- Change: set `step = "p1.10"` on those rows.

**9. [high] Unresolved review item: who implements.** check.md:307 still says "one checker child implements in order". The durability review's O11 asked for "the lead implements" (Ryan's rule against child sessions for migration work).
- Change: "The lead designs and implements every commit in order."

**10. [medium] Unresolved review item: the gate exemption.** editor/testing.md:36 still exempts any diagnostic that "names a word written there" from `recover.cause-local` (product review O6), so the gate cannot see the problem 6.3 fixes.
- Change: delete the exemption. Add: "one diagnostic per unresolved spelling per item (check.md 6.3)".

**11. [medium] No query lists a head's members.**
- `members(vis, head, name)` is exact-name only (items.md:75). Completion at `xs.ma|` and near-name suggestions in the no-member diagnostic both need the full name list.
- Change, items.md 2a: `pub fn member_names(cx, vis, head) -> Arc<[Sym]>; // inherent, headed and unheaded, sorted`.
- Also define `Candidate` and its order: inherent, then headed impls, then unheaded, ordered by item path.

**12. [medium] K2 lands before `Cause` exists, but 4.2 is written with causes.**
- Evidence: check.md:156-166 uses `Error(c)`, `Said` and `Unobserved`, which do not exist until K3a (:315).
- Change, check.md:314 (K2 row): "until K3a, `close` produces cause-less `Error`, the remembered failure is a flag, and K3b fills causes."
- Also state: "`open_holes` maps only `Hole` to a fresh `Var`; a signature's `Error` stays `Error`" (check-correctness review #12, still open).

**13. [medium] A member access on a `Var` receiver is undefined.**
- Evidence: the 4.3 table (:188) says "open / empty", which leaves open whether `var xs = []; xs.ma` reports now, defers, or stays silent.
- Change, add a row: "method/field on `Var`: an obligation that is retried when the variable is bound. If still open at `close`, one E0806 at the receiver ('type not known here'); the member node is `Error(Said(that))`."

**14. [medium] Some scenarios have no owning step.**
- S1 and S15 need the parser's R5 readings.
- S6 needs items' partial signature (type arguments end at the header's newline).
- S19 says "items (I-steps)", but no I row lists it.
- K4 gates only S3, S10, S15 (check.md:318).
- Change: add an I-row "I2b: R5 parser readings and partial signatures; gate S1, S6, S15, S19". S20 goes on K9's gate.

**15. [medium] Per-instance copies duplicate diagnostics until K6b.** resolution.md:20-22 says each per-call copy reports. A wrong-arity call inside a default or an instance gives one diagnostic per copy.
- Change, check.md 5.3: "until K6b, a copy's diagnostics are deduplicated by (node, code) against the generic check's."

**16. [low]** The field table is deferred to I1, with about 14 fields still unplaced (items-correctness review #1). Change, I1 row: "the table is a design-doc edit to this file, reviewed before I3 starts".

**17. [low]** K0 points to "rev 1 section 5" (check.md:311), which exists only in git (990146dd6^ :176-185). Inline its eight lines.

**3. Places an implementer would have to guess, by step**

| Step | Guess |
|---|---|
| K0 | the harness spec (#17); which step a `recover.*` row belongs to (#8) |
| K0.5 | none |
| K1 | the std-firewall gate cannot pass (#7) |
| K2 | `close` output and remembered failure before `Cause` exists (#12); `Var` receiver (#13) |
| I0 | `step` field of the `incr.*` rows (#8) |
| I1 | none, apart from the deferred field table (#16) |
| I2 | `role` key (#1, #2); whether it may be open beside K steps (#7) |
| I3 | program/vis key (#1); `result_type`/`scc_of` owner (#3); which interface block is real (#4); field placement (#16) |

**4. Five hostile edits under the design**

**Unclosed brace mid-fn, e.g. `let v = [1, 2` then the next line:**
- Diagnostics: one, from the parser (layout ends the bracket).
- Facts: inner nodes keep their types. 4.4 publishes `v` as `Error(Parse)`, so later uses are silent, but `v.` completion is empty even though `List<Int>` is known.
- Change: "a statement whose only damage is a `Missing` closing delimiter publishes its inferred type" (4.4).

**Deleted fn a caller still uses:**
- Diagnostics: `scope` reruns and `resolve` reruns for that module and its importers. One diagnostic per spelling per calling item (allowed by recovery R4: a use of a name the edit removed).
- Facts: the call node is `Error(Said)`; uses of `let m = foo(..)` are silent. Hover shows `Unresolved` with near names.
- Gap: arguments of an unresolved callee being checked (S5, recovery's `foo(a| + 1)` gives `Int`) is untested in check.md. Add S5 to K4's gate.

**Half-typed chain `xs.ma`:**
- Diagnostics: no parse damage, so one no-member diagnostic.
- Facts: the node is `Error(Said)`; the chain after it is silent.
- Completion has no source until #11 lands. On a `Var` receiver the behavior is undefined (#13).

**Wrong-arity call in a lambda, `xs.map(x => add(x))`:**
- Diagnostics: one arity error; the call keeps `Int` (4.3 node rule).
- Facts: `map` gives `List<Int>`; later facts are stable.
- Risks: duplicates from copies (#15). A `quiet` probe used to pick an overload must report exactly once; 5.4 implies this but no test pins it. Add an "arity error in a lambda arg of an overloaded callee: one diagnostic" case to K5.

**Impl with a typo'd trait, `impl Ordd for P:`:**
- Diagnostics: items reports "unknown trait" at the impl. Today the impl is dropped entirely (cpl-items decls/trait_impl.rs:271-279).
- Undefined in both docs:
  - Whether the impl's methods exist as members.
  - Whether `sort(ps)` elsewhere reports a far "P: Ord unmet" error: a `Shape` clash, which 4.3 does not drop, so N far diagnostics for one cause.
- Change, items.md 2a: "`module_index` keeps an impl whose trait failed as `Broken { head, methods, cause }`. `members` returns its methods (their signatures, so bodies and calls keep facts). `solve` of any bound on that head with no other proof returns `Fails(AtError(cause))`, which `report` drops. The unknown-trait diagnostic carries near trait names."
- Add an I5 case: one diagnostic, method calls on `P` typed.