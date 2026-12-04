# Name facts: where they are recorded, and how they reach the editor

Repo `ryanbai1412/cp-lang` at the local `main` checkout. Research only: no code changed, no design proposed.
Line numbers point at the call or the `fn`. Anything not read directly from code is marked **inference**.

## 0. The recording machinery (`crates/cpl-check/src/resolved.rs`)

| Helper | Line | What it does |
|---|---|---|
| `resolve` | 222 | Pushes `Resolved{item, at, to}` when `recording()` is true |
| `recording` | 230 | `recorded.on && copy == 0 && fields_at.is_none()`: instance copies and field-walk bodies record nothing (§4 of the design) |
| `binds` | 246 | `Binds(VarRef)` at a binder |
| `read_unbound` / `bound_lambda` | 251 / 258 | `Itself` reads of a nested `fn` or lambda before its `let`: the reads are patched to `Var` when the binder lands |
| `binds_domain` | 277 | `BindsDomain{dom,name}` |
| `bind_named` / `let_bind_named` | 286 / 293 | Binder with a name token |
| `resolve_candidates` | 308 | `Candidates(Vec<FnId>)` for an unresolved overload set |
| `resolve_member` | 315 | Records only when `Called.token` is present |
| `unrecorded` | 322 | Runs a closure with recording off |
| `member_hole` | 331 | Zero-width `Error{Member}` after `.`; probes the receiver |
| `check_parts` / `check_refused_table` / `check_refused_args` | 359 / 372 / 391 | Broken-code recovery: re-checks parts of a refused form and keeps their facts (`unsay`, probe.rs:42). `check_refused_args` re-checks only args that have no fact yet |
| `unresolved` | 414 | `Error{wanted}` |
| `resolve_alias` | 419 | `Type(Alias)` |
| `resolve_record_fields` | 425 | `Field` for record labels, **looked up again by text** |
| `resolve_domain` / `resolve_domain_path` | 438 / 445 | `Type(Domain)` along a dotted path |
| `resolve_owned_paths` | 460 | Owner `Var` and `Type(Owned)`; **calls `self.lookup` again** |
| `domain_named_at` / `domain_of_name` / `domain_read` | 481 / 487 / 494 | Domain facts for names read as values or types |
| `resolved_since` | 499 | Zonks `Fn`/`Method` targs, fills member holes (`offer_members`), sorts by (item, span), drops exact duplicates, then `debug_assert` one fact per token (debug builds only) |

Rollback: `probe.rs:19 mark`, `:31 rewind` truncates `recorded.resolved` and `scopes`, `:42 unsay` keeps facts and drops errors.
Facts leave the checker through `names_len`/`names_since` (`lib.rs:1680`, `:1882` for const initialisers) and `resolved_since(0)` for the top level (`lib.rs:1470`).

Built `Resolution` variants: `Binds, BindsDomain, Var, Fn, Method, Const, Field, Param, Variant, Type(Struct|Domain|Alias|Core|Generic|Owned), Candidates, TypeValue, Error{Value|Member}`.

## 1. Recording sites

Lookup kinds used below: **scope** = `lookup` over locals/globals (stmt.rs:129); **module** = `named`/`fn_named` item lookup; **member** = `impls().lookup_member` or member tables; **trait** = bound or trait solve; **pattern**; **domain**; **items-tyconv** = the items type converter's `seen` sink; **syntax** = AST walk only, no lookup.

"Twice?" asks whether this site can record the same token as another site. "Broken?" asks whether broken code can leave the token with no fact.

### 1a. cpl-check (body facts, revision-local IDs)

