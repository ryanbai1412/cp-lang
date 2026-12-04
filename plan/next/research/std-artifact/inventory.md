# std artifact research: inventory (2026-12-04, at 7a0e72681; research child, unedited)

**Std query inventory for a cold check.** Both programs compute the same std set with the same key counts: `print(1)` and the web default. The web default is `examples[0]`, which is hero `input` (`web/lib/landing.ts:76`, `web/content/landing/hero/input.cp`). Its `runs` status comes from the generated `.gate/status.json`, which I couldn't check here.

Sources: release build; query sets from `cpl-dev perf --by key` (that traces a full build) and from `host::checked` (the LSP/wasm diagnostics path, `crates/cpl-driver/src/host.rs:190-200`). Bytes come from a temporary counting allocator (requested bytes, x86_64), which I removed afterwards; the tree is clean. No commits.

## 1. Std answers computed (identical for print(1) and input.cp)

"solo" = bytes still live with only this table kept (includes syntax it holds alive). "excl" = bytes freed when it is dropped after everything downstream of it.

| query (NAME) | def | Key → Value | keys | self ms (p1/input) | solo MB | excl MB |
|---|---|---|---|---|---|---|
| `std_decls` | std_decls.rs:7 | `()` → `Shared<Prepared>` | 1 | 313 / 318 | 94.5 | 27.8 |
| `parse` (std files) | items.rs:116 | `FileId` → `Option<Parsed{green, diagnostics}>` | 64 | 142 / 101 | 65.3 | 65.3 (2.19M allocations) |
| `std_read` | front.rs:146 | `String` → `StdForms(Arc<ModuleRead>)` | 64 | 49 / 48 | 73.2 | 8.1 |
| `std_parsed` | front.rs:46 | `String` → `StdModule(Arc<Parsed{text,items,unread,inline}>)` | 64 | 41 / 40 | 66.8 | 1.5 |
| `std_records` | std_decls.rs:68 | `String` → `StdWritten(Arc<records::Written>)` | 64 | 38.5 / 37.8 | 0.32 | 0.32 |
| `item` | items.rs:227 | `ItemId` → `Option<Item{green, hash}>` | 2874 | 14.6 / 13.0 | 66.2 | 0.86 |
| `item_nodes` | items.rs:175 | `(FileId, Arc<str>)` → `FileNodes` | 64 | 3.3 / 3.0 | 65.8 | 0.58 |
| `item_at` | items.rs:247 | `ItemId` → `Option<u32>` | 2874 | 3.2 / 3.0 | 0.97 | 0.86 |
| `std_declared` | queries.rs:37 | `()` → `Shared<Decls>` | 1 | 2.9 / 3.0 | 44.2 | 2.0 |
| `std_index` | front.rs:87 | `()` → `StdIndex` | 1 | 1.2 | 0.045 | 0.045 |
| `std_variadics` | std_decls.rs:49 | `String` → `StdFixed(Arc<[(String, Vec<String>)]>)` | 64 | 1.0 | 0.023 | 0.023 |
| `std_imports` | front.rs:162 | `String` → `StdUses(Arc<[(String, SourceId)]>)` | 60 | 0.4 | 0.048 | 0.042 |
| `items` | items.rs:198 | `(FileId, Arc<str>)` → `Vec<ItemId>` | 64 | 0.3 | 0.29 | 0.18 |

Context for the table:
- **Not computed:** `std_components` (std_decls.rs:135) has 0 keys on both paths.
- **Inputs:** std text is 2.59 MB; a cold check grows the heap by 110.5 MB.
- **Program queries holding std data:** `decls` (queries.rs:22) is 44.2 MB solo but 2.0 MB excl, because it shares `Layer` bases with `std_decls`. `load` (front.rs:427) is 66.4 MB solo, because it holds the std `Module`s' ast items and `Text`s.
- **Program-side copies of std fn checks:** these answers are keyed by `(Scope::Program(file), …, FnId)`, so a std snapshot cannot reuse them across programs.

| query | p1 | input.cp |
|---|---|---|
| `body` | 43 | 80 |
| `lowered` | 34 | 68 |
| `lends` | 39 | 64 |
| `requires` | 32 | 49 |
| `uses` | 32 | 49 |
| `expansive` | 31 | 66 |

