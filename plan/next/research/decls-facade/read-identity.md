# r4: declarations identity research (full reads), 2027-01-01

## decls/rebuilt.rs (292 lines) READ IN FULL
- Answers = { syntax, items: [(ItemId, Arc<Signature>)], modules: [ModuleAnswer], facts: LibFacts }.
  So a persisted library ALREADY is: per-item Signature + per-module ModuleAnswer + one LibFacts blob.
  The new design's per-item/per-module answers exist as persisted data; what is missing is making
  them the primary, queryable form (today they are re-inflated to a Decls).
- Decls::rebuilt: of_answers -> take_tables -> take_signatures -> sort_names -> index_item_fns ->
  find_role_members -> name_top_doms -> index_impls -> (program: drop_unseen_impls) -> rank_impls ->
  MarkIndex::of. Everything after take_signatures is DERIVED INDEX = candidates for keyed index queries.
- LibFacts is the "everything else" blob (~30 fields): names (symbol interning ORDER), of_std, core,
  refused, claims, sugar, roles, record_home, errors, top_doms, top_types, fresh_doms, dom_keys,
  dom_seen, dom_rows_made, dom_random, top_ranges, ranges_after, enum_rows, dom_made, top_values,
  operators, operator_methods, literals, memo_homes, seen, unseen_records, order (row order per table), salt.
  => LibFacts must be split: per-module (top_doms/top_types/top_values/top_ranges...), per-role
  (roles/sugar/claims/literals/operators), per-item (dom_made, fresh_doms, ranges_after) and
  identity bookkeeping (order, salt, names) which should DISAPPEAR under stable ids.
- IDENTITY today: row id = Keyed::push(item, row) with salt; rebuilt checks "item's key IS its id"
  (id derivable from ItemId + ordinal + salt). facts.order gives ROW ORDER per table separately:
  order is not derivable from ids -> order-dependence (first-wins) is persisted state.
- Syms are re-interned from facts.names in order: symbol numbers are library-local and order-dependent;
  a cross-library design needs symbols by text or a per-library table with translation.
- ModuleAnswer fields seen: view, ambiguous, name, within, exports, program, statements, errors,
  overloads, place_pairs.
- FnFacts flags seen: rejected_body, refused, domain_params, ordered_params, coercion, view, from_op,
  ops, pattern, input, tools, index, fresh_slots, ret_hole, memo_clear, free_form, method, errors.
  take_signatures replays them in ROW order into Vec indexes (coercions, view_fns, index_fns...) =
  the "first in row order wins" indexes. Replacement: mark-keyed index query with duplicate error.
- StructFacts: sets, defaults, arity, errors. TraitFacts: absent, errors.
- Signature also: misdeclared, type_names, use_names, decorator_names (editor facts per item).

## decls/collect/merge.rs lines 1-330 READ IN FULL (of 612)
- merge::Cx trait { components, reads, salt, group(c) -> Arc<Prepared> }: driver answers it. Std is built
  per GROUP (StdComponent = SCC of std modules with imports). prepare_group(c): merged(all groups under c)
  as base, then collect::layer with Kind::Std(Derives::Seen(seen)). prepare_by_groups: merged(all) then
  layer with Derives::Rest ("what no group could make alone", std_derived), then by_place_frozen.
  => there is a THIRD pass over all of std for derives no group could make. Design must say where
  cross-group derives live (per-item query keyed by (deriving item, trait)).