| Site | Node kinds | Resolution → DeclKey (via `Keys::of`) | Lookup | Twice? | Broken? |
|---|---|---|---|---|---|
| name.rs:51 `name` | NameRef (value) | Var → Local/TopValue/Item(const, memo) | scope | no | — |
| name.rs:66 | bare NameRef = field of `self` | Field → Field | member | no | — |
| name.rs:76 | NameRef | Const → Item | module | no | — |
| name.rs:82, :88 | NameRef (fn value, `todo`) | Fn → Item | module | no | — |
| name.rs:101 | NameRef = value generic | TypeValue → **None** | generics | no | no key: hover only via shown |
| name.rs:109 (`domain_read`) | NameRef = domain | Type(Domain) → Domain/Item | domain | no | — |
| name.rs:112 | NameRef = scoped variant | Variant → Variant | enum scope | no | — |
| name.rs:43/32 `itself`/`ahead` | NameRef of nested fn/lambda read before its binder | Itself, patched to Var by `bound_lambda` | group lookup | no | if the binder never lands, the read stays unpatched (**inference**) |
| name.rs:143 `no_value` | NameRef that names nothing | Error{Value} → None | — | no | records an Error, not a miss |
| name.rs:239, :242 `pattern_variant` | pattern NameRef / path | Variant / Type | pattern | no | — |
| member.rs:272 `bound_static` | `T.m` on a generic | Type(Generic) | trait | yes, with type_base (members.rs:85) if both run on one receiver (**inference**) | — |
| member.rs:490 `named_type_static` | `Type.m` | Type | module | as above | — |
| member.rs:699 `static_call` | `T.f(...)` callee name | Method/Fn | member | no | — |
| member.rs:849 `bound_trait_call` | method via trait bound | Method → Item | trait solve | no | — |
| member.rs:982, :1077 `member` | FieldExpr name | Field/Method/Variant | member | no | :1087 re-checks the receiver unrecorded (because type_base recorded it) |
| member.rs:1334, :1365, :1388 `member_on` | FieldExpr name | Field/Method/Variant | member | no | — |
| member.rs:734 `ctx_read` | `ctx.field` | **records nothing** | context | — | CtxField never comes from check |
| members.rs:85 `type_base` | type name used as a value receiver | Type | module | see member.rs:272 | — |
| members.rs:317 `struct_const` | `S.K` | Const → Item | member | no | — |
| members.rs:347 `member_value` | member read as a value | Field/Method | member | no | — |
| missing.rs:22 `no_member` | FieldExpr with an unknown name | Error{Member} | member offers | no | records Error with offers |
| expr.rs:771 `field_value` → `member_hole` | `x.` with nothing after the dot | Error{Member}, zero width | probe | no | the hole is filled in `resolved_since` |
| expr.rs:765 `record_value` → `resolve_record_fields` | record literal labels | Field | **text re-lookup** | no | label not found → no fact |
| expr.rs:989, :998 `call_value_of` | callee NameRef | Fn/Method/Candidates | module/member | no | — |
| expr.rs:895 `call` → `check_refused_args` | args of a refused call | whatever the arg resolves to | re-check | guarded: only args with no fact | — |
| expr.rs:641 `unbuilt_expr` → `check_parts` | children of unbuilt forms | children's facts | re-check | no | keeps names usable in broken code |
| expr.rs:1600 `compare` | operands of a comparison | operand facts | — | no | — |
| call.rs:99 `convert_ctor` | `T(x)` conversion head | Type | module | no | — |
| call.rs:264 `overload_for` | overloaded callee | Candidates → **first fn's Item only** | overload | no | — |
| call.rs:309 | alias head of a ctor call | Type(Alias) | module | no | — |
| call.rs:382, :401, :409 `call_of` | callee / ctor | Fn/Type/Variant | module | no | — |
| call.rs:999 `args` → formal.rs:122 `resolve_labels` | named-arg label (`by:`) | Param (formal.rs:91, only if label = param name), Field (variants.rs:165) | formals | no | label for a variant/struct field without a matching formal → no fact |
| call.rs:1159, :1362 | args re-checked for jagged/per-call forms | unrecorded | — | — | — |
| call.rs:1416 `punned` | punned arg `by:` | value only (label and value share one token) | scope | no | no separate label fact (design's `also` unbuilt) |
| variants.rs:32 `core_convert` | core conversion head (`Int(x)`) | Type(Core) → Item(core path) | core table | no | — |
| cell.rs:480 `method_on` | method on a cell/ref | Method | member | no | — |
| range.rs:24 `domain_member`, :58 `axis_of`, :144 `domain_fn_of` | domain member / axis / domain fns | Type(Domain)/Method | domain | no | — |
| range.rs:304 `refuse` → `check_refused_table` | refused table body | children's facts | re-check, rollback | no | — |
| pattern.rs:155 `bind_error` | binder in a broken pattern | Binds | pattern | no | binder still gets a fact |
| pattern.rs:422 `refute_name` | refutable NameRef in a pattern | Variant/Const | pattern | no | — |
| pattern.rs:451 `refute_ctor` | ctor pattern head | Variant/Type | pattern | no | — |
| stmt.rs:685 `let_pattern_at`, :799 `let_parts`, :828 `let_bind`, :893/:928 `let_stmt`, :1115/:1126 `let_else`, :1158 `const_stmt` | let/var/const binders | Binds → Local/TopValue | syntax+scope | no | — |
| stmt.rs:1536, :1538 `body_ty_open` | written types in a body (`let x: T`, lambda params) | Type/Field/Const/Top via items `seen` | **items-tyconv** | no | — |
| lambda.rs:314 `lambda_of` | lambda params | Binds | syntax | no | — |
| loops.rs:217 `bind_each`, :339/:345 `for_loop` | `for` binders, domain names | Binds / BindsDomain | syntax/domain | no | — |
| domain.rs:317 `domain_stmt` | body `domain` statement | BindsDomain → Domain | domain | no | — |
| nested.rs:127 `nested_fn` | nested fn name | Binds | syntax | params come from items names.rs (**inference**: check does not record them) | — |
| memo.rs:199 `memo_fn` | memo wrapper binder | Binds → Item (memo) | syntax | no | — |
| shapes.rs:71 `opt_mut_cond` | `if let`-style binder | Binds | pattern | no | — |
| fields.rs:429 `walk_field`, parts.rs:40 `let_read_parts` | field walk / part reads | unrecorded | — | — | by design |

### 1b. cpl-items (syntax and signature facts)

| Site | Node kinds | DeclKey / TypeName | Lookup | Twice? | Broken? |
|---|---|---|---|---|---|
| names.rs:15 `names` | Name of fn/struct/enum/trait/context, generics, variants, fields, ctx fields, struct consts, methods (key includes arity), params | Item, Generic, Variant, Field, CtxField, Param | syntax | merge dedups only identical (at, decl, declares) | **enum variant payload labels** (`Trigger(i: Int)`) are not recorded: the sweep's `Name` misses |
| tyconv/scope.rs:81 `see_value` | type-position NameRef = const/top value | TypeName::Const/Top | items scope | no | — |
| tyconv/scope.rs:94 `see_fields` | record-type labels | TypeName::Field | record order | no | unknown label → no fact |
| tyconv/scope.rs:107, :125 `see` | last segment of a type path | Generic/Alias/Domain/Core/Struct | items scope (`names`, doms, core) | no | `Self` and unknown names → no fact |
| tyconv.rs:547 `conv_targ` | const type argument | Const | items scope | no | — |
| tyconv.rs:639 `conv_path` | `D.m` member struct | Struct | env.member | no | — |
| tyconv.rs:896 `end` | range end naming a top value | Top | env.top_value | no | — |
| `seen` sinks: structs.rs:154, decls.rs:1747, trait_impl.rs:501, inherent.rs:19, scope.rs:162 `see_aliases`; check stmt.rs:1527 | signatures, impl heads, aliases, body types | as above | — | aliases are recorded once at declaration; uses expand unrecorded | — |
| decls/imports.rs:36 `use_names` | `use` path words | UseWord::Root/Module/Named | module | no | — |
| decls/decorated.rs:36 `decorator_names` | decorator words | DecoratorWord::Decorator/Table | decorator table | no | — |
| *(none)* | **refinement arg labels in types** (`Str(len: ..)`), **`with` clause names** (`with io(answers: ..)`) | — | — | — | sweep `Arg`/`NameRef` misses (**inference** from the sweep lines) |

### 1c. cpl-driver/src/index* (converts, synthesizes, annotates)

| Site | What it records | Source |
|---|---|---|
| index.rs:178 `index` | Order: `item_names` → `Top::new` → bodies → `body_domains` → `Keys::new` → `body` per fn → `signature_types` → `body`(top) → `module_offers` → `kinds::facts` → `merge` | — |
| index/items.rs:6 `item_names` | Declaration facts (`declares=true`) from names.rs, shifted to file spans; statement paths; assignment targets (`assigned` :68 walks syntax) | items |
| index.rs:238 `body` | One `Indexed` per checker `Resolved` via `Keys::of` | check |
| index.rs:306 `Keys::new` | Re-scans `Binds` to map VarRef → binder key | check (**re-derive**) |
| index.rs:331 `Keys::of` | The only Resolution → DeclKey map. `Candidates` → first fn. `TypeValue`, `Error` → None. `Const` → Item(`const_path`) | — |
| index/top.rs:113 `Top::new` | Global VarRef → binder item/offset. First `Binds` of a Global wins | check (**re-derive**) |
| index/domains.rs `body_domains` | DeclKey::Domain plus hover for body `BindsDomain`. Skips top-level domains already keyed by path | check |
| index/types.rs `signature_types` | TypeName → `Resolution::written` → `Keys::of`. UseWord → Root/Module/imported (:150). Decorator → Decorator/table struct | items |
| index.rs:573 `var`, :634 `top_domain` | Search `top.locals` / `d.top_doms` again | **re-derive** |
| index.rs:723 `seen_from`, :738 `token_at` | Re-walk syntax for scope start (LetStmt/ForClause) and parent kind (`member` flag) | syntax |
| index/kinds.rs `facts` (:55 `sites`, :87 `written_at`, :105 `items`) | read/write, `item_kind`, std, declaration site (re-reads ItemNames), binding | items + index |
| index/shows.rs | Hover per key; :294 `root`, :308 `decorator` | Decls |
| index.rs:662 `module_offers` | Completion offers recomputed from the `Decls` view, not from checker facts | items (**re-derive**) |
| index.rs:225 `merge` | Sorts, declarations first; drops only identical (at, decl, declares) | — |

## 2. Node kind → sites

| Node kind | Sites | Risk |
|---|---|---|
| NameRef (value) | name.rs:51–112, 143; call.rs:382–409; expr.rs:989/998 | several sites, but exclusive branches of `name` / `call_of` |
| NameRef (type in body) | check `body_ty_open` via items `seen`; members.rs:85; member.rs:272/490; call.rs:99/309; variants.rs:32 | **several**: receiver `T.m` can hit `type_base` and `bound_static`/`named_type_static`; protected by the unrecorded receiver (member.rs:1087) and the `debug_assert` (**inference**: release builds would keep both) |
| NameRef (type in signature) | items tyconv `see*` → types.rs | one, items only |
| FieldExpr name | member.rs:982/1077/1334/1365/1388, members.rs:317/347, missing.rs:22, cell.rs:480, range.rs:24/58/144 | many sites, exclusive outcomes; `ctx_read` (member.rs:734) records nothing |
| `x.` hole | expr.rs:771 | one |
| Name (decl) | items names.rs; check `Binds` sites (stmt, loops, lambda, pattern, memo, nested, shapes, domain) | **two layers**: a nested fn name has check `Binds` (nested.rs:127) and possibly an items Item key; `merge` dedups only identical facts (**inference**) |
| Name (enum variant payload label) | **none** | sweep misses ioi18p4, noi02p1, noip22p2 |
| Arg label (call) | formal.rs:122, variants.rs:165 | one; misses when no formal matches |
| Arg label (refinement type, `with` clause) | **none** | sweep misses atcoder_dp_s, coi06p2, noi22p4 |
| Punned arg | call.rs:1416 value only | label fact (`also`) unbuilt |
| Record literal label | expr.rs:765 | one (text re-lookup) |
| Record type label | scope.rs:94 | one |
| Pattern names | pattern.rs:155/422/451, name.rs:239/242 | exclusive |
| `use` words | imports.rs:36 → types.rs | one |
| Decorator words | decorated.rs:36 → types.rs | one |
| Domain names | domain.rs:317, loops.rs:345, range.rs, `domain_*` helpers, items `see` (Domain) | **two layers**: top-level domains are keyed both by item path and by `BindsDomain`; domains.rs skips them by hand |
| Labels (`'outer`) | **none** (`Resolution::Label` unbuilt; DeclKey::Label never produced) | — |
| Operators | **none** (`Op` unbuilt) | — |
| `impl` head, `mod`, `extern` names | none in names.rs; impl head types via tyconv only | — |

## 3. Planned (resolution.md) but unbuilt, and sweep misses

Planned `Resolution` variants absent from `resolved.rs`: **Op, CtxField, Label, ParamMember, PerField, Module** (body-side), **Domain** (as its own variant; today it is `Type(Domain)`/`BindsDomain`), **`also`** (pun second fact), `Method.via`, `Wanted::Type`/`ArgLabel`.
DeclKey variants never produced by check: **Label**. CtxField and Module/Root come only from items and the driver.
Invariant R1 (one fact per token) is a `debug_assert` (resolved.rs:499). The drop is exact-duplicate only.

Sweep (`CPL_SWEEP_ALL=1`, copied debug test binary of the local `main` checkout): **70 accepted files, 6978 names, highlight 99.7%, hover 99.7%, no broken/overlap failures, test passed.** All 20 misses are both a highlight miss and a hover miss.

| Kind | Count | Lines | Cause |
|---|---|---|---|
| Name | 9 | ioi18p4:23,24 `i`; noi02p1:12 `i j i j`; noip22p2:15 `s s t` | enum variant payload labels; no items site (**inference** from names.rs:48) |
| NameRef | 8 | sdoi17r1p1:20,21,25,38 `Z` | `Z.zero` where `Z` is an alias (`type Z = Mod<..>`) at the top level (**inference**: the alias receiver of a static member gets no Type fact) |
| | | coi06p2:12, noi22p4:13 `io` | `with io(...)` clause: no site |
| | | cco21p5:31 `min` | fn value as a named arg in a top-level ctor call (**inference**: arg re-checked unrecorded) |
| | | ioi18p4:46 `Origin` | bare variant in an `else:` branch inside a top-level `for` (**inference**) |
| Arg | 3 | atcoder_dp_s:11 `len`; coi06p2:12, noi22p4:13 `answers` | labels in refinement type args / `with` args: no site |

## 4. Data path to the editor

check `Resolved` (lib.rs:1680 `names_since`) + items `Named`/`TypeName`/`UseWord`/`DecoratorWord` → driver `index` (index.rs:178) → `Vec<Indexed>` per file (`host::names`, host.rs:226) → `FileApi::names` (workspace.rs:510, cached per FileApi; **a query error becomes an empty index**, :517 `unwrap_or_default`) → features:

| Consumer | Site | Filter / re-derivation |
|---|---|---|
| `name_at` | workspace.rs:423, `touching` :547 | Picks the fact with the max start; drops `decl: None` (TypeValue, Error) |
| `declaration_at` | :505 | = `name_at` |
| `hover` | :442 | Needs `shown`; facts without hover are silent |
| `uses` | :465 | **Current file only**; exact DeclKey match; read/write from `declares`/`written` |
| rename | workspace/rename.rs:49 | Loops files calling `uses`; re-indexes a fork and compares facts one to one |
| highlights | highlight.rs:48, :70–75 | Kind from DeclKey + `item_kind`; drops Label; drops overlapping ranges |
| complete | complete.rs:74, :104/:109, :125, :226 | `touching` on non-declares; member `offered`; callee `item_kind`, else **text match on the module view**; scope binders via `seen_from` + `scopes` |
| signature help | signature.rs:30, :43 | `host::call_at` **re-parses text**; callee by exact span; re-parses the `shown` title (`call_signature`) |

## 5. Layer ownership and repeated lookups

- **check**: every body expression, binder, label arg, record label, member, pattern, body domain and body-written type. Written types are resolved by the items converter called from check.
- **items**: declaration names, signature/impl/alias types, `use`, decorators.
- **driver**: no new lookups against scopes, but it re-derives:
  - binder maps (`Keys::new` :306, `Top::new` top.rs:113)
  - domain keys (domains.rs, `top_domain` :634)
  - locals (`var` :573)
  - scope starts and parent kinds (`seen_from`/`token_at`)
  - write targets (items.rs:68)
  - kinds and sites (kinds.rs)
  - hover (shows.rs)
  - module offers (:662)

Repeated lookups (one layer redoing another's lookup, or a lookup run twice):
1. resolved.rs:425 `resolve_record_fields` looks fields up by text after the record check already did.
2. resolved.rs:460 `resolve_owned_paths` calls `lookup` again.
3. member.rs:1087 re-checks the receiver unrecorded because `type_base` recorded it.
4. expr.rs:895 / resolved.rs:391 re-check refused args; expr.rs:641 and range.rs:304 re-check refused parts and tables.
5. member_hole (resolved.rs:331) probes, then `offer_members` in `resolved_since` runs member lookup again.
6. Top-level domains: items path key vs check `BindsDomain`, reconciled by hand in domains.rs.
7. driver `module_offers` (index.rs:662) rebuilds scope offers from `Decls`, not from checker scopes.
8. api complete.rs:109 falls back to a text match; signature.rs re-parses the call and the shown text.
9. driver `seen_from`/`token_at` re-walk syntax that the checker already walked.
10. Candidates → first fn (index.rs:331) hides the other overloads from `uses`; `overload_group` (:443) re-scans `d.overloads` for display.