These together are about 5–10 ms.

## 2. Hazards per Value
Full field trees for 202 types are in `std_value_tree.txt`; transitive flags per top-level field are in `std_field_flags.txt` (both from a rustdoc-JSON walk).

| Value | Arc / identity | HashMap / Set | syntax nodes | ids / usize | spans / offsets | strings |
|---|---|---|---|---|---|---|
| `Prepared` (collect.rs:27) + `Decls` (decls.rs:609) | `Shared` eq is `ptr_eq` OR deep `==` (db.rs:723). `Layer` base `Arc<Vec>` (layer.rs:9) is shared with program `decls`. | Yes, about 45 fields: `item_fns`, `exports`, `methods`, `overloads`, `impls_by_*`, `own`, `public`, `writers`, `Keyed.ats`; `NoMap` (fixed hasher) in `Keyed.pos` and `Interner` (ids.rs:222) | **Yes**: `read`/`records` (`Form`), `Param.default`/`written`, `StructDecl.spelled`/`defaults`/`owned`, `LibConst.ty`/`init`, `AliasDecl.ty`, `top_ranges`, `top_values` | `FnId`/`StructId`/… (`ItemNo`), `Sym`, `ModId(usize)`, `DomId`; usize in `FnDecl.{owner_generics, value_params, bounds, implied, n_sets, lends, aka_args}`, `Ty::{Param, Field, Var, AnyRange}`, `Decls.{struct_sets, tuples, struct_arity, domain_params, ordered_params, memo_homes, fresh_slots, dom_rows_made}`, `Layer.changed` | `SourceId` spans are item-relative; `FnDecl.at`/`made` are u32 positions | `String` names and labels, `Syms` `Arc<str>`, `Vec<String>` record shapes |
| `ModuleRead` (read.rs:13) | inside one `Arc` | `Syms.texts` | **Yes**: `forms` (`Expr`/`Type`/`Stmt`/`Item`/`FnBody`), `unknown` (`Decorator`) | `ItemId`, `Sym`; `TyForm::Param(usize)` | `Form` spans (item-relative, inferred) | yes |
| `StdModule` → `Parsed` (front.rs:35, eq by name + text) | `Arc` | `Text.starts` | **Yes**: `items`, `inline` | `ItemId` | `Text.starts` = file byte offsets; `lines` = line starts | text `Arc<str>`, names |
| `parse` / `item_nodes` / `item` | `GreenNode(Arc)` (cpl-syntax tree.rs:66) | — | **Yes** (own Arc green tree, not the rowan crate) | `FileNodes.index` usize | `item_nodes` `u32` / `item_at` = file byte offset | token text in green |
| `StdIndex` (front.rs:129) | `Arc`s | `BTreeMap` (ordered) | — | `index`, `core`: usize module indices | — | yes |
| `Written` (records.rs:154) | `Arc` | `BTreeSet` | — | — | — | `Vec<String>` |
| `StdUses` / `StdFixed` | `Arc<[..]>` | — | — | `SourceId` | item-relative | yes |
| `load` → `LoadedOnce` (front.rs:441) | **`ptr_eq` only**: recreating it reruns its readers | `prelude`, `index` | **Yes**: `modules` | `index` usize | `poisoned` `SourceId` | `missing: PathBuf` |

None of the 202 types reachable from a std Value contains `RefCell`, `Cell`, `OnceCell`, `Mutex`, `Rc`, `dyn`, a function pointer, or `f32`/`f64`.

`HashMap`/`HashSet` are the std ones with `RandomState` (decls.rs:16), so iteration order varies per process. The `arch.purity` rule forbids depending on that order; I did not audit each use site.

## 3. Ids