- merged(): every field of Prepared and Decls is joined by a hand-chosen rule:
  union (first part's order), union_hashed, joined (first part wins per key), first_named, first(Option),
  "longest wins" (variadics, core_uses, records: max_by_key len!), per-module owner pick (own, public,
  read, rules), sort after union (shapes, rows, forms), writers merged+sorted.
  "longest wins" assumes parts are prefixes of each other = fragile invariant, unchecked.
- merged_sugar / merged_roles: each role = first part that has it (first-wins across groups, no
  duplicate error). ~35 role fields enumerated by hand; adding a role means editing Roles, merged_roles,
  LibFacts, rebuilt. => one keyed query RoleOf(role) -> Option<item> with duplicate = diagnostic.
- merged_claims: tuple/member struct claims, first part wins per member name silently.
- by_place_frozen: re-sorts all tables by place, clears and rebuilds impl indexes, rank_impls, MarkIndex.
  "every order is by place (decision 735)" = the existing determinism rule: order = (module place, position).
  Stable ids + place order are what the new design should keep: ORDER KEY = (library, module place, item ordinal).
- Confirms plan: replace Prepared/merged with per-module + per-item answers; a group is only a
  scheduling unit for cyclic modules, not a data shape.

## decls/collect/merge.rs lines 330-612 READ IN FULL (file done)
- Decls::merged(ds, owner): ~75 fields each with a hand rule. Keyed::merged for the 7 row tables
  (fns, structs, traits, impls, consts, contexts, aliases); all FnId lists re-sorted by fns.row_of
  (row order = place order) after union; per-module fields picked from owner[m]; maps joined first-wins
  (struct_sets/defaults/arity, top_doms, ranges_after, operator_methods, memo_homes, role_members,
  memo_clears, top_dom_names, free_forms, domain_params, ordered_params); dom_made = MAX per item;
  syms JOINED across parts (Syms::join => symbol numbering must already agree or be remapped: read sym.rs);
  module_names taken from part 0 (assumes all parts know all module names); of_std/seen = all true;
  impls indexes rebuilt (index_impls, rank_impls, MarkIndex::of).
- index_impls builds 5 indexes from impl row order: impls_by_trait, impls_by_head (struct -> traits),
  impls_unheaded, impls_by_trait_head ((trait, Option<struct>) -> impls), impls_by_member (name -> impls,
  from impl methods + trait methods). These are pure functions of impl rows => keyed queries:
  ImplsOf(trait, head) and ImplsWithMember(name), ordered by (library, module place, item ordinal).
- CONCLUSION for identity step:
  1. Row tables are already Keyed by (item, ordinal, salt): ids are stable across group builds
     ("each id keeps the number its group gave it"). Good base; what is unstable is ModId (flat usize
     position, module_names from part 0) and Sym (per-Decls interning).
  2. Three separate writers must agree on every Decls field: collect::layer, Decls::merged, Decls::rebuilt
     (+ LibFacts as the persisted mirror). Adding one field = 4 edits. That is the maintenance cost the
     plan removes: per-item Signature + per-module ModuleAnswer become THE data; merged/rebuilt/LibFacts
     and Prepared go away; indexes become queries.
  3. Order: keep decision 735 (by place). Define OrderKey = (LibId, module place, item ordinal) once.
  4. First-wins joins (roles, sugar, claims, top_types, maps) become keyed queries with a duplicate diagnostic.
  5. "Longest wins" fields (variadics, core_uses, records) need reading in collect.rs/loaded.rs to learn
     what they are before designing their replacement. OPEN.
- STILL TO READ for identity: decls/collect/loaded.rs (242), decls/layer.rs (Keyed), sym.rs (Syms::join),
  cpl-persist (cx.rs, file.rs, impls.rs, macros.rs ~1150), driver front/std_*.rs (978), db_items/*.rs.

## decls/collect/loaded.rs (242 lines) READ IN FULL
- A persisted library = LibAnswers { items: [ItemId] sorted, modules: count, syntax, facts: LibFacts,
  layer: LayerFacts } + per-item Signature + per-module ModuleAnswer. Prepared::loaded checks the item
  list and module count, then Prepared::rebuilt = Decls::rebuilt + LayerFacts replay.
- LayerFacts = what a PROGRAM's collection reads of a library beside declarations: per-module own names
  (name -> Named) and public names; record shapes / row bounds / without-forms the library writes
  (sorted string lists); writers (shape -> modules writing it); variadics; core_first (core's first
  ItemId: where generated record items are homed); core_uses (core's use lines = the prelude);
  rule_items per module + their syntax trees stored as text (rule_syntax) and RE-PARSED/re-read on load
  (Reader.item) => rules are the one place a loaded library still carries syntax to be re-read.
- This answers the "longest wins" OPEN: variadics, core_uses, records are LIBRARY-WIDE facts (core's),
  identical in every group that has seen core; "longest" picks the group that has seen it. In the new
  design they are answers of the core MODULE (CoreUses, Variadics) and of a record query; no merge.
- RECORDS: record_forms(core_first, (shapes, rows, forms)) -> Records.made(at, syms): each record shape's
  struct, each row bound's trait, each without-form's trait is a GENERATED ITEM OF CORE "named by its
  content ((lo:, hi:)) so its id is the same whatever else the program writes (items.md 2c)".
  => record identity is ALREADY content-derived and homed at core_first. The cross-item part is only
  the SET of shapes written (shapes/rows/forms unioned over all modules, from a walk of bodies).
  Design consequence: RecordItem(shape) can be a keyed query by content (no set needed to make one);
  the whole-library set is needed only for enumeration (coherence, emission, persist). That removes
  "records declared up front from a walk of every body" as an ordering constraint: demand-driven.
  TO VERIFY in records.rs: that Records.made(shape) does not depend on the other shapes (e.g. numbering).
- retain_claims: a cached library may carry generator roles from modules the program never imported;
  claims/roles are filtered by d.seen(module). => visibility (seen) is applied AFTER load by mutation;
  in the new design role/claim queries take the scope's visible module set as part of the key, or
  roles are per-module answers joined over the imports closure.
- core_facts(core module): first item + use lines (UseForm::read) = the prelude source.

## records.rs::Records::made (lines 718-743) READ; rest of records.rs (767) NOT YET READ
- made(): for each shape -> struct form, each row bound -> trait, each without-form -> trait; item id =
  { name: text of the generated name, nth: 0, ..core_first } . Each is built from its own shape only
  (structs(&shapes), row_traits(&rows), without_traits(&forms) map over lists) => per-shape independent
  AS FAR AS made() SHOWS. Must still read structs()/row_traits()/without_traits() bodies to confirm no
  cross-shape state (e.g. shared type-param numbering, dedupe by name).
- ShapeWriters { by_shape: shape -> std modules writing it }: "a program has a core record's impls only
  when it loads one of them or writes the shape itself (R02.5.2)" => record IMPL visibility depends on
  which modules are loaded: this is the real cross-item part of records (feeds coherence), not identity.

## sym.rs (186 lines) READ IN FULL
- CORRECTION to my rebuilt.rs note: Sym is NOT order-dependent. Sym::of(text) = SipHash-2-4 of the text
  (decision 730); a hash collision is an internal-error assert. Syms is just the Sym -> text table;
  join() is a union. "a_name_has_its_id_whatever_was_interned_before" is a test.
  => Symbols are already globally stable across libraries. Nothing to design; Syms (the text table)
  only needs to be reachable per library/module for printing. Added<'a> already lets an item's
  signature be built without writing the scope's table (items.md 7(n)).
- So the identity picture is:
  STABLE today: Sym (text hash), ItemId (module path/file + name + nth), row ids (Keyed: item + ordinal + salt),
  record items (content-named under core_first).
  UNSTABLE today: ModId (flat usize position in one Decls; module_names from part 0), row ORDER
  (facts.order persisted; by-place after freeze), impl position (ImplIdx::Row), library identity (erased).
  => The identity step is SMALLER than the plan assumed: introduce LibId + stable ModRef
  (library, module path) and an OrderKey; replace ModId positions and ImplIdx::Row. Row ids need the
  salt question answered (what is salt? read layer.rs Keyed) but not a redesign.

## decls/layer.rs lines 1-200 READ IN FULL (of 583)
- Layer<T>: copy-on-write arena: shared segs (std's) + changed map (index -> copy) + added (program's).
  A program's Decls EXTENDS std's without copying and may CHANGE a std row (IndexMut copies it into
  'changed'). This is the mechanism behind "a program impl edits a flag on std's rows" and
  "other items' impl T: blocks write into a struct's method table": mutation of shared rows is a
  supported operation. New design: rows immutable; what is 'changed' today becomes a separate keyed
  answer (e.g. StructMethods(struct) joins the struct's own + impl blocks; ImplReplaced(impl) query).
- Keyed<I,T>: rows: Layer<T>; perm (order without moving rows, from by_place/merged); nos: Layer<u64>
  (each row's number); ids: Interner<ItemKey>; places (module order for by_place); pos (number -> row);
  ats (item -> how many rows so far = next ordinal). "The id finds the row; the order of the rows,
  never the ids', is what a reader walks." => confirms: id = interned ItemKey (item + at ordinal);
  ORDER is separate state (perm/places).
- TO READ: lines 200-583 (Keyed::push/next_id/merged/by_place, salt use).

## decls/layer.rs lines 200-420 READ IN FULL (420-583 = rest of Keyed::merged + tests?, NOT READ)
- Row id = ItemNo::of_key(salt, ItemKey{item, at}) : a HASH of (salt, item id, ordinal-within-item).
  key_id(item, at) computes it without the table ("pushed or not"). salt = "a test's renumbering"
  (Keyed::counted(salt): tests renumber to prove nothing depends on numbers). So row ids are pure
  functions of (ItemId, at): globally stable, library-independent. NO identity redesign needed for rows.
- ats: per item count of rows pushed = next ordinal. ORDER of pushes within one item defines 'at':
  stable as long as one item's builder is deterministic (it is item-local).
- by_place: order rows by place_of(key.item.module) = position of the module NAME in 'places'
  (linear search, assert present), stable within module. So OrderKey today = (module place, build order
  within module). Build order within a module = collector phase order, NOT source order: e.g. all
  structs' synthesized fns vs written fns. => OrderKey for the new design must be defined explicitly
  as (module place, item source ordinal, at) and old==new order compared in items_equal; any
  first-wins consumer may change answer if build order != source order. RISK to gate.
- PartialEq for Keyed ignores numbers ("whatever their numbers") and compares rows + keys in order.
- FINAL identity conclusion: only three things need new identity: LibId (library erased today),
  ModRef (replace positional ModId), ImplRef (replace ImplIdx::Row position). Plus an explicit OrderKey.

## layer.rs 420-470 READ (Keyed::merged tail: ats = max per item, then by_place). 470-583 accessors/tests NOT READ.

## records.rs lines 1-360 READ IN FULL (of 767)
- record_item(home, fields) / record_id(home, salt, fields): a record struct's ItemId and StructId are
  PURE FUNCTIONS of (core_first, field names). "whether a scope has it is whether it declares that struct".
  CONFIRMED: record identity needs no set.
- row_traits(rows), without_traits(forms): each trait built from ONE row / ONE form only (map over list;
  capitals A.. per trait; rows with >26 fields silently filtered!). CONFIRMED per-shape independent.
- written(mods, variadics): ONE walk over every item's syntax descendants INCLUDING BODIES finds:
  shapes (RecordType without rest, RecordExpr without rest, law sample shapes, named args of a call to a
  variadic fn BY CALLEE NAME TEXT), rows (RecordType with bare rest), forms (rest with 'without').
  The variadic case matches callee by bare name text against every variadic fn in scope, pre-resolution
  => over-approximates (any fn with that name), and needs 'variadics' (library-wide list) first.
- derived(forms, shapes): FIXPOINT: forms applied to shapes make new shapes, repeated until none
  (terminates: each round smaller). So the shape SET is closed under the without-forms in scope.
  This is the true cross-item part: form x shape -> impl (line 360: "Per form and record shape it fits,
  its impl"). An impl exists for each (form, fitting shape) pair => impls enumerate the shape set.
- DESIGN for records (replaces "declared up front from a walk of every body"):
  1. RecordStruct(shape), RowTrait(row), WithoutTrait(form): keyed by content, made on demand. No set.
  2. Per-item answer ItemWrites(item) = Written of that item (syntactic walk of its own tree; early
     cut-off by value: a body edit that writes no new shape changes nothing downstream). This IS a
     body read, but of syntax only and cut off by value; it is the one sanctioned "small body fact".
  3. ModuleWrites(module) = union of its items; ScopeShapes(scope) = union over visible modules +
     derived() closure. Needed only by enumerators: impls of row/without traits (coherence index),
     ShapeWriters visibility (R02.5.2), persist.
  4. Row/without impl lookup could instead be STRUCTURAL (answer "does shape S meet row R" by field
     names, no impl rows) which would remove the set entirely. OPEN DESIGN QUESTION: needs reading how
     check/link consume those impl rows (ImplId in dictionaries, link instances). Spike candidate.
  5. Variadic call shapes: after (1) they need no pre-walk: the shape is known when the call is checked.
     The pre-walk exists only because structs must exist before checking. With on-demand RecordStruct
     the 'variadics' library-wide list and the by-name over-approximation go away.
- records.rs 360-717 NOT YET READ (form impls, structs(), derives for records).

## records.rs 360-767 READ IN FULL (file done)
- without_impls(forms, shapes): one impl per (form, fitting shape) pair: CROSS PRODUCT, body =
  SynthBody::Without{added, kept}. domain_impls(positions, shapes): per shape, impl Domain (+ Order) for
  the record of domains, SynthBody::Product{Count,Nth,Ord}; needs Positions (the @role(positions) trait
  and its 3 members found BY THE INTRINSIC IN EACH MEMBER'S BODY). structs(shapes): per shape, >26 fields
  silently dropped (no diagnostic here; check whether one is reported elsewhere).
- Records::past(base, per-module Written): what a layer adds over its base (std): set differences +
  derived() closure over base+new forms. Records::and: join. => the layered (std then program) set
  arithmetic exists only because record rows must be pushed into Decls tables up front.
- All record impls are of the form impl<params> Trait for (shape) generated from the shape alone
  (domain impls) or from (form, shape) (without impls). So impl lookup "ImplsOf(trait, head=record
  struct S)" can GENERATE its answer from S's shape + the forms/positions in scope; no global shape set:
    ImplsOf(Domain|Order, record S)   = domain_impls(positions, [S])            -- needs Positions role only
    ImplsOf(WithoutTrait(form), rec S) = without_impls([form], [S])              -- keyed by (form, S)
    row trait (u:, w:, ..) met by S   = by fields (getter/with members): how it is met today? via
       derive/synth of field getters on each record struct: TO CONFIRM in synth.rs / impls code.
  The remaining need for a SET is only "shapes made by without-forms" (derived()): on demand too,
  since without_shape(form, S) is a pure function: the made shape's struct is RecordStruct(made).
  => RESOLVES the open question in favour of on-demand generation keyed by (trait, record head):
  record impl rows become answers of the impl-index query for a record head. Identity of such an impl
  row: ItemId = record_item(core_first, S) + 'at' ordinal today (impls pushed under the struct's item
  name(fs)); new ImplRef = (record item, trait key) — stable and content-derived.
  RISK: row order / ImplIdx::Row for record impls changes => instance numbering and C++ bytes may move;
  gate with byte-identical digest or accept a one-time reviewed diff.
  RISK: coherence (user impl of a trait for a record shape vs generated) must be defined in the
  per-trait coherence query: generated impl participates as an ordinary candidate.

## driver front/std_decls.rs (192) + front/std_answers.rs (124) READ IN FULL
- Std today: StdCollected() = ONE whole-std collection (prepare_read over all modules). Every "per-item"
  std query is a PROJECTION of it: StdSignature(item) = rows.signature(&whole, item);
  StdModuleAnswer(m) = ModuleAnswer::of(&whole, m); StdLibAnswers = LibAnswers::of(whole);
  StdItemRows = ItemRows::of(whole). Then StdDecls() = Prepared::loaded(lib, items, modules)
  REBUILDS the whole Decls from those projections ("until each is its own query (items.md I7)").
  So: collect whole -> project per item -> rebuild whole. Early cutoff works only because projections
  compare equal; cost of any std edit = full recollect.
- The by-groups path (StdGroupDecls, merge::Cx, prepare_group, prepare_by_groups, Decls::merged ~600
  lines) is #[cfg(test)] ONLY: "Builds read std in one pass now; the tests keep the by-groups path to
  hold the two equal." => merge.rs is test-only production code: DELETE in step 1 (after the new
  per-item path has its own equality test), not migrate. Plan correction: "three construction paths" =
  one real (layer), one test-only (groups/merge), one loader (rebuilt).
- Queries keyed by usize module position: StdModuleAnswer(usize), StdOwnNames(usize), StdGroupDecls(usize)
  => positional ModId leaks into query keys; ModRef fixes.
- StdOwnNames(m): names from the module's forms alone (own_names, Kind::Library) + for core, the made
  record items (MadeRecords(Scope::Std).made(core_first)). Depends on StdLibAnswers (whole std) just to
  learn core + core_first => own-names of ANY module depend on the whole-std collection. Should be
  CoreFirst() tiny query.
- StdVariadics(module name), StdRecords(module name) (per-module Written; depends on ALL modules'
  variadics), StdShapeWriters(), StdComponents() (SCCs over use edges + core edge).
- Mirror list to delete (Std* family seen so far): StdCollected, StdGroupDecls, StdVariadics, StdRecords,
  StdShapeWriters, StdComponents, StdDecls, StdLibAnswers, StdItemRows, StdSignature, StdModuleAnswer,
  StdOwnNames, StdRead, StdParsed, StdImports, StdIndexed, StdKeysSalt(input). Program-side twins to
  find in front/answers.rs + front/items.rs.

## driver front/queries.rs (85) READ IN FULL; front/answers.rs (710) READ BY QUERY HEADERS + deps (bodies not line-read)
- Scope = Program(FileId) | Std. Declared(root) = decls::collect(&StdDecls, load...) whole-program Decls;
  uses db.get_covered::<Loads> with fallback. StdDeclared() = collect over std alone with all modules loaded.
  DeclInputsOf(root) = firewall: what collect reads of the program's modules, cut off by value.
- answers.rs keyed queries (the NEW path, half built): ItemRowsOf(Scope), SignatureOf((Scope, ItemId)),
  ProgramSignatureItems(Scope), RowOwnersOf(Scope), ModuleAnswerOf((Scope, usize)), OwnNamesOf((Scope, usize)),
  MadeRecords(Scope), OwnWritten(FileId), RolesOf(Scope), MarksOf(Scope), MethodsOf(Scope),
  StructClaimsOf(Scope), ScopeOf((Scope, usize)), StructSetsOf((Scope, StructId)),
  StructDefaultsOf((Scope, StructId)), StructHeadOf((Scope, StructId)), Exporters(name).
- Every one has the same shape: match scope { Std => the Std* mirror; Program => std's answer, then fold
  the program's own items (ProgramSignatureItems) on top }. That "std then program" fold is the layered
  model hard-coded into each query: two libraries exactly, std special.
- SignatureOf doc: "A std item's [signature] differs by scope when the program adds rows to it: impls a
  std trait or the core derives for the program's records." => (Scope, ItemId) keying exists BECAUSE
  items are not closed: a program writes rows into std items. Closing items (rows owned by the item
  that writes them; derived/record impls owned by a generated item or the deriving item) lets
  Signature be keyed by ItemId ALONE and shared across every program. This is the central design
  move of the facade plan; ProgramSignatureItems + holds_rows_of exist only to detect the leak.
- SignatureOf for a program item still = rows.signature(whole Decls, item) (via ItemRowsOf(scope) which
  reads Declared): projections of the whole, same as std. Nothing builds a signature from the item alone yet.
- Index queries per Scope (RolesOf, MarksOf, MethodsOf, StructClaimsOf, RowOwnersOf) are WHOLE-SCOPE
  answers: the memory rule (DbItems must not read these directly; wrap in small by-value reads) is the
  workaround. Target: keyed lookups (MarkedFns(mark, head), MethodsNamed(name), RoleOf(role)) over
  per-library indexes joined across the import closure; no whole-scope value handed to a consumer.
- TARGET QUERY SHAPE (draft):
    Sig(ItemRef) -> Signature                       item-local, built from the item's form + keyed lookups
    ModuleNames(ModRef) -> OwnNames                 from forms only (exists: own_names)
    ModuleScope(ModRef) -> scope::Scope             from ModuleNames of visible modules (exists: ScopeOf)
    Visible(ProgramRoot) -> [ModRef]                the load
    index queries keyed by (LibId, key) + a generic join over Visible: RoleOf, MarkedFns, MethodsNamed,
    ImplsOf(trait, head), StructClaim(name)
    RecordStruct(shape) etc. content-keyed.
  'Scope' enum disappears: std is LibId(std); "std alone" = a root whose Visible is all std modules.

## driver front/std_index.rs (181) READ IN FULL; front/items.rs + front/std_artifact.rs READ BY HEADERS
- StdIndex { names (core first, then by name), index name->usize, core: Option<usize>, prelude: name ->
  module, prelude_modules, prelude_module }: computed from use lines + @role(core|prelude) module marks.
  => LibManifest(LibId) in the new design: modules by name, core, prelude. Generic per library.
- items.rs: the item layer is ALREADY generic and keyed well: Source(input), Libraries(input: [libs] of
  cp.toml => libraries beside std EXIST as an input), ModuleFile(root, module), Parse(FileId),
  ItemNodes/Items/Dividers(FileId, module), ItemOf(ItemId), ItemAt, ItemSpans, ItemNames, Resolve(ItemId).
  ItemId = (module path, name, nth of that name) [+ file]. "One file a session reads as two modules is
  two modules' items." => Sig(ItemId) fits straight on top of ItemOf(ItemId).
  Std has a parallel family (StdParsed, StdRead, StdTexted, StdImports) because std text comes from
  the StdModules input, not Source/FileId. Unify: std modules are files of LibId(std).
- std_artifact.rs: "They are std's answers until A3a keys them by library; the file and the load are
  any library's." artifact = header (build id, text hash) + input reads + answers, preloaded in one
  Db::write. StdScoped = whole-scope folds of signatures held in the artifact. A generic library
  artifact is an existing stated intent (A3a) — the plan's "one generic library model" aligns with it.
- cpl-persist (cx/file/impls/macros, ~1150 lines): NOT READ. It is the encoding layer (Encode/Decode,
  persist! macro, file header); the identity design does not depend on its internals. Read before the
  artifact step, not before step 1.
- db_items.rs + db_items/*.rs (~1900): read by signature earlier; READ IN FULL before the facade step.

## SUMMARY: what the identity/facade research settles (for PLAN.md)
1. Stable already: Sym, ItemId, row ids, record item ids. New: LibId, ModRef, ImplRef, OrderKey.
2. Central move: CLOSE ITEMS. A signature is keyed by ItemId alone. Rows a program adds to a std item
   (impls of std traits for program types; core derives/records for program shapes) are owned by the
   item that causes them (the impl item; the deriving struct's item; a content-named record item).
   Then (Scope, ItemId) keys, ProgramSignatureItems, holds_rows_of, Layer 'changed' COW all go.
3. Std = LibId(std), same queries as any library; the Std* mirror family and Scope enum go.
   merge.rs/groups path is test-only and is deleted, not migrated.
4. Indexes = keyed lookups per library joined over the root's visible modules, ordered by OrderKey,
   duplicate = diagnostic. No whole-scope value reaches a consumer.
5. Records = content-keyed on-demand structs/traits/impls; per-item ItemWrites only for enumeration.
6. Persisted form = per-item Signature + per-module answer + LibManifest; LibFacts/LayerFacts dissolve
   into those; rebuilt.rs/loaded.rs go when nothing inflates a Decls.
OPEN (need spike/reading before their step): coherence per trait with generated impls as candidates;
 row-trait satisfaction path (synth.rs); build order vs source order in first-wins consumers;
 db_items full read; cpl-persist read; >26-field record diagnostic.