| id | how it is made | stable across processes? | native vs wasm32 |
|---|---|---|---|
| `Sym(u64)` | SipHash-2-4 with fixed key over the text (sym.rs:18) | yes | same |
| `ItemNo` (`FnId`, `StructId`, `TraitId`, `ImplId`, `ConstId`, `ContextId`, `AliasId`) | `StableHasher` (FNV-1a + splitmix, salt `StdKeysSalt`, default 0) over `ItemKey{ItemId, at: u32}` (ids.rs:54, 167, 197) | yes; it includes the std path `std/<m>.cp` | same: the hash input has no usize (str bytes + 0xff, u32) |
| `ItemId` | `{module, name: Arc<str>, nth: u32, file: FileId(Arc<str>)}` (ids.rs:16) | yes, by value | same |
| `SourceId` | `ItemId` + `Span{start, end: u32}`, item-relative | yes | same |
| `DomId` | `{item, body, nth: u32}` (cpl-ty ty.rs:94) | yes | same |
| `ModId(usize)` | index into the module order (decls.rs:74) | only if load order is identical | width differs |
| `LocalId`, `Ty::Param(usize)` | positional | — | width differs |
| `item.hash`, `ModuleRead.hash` | `DefaultHasher::new()` = SipHash-1-3 with zero keys (items.rs:235, read.rs:40) | yes for one rustc; not guaranteed across Rust versions | same (inputs have no usize; the `SyntaxText` hash impl is unverified) |
| body copy number `copy_of` | `StableHasher` over `(BodyKey, Option<&[Ty]>)` (cpl-check key.rs:44) | yes | **differs**: slice lengths and `Ty` usize fields hash as 8 bytes vs 4. This is program-side, not a std answer. |

## 4. Compact serialized size (all guesses)

| answer | estimate | basis |
|---|---|---|
| `std_decls` / `Prepared` without its syntax | **2–6 MB** | 27.8 MB excl heap in about 117k allocations, with strings deduplicated via the `Sym` table. The embedded `Expr`/`Type`/`Stmt` must be re-encoded or replaced by `ItemId` + span and reparsed lazily. |
| `std_read` | 1–3 MB | 8.1 MB excl |
| `std_declared` | about 0.3 MB | delta over `std_decls` |
| `std_records` | about 50–100 KB | |
| `std_index`, `std_imports`, `std_variadics` | under 20 KB each | |
| `item_at` + `items` | about 30–60 KB | u32 per item |
| std syntax trees (`parse`, `item_nodes`, `item`) | not worth persisting | 65 MB / 2.19M allocations rebuilt from 2.59 MB of text (about 25×). Ship the text and parse lazily. |

On wasm32 I expect the heap figures to be roughly 0.6× (4-byte pointers and usize); that is also a guess.

## 5. Downstream readers of std answers

| program-side reader | std data it reads |
|---|---|
| `decls` (queries.rs:22) | `std_decls` (layers over `Prepared.d`, `own`, `public`, `read`, `records`) |
| `load` (front.rs:427) | `std_index`, every `std_parsed`, item queries → std `Module`s + `Text`s |
| `body` via `Bodies::item` (check_cx.rs:70) | **std item syntax** (`item`) for each std fn reached; std text (check_cx.rs:75) |
| `growing` / own / lowered (std scope) | `std_declared` (linked.rs:169, 328, 360; lowered.rs:278) |
| hover / complete (`index`, host.rs:242) | `decls`, `body`, `std_index` (kinds.rs:25), std doc comments and heads from std text (shows.rs:129, 287), `names` (items.rs:263; 118 keys on input.cp, mostly std items, inferred) |
| run (`lowered` → link → emit/engine) | program-scope `lowered` of the std fns reached; no extra std queries in the build trace |

Not on the cold path: `StdDocs` (docs.rs:79, host.rs:315) and `std_said` (std_said.rs:108).

**What each feature needs from std:**
- **(a) First diagnostics:** every std answer in table 1, plus std item syntax for std fns reached by bodies, plus std text through `load`.
- **(b) Completion/hover:** (a) plus `names` on std items and std text for doc comments.
- **(c) `cpl run`:** the same std set as (a); only program-scope answers are added (lowered std fns, link).

So std answers are not declarations only: checking reached std fn bodies and hover docs also read std syntax and std text.

**Main design blocker:** `std_decls` keeps the whole std syntax forest alive (94.5 MB solo vs 27.8 MB excl) through ast nodes inside `Form`, `Param`, `StructDecl`, `LibConst` and `AliasDecl`. A persisted `Prepared` needs those replaced by a serializable form or lazy references. The other things to normalise:
- `ModId` and other usize fields must be fixed-width.
- Hash maps must be serialized in sorted order.
- `LoadedOnce`'s pointer identity must be handled.

