# Library artifacts: a library's answers built once, loaded as verified memos

Status: rev 2 (2026-12-04), after 4 independent reviews (claims vs code, durability and
simplicity, product and proof, adversarial); §15 lists what each changed. Owners: `cpl-db`
(preload API), `cpl-base` (the `persist!` codec), `cpl-items` (what is persisted), `cpl-driver`
(export, load), hosts (bytes in and out). Migration step p1.11 (§12). Serves:
`editor.cold-start` (requirements.toml: 700 ms wasm, 200-line file), `smoke.playground` (first
diagnostic within 2 s), `front.check-latency`, items.md §6, db.md §4, `lang.user-libraries-equal`.
Evidence: `../research/std-artifact/inventory.md` (what std computes), `floor.md` (timings,
sizes, codec prototype), `identity.md` (db, ids, versioning, prior art, formats).

## 1. Problem, measured (7a0e72681, single thread)

| | native | wasm (Node) |
|---|---|---|
| cold `print(1)` check | 770-838 ms | 1450-1678 ms (2.0-2.7 s on CI runners) |
| of which std queries | 830 of 837 ms | 1479 of 1524 ms |
| program queries with std already present | **17-20 ms** | **33-44 ms** |

- The std queries are the same for every program: `std_decls` 415/852 ms, std `parse`
  179/269, `std_read` 78/139, `std_parsed` 57/69, `std_records` 57/56, `item*` 31/49
  (native/wasm). Std bodies a program reaches cost 3-11 ms more, on demand.
- Cold keeps 114 MB live (70 MB wasm); 65 MB is std's syntax trees, held by syntax nodes inside
  `Prepared` (`Form`, `Param.default`, `StructDecl.spelled`, `LibConst.init`, `AliasDecl.ty`).
- `cpl.wasm` is 2.98 MB gzip against a 1,875,000 B cap (debt row); std's 64 source files are
  embedded through `include_str!` (`cpl-std/build.rs:25`) and are 594 KB gzip of it.
- web.md W2 (lazy std by reachability) reaches all of std today: the prelude imports 44
  modules. Cutting std to 36 modules took native cold 838 → 264 ms, so laziness is worth 3x,
  but only once prelude names resolve on use (§14).
- Opening the editor text at load already happens (`playground.tsx:74` `checkOnLoad`,
  `intelligence.ts:198-200`, since 3b3036d62); the 2.0-2.7 s was measured with it.

The targets are reachable only if no process recomputes a library: ~40 ms program + decode.

## 2. Decisions

1. **Persist the items layer's per-module answers (items.md 2a), not today's `Prepared`.**
   `Prepared`/`Decls` is the monolith items.md I7 deletes: ~45 hash maps, live syntax nodes,
   a `usize` module index with a `usize::MAX` sentinel, private fields in two crates. Code on it
   would be deleted within the quarter.
2. **Std is a library like any other.** Std's id is `LibId("std")`; a library file is
   `(LibId, path)`; artifacts, keys, read sets and sections are per library, with no std-only
   query or section. A user library gets the same artifact by the same code (§9).
3. **Syntax trees are not persisted.** Decoding trees is only 2x faster than parsing (both
   2.19 M allocations) and costs 859 KB gzip. Library text ships; a library item's syntax is
   always its own per-item parse, artifact or not (§4).
4. **The key is derived, not listed:** key = H(`BUILD_ID`, the values of every input the
   persisted answers read, in read order, the keys of the artifacts they depend on). The read
   set is recorded by the db during export, stored in the artifact and re-checked at load.
   Never a schema hash: a checker fix changes answers without changing a type.
5. **Our own codec, no new crates:** one declarative `persist!` macro in `cpl-base` wraps each
   persisted type's definition and generates `Encode`/`Decode` over an explicit context that
   owns the shared-node table. serde's derives are stateless, so a string or `Arc` table would
   need thread-local state (forbidden in stage crates by `clippy-stage.toml`) or a hand-written
   seed per type.
6. **One db API, no IO in `cpl-db`:** `Db::preload` inserts verified durable memos inside one
   `Db::write`, against a witness revision, with the recorded read set (§6).
7. **Loud internally, silent to the user.** A missing, stale or corrupt artifact computes
   instead and never yields a diagnostic or panic; every rejection is a `log` event and a
   counter, and a blocking test proves each shipped artifact loads with zero rejections.
8. **Delivery:** native CLI: an on-disk cache, written off the reply path by one exporter.
   wasm: one asset per deploy holding std text and answers, fetched with `cpl.wasm`;
   `cpl.wasm` stops embedding std text. Tests: every suite's warm std comes from preload.
   No release-embedded artifact.
9. **Accepted red until A4:** `smoke.playground` and `editor.cold-start` stay red under a
   `tests/debt.toml` row expiring at A4. A3 needs items I6, because before it every program
   query reads `decls(root)`, which rebuilds std whatever is preloaded. Profile wins continue
   meanwhile; they are not this fix.

## 3. What is persisted

Per library. Values are exactly what the query returns; keys are the query keys.

| query (items.md 2a) | key | persisted | note |
|---|---|---|---|
| `item_tree(file)` | library file | yes | item ids, kinds, names, **item and name ranges** (definition targets, hover spans) |
| `scope(module)` | library module | yes | names and imports |
| `signature_syntax(item)` | library item | no | per-item parse, on demand |
| `signature(item)` | library item | yes | the firewall every program body reads |
| `module_index(module)` | library module | yes | members, impls, marks, roles provided, records, variadics, `without` forms: today's `std_records`/`std_variadics` fold in, so no std-only query is persisted |
| `vis_of(item)` | library item | yes | small; makes `role(vis_of(item), r)` lookups hit |
| `modules(lib)` | `LibId` | yes | module list in load order |
| library-scoped `members`/`impls_for`/`role` | library vis | yes | the unions a library's own signatures read |
| item diagnostics | with each answer | yes | a library's errors are part of its artifact |
| `item_syntax`, `parse`, docs | | no | recomputed from shipped text |
| bodies (`body`, `lends`, `lowered`) | | no; A6 | 5 ms native / 16 ms wasm; needs body keys without the program (check.md `vis_of` keys) |

Before A3 starts, the A3 commit's description lists every query `signature` and `module_index`
read transitively, each marked persisted or recomputed with the reason; a recomputed one that a
cold program check demands for every library key fails `load.zero-library-computes` (§10).

## 4. Library item syntax: one parse path

- `item_syntax(item)` for a library item parses `text[item range]` with a new public
  `cpl_syntax::parse_item(text, start)` that takes the item's own tokens (an indented member
  parses with its impl's indentation passed in). Library files never get a whole-file parse
  after load; workspace files keep the whole-file parse (they need it for item boundaries and
  diagnostics).
- Proof that the two agree: blocking `syntax.item-parse-equal`: for every item of std and the
  corpus sample, the per-item green tree equals the file parse's subtree, byte offsets included.
- Editor reads after load (each with a counter test): hover and definition into std read
  `item_tree` name ranges plus `item_syntax` of that one item; completion after `xs.` reads
  `module_index` members and `signature`s, parsing nothing; docs read item text. Budget:
  hover/definition/completion on std names parse 0 std files and at most 1 item per std item
  touched; completion stays under `editor.complete-latency` (60 ms wasm).

## 5. Identity rules (A0; before any byte is written)

- `StableHasher::write_usize`/`write_isize` hash `(n as u64/i64).to_le_bytes()`. Today they
  write native width, so derived `Hash` (enum discriminants go through `write_isize`, slice
  lengths through `write_usize`) and `TopValueId` (`top_values.rs:43-47`) differ on wasm32.
  Test: pinned values for a struct key, an enum key and a `Vec` key, native and in the wasm smoke.
- Every hash stored in a persisted value is a `StableHasher` hash. `DefaultHasher` uses
  (`decls/read.rs:40`, `front/items.rs:234`) move to `StableHasher`; it is width- and
  rustc-independent.
- No hash map in a persisted value, whatever its hasher: `BTreeMap`, a sorted `Vec`, or a type
  whose encoding sorts entries by encoded key. `Interner`s are never persisted; their keys are,
  and numbers are rebuilt with `ItemNo::of_key(salt, key)` on decode, so a written number can
  never collide with a program's at `Interner::merged` (`ids.rs:278`).
- `usize` in a persisted value encodes as a varint `u64`, decoded only if it fits `u32`.
  `ModId(usize)` with `usize::MAX` (`collect.rs:249`) is fixed only if it survives into an
  item-layer value (items.md 2a keys by `ModuleId`).
- No `f32`/`f64` in persisted values (none today; the macro refuses them).
- Pointer-identity `Eq` types (`LoadedOnce`, `Built`, `SyntaxNode`) are never persisted;
  `Shared` falls back to deep `==` and may be.

## 6. cpl-db: preload and export (A1)

```rust
/// An opaque set of input reads, built from inputs only; lives in `cpl-db` (`Dep` is private).
pub struct Reads(Arc<[Dep]>);
impl Reads { pub fn values(&self, db: &Db) -> Vec<(&'static str, Vec<u8>)>; /* via Input::encode */ }

impl Db {
    /// Demands nothing. Returns every answer of `Q` that is `Ok`, not provisional and verified at
    /// the current revision (`verified >= durable_changed`), plus the union of the input reads
    /// those answers made, transitively. Taken under one read lease.
    pub fn export<Q: Query>(&self) -> (Vec<(Q::Key, Q::Value)>, Reads);
    /// Inside `Db::write`: refuses (inserting nothing) unless every input in `reads` is unchanged
    /// since `at`; then stores each answer as `Ok`, `verified = changed = current`, `durable` as
    /// `store` derives it, names and rows registered as `claim` does, `computed` untouched.
    /// Never replaces a held memo.
    pub fn preload<Q: Query>(&self, at: Revision, answers: Vec<(Q::Key, Q::Value)>,
                             reads: &Reads) -> Result<usize, DbError>;
}
```

- Inputs persisted in a read set implement `Input::encode` (key and value bytes) through the
  same codec; the driver turns a stored read set back into `Reads` and compares values, so the
  key and the read set cannot drift (decision 4).
- Atomicity: the driver decodes every section before the first `preload`, and preloads all
  sections inside one `Db::write`, so a failure leaves nothing half-loaded.
- Order: preload after `set_std`/library inputs; preloading first is still sound (the input
  write bumps `durable_changed` and the memo recomputes), and a test proves it.
- Tests on toy queries: preload then hit with no compute; an input written between witness and
  preload refuses; preload then edit recomputes and equals a fresh db; `remove` sweeps; an equal
  recompute cuts off; `fork` keeps preloaded memos; export skips stale and provisional memos;
  export's read set equals the union of recorded deps.
- A lazy `Store` hook is not specified. Trigger to design one: measured decode > 40 ms wasm.

## 7. The codec (A2)

```rust
persist! { pub struct Signature { params: Vec<Param>, ret: Ty, /* ... */ } }   // in its crate
pub trait Encode { fn encode(&self, cx: &mut EncodeCx); }      // native and test builds only
pub trait Decode: Sized { fn decode(cx: &mut DecodeCx) -> Result<Self, Bad>; }
```

- `persist!` (in `cpl-base`, `macro_rules!` as `show.rs`/`log.rs` do) takes the struct or enum
  definition, emits it unchanged plus `Encode`/`Decode`. Enums encode a `u32` variant index;
  adding a variant changes `BUILD_ID` anyway.
- Shared nodes: every `Arc<T>` (`Arc<str>`, `FileId`, `Shared<T>`) encodes as an index into a
  per-artifact table keyed by encoded bytes, so sharing survives decode and heap stays at
  computed size (counter: decoded heap vs computed heap).
- Determinism: entries sort by their key encoded with shared nodes **inline**; table indexes
  are then numbered in first-use order of that sorted walk.
- `Encode` compiles only for native and for the wasm32 test build used by
  `artifact.deterministic`; shipped `cpl.wasm` has `Decode` only. A2's gate: the decode code's
  `cpl.wasm` gzip delta, recorded against `wasm.size`.
- Hostile bytes: `payload_len` must equal the remaining length and be under 4x the budget;
  every length is checked against remaining bytes before allocating; nesting depth is capped
  (64 per value, same limit native and wasm); decode is total. Trust model: after the magic,
  key and checksum match, structure is still validated, semantic invariants are trusted.
- File: `"CPLA" | key: u128 | lib_text_hash: u128 | payload_len: u64 | payload | checksum: u128`.
  Hashes are `StableHasher` (128-bit), no new crate. Sections are named by their `Q::NAME`
  string, matched against the driver's table of persisted queries (one row per query).

## 8. BUILD_ID

A leaf crate `cpl-build-id` with a build script hashing: the sources of every crate that
produces answers (the dependency closure of `cpl-driver`, read from `cargo metadata` once and
checked in as a list that `xtask arch` verifies), `rustc -vV`, `CARGO_CFG_DEBUG_ASSERTIONS`,
overflow-checks, every enabled `CARGO_FEATURE_*` of those crates, `rust-toolchain.toml`, and
`.cargo/config*`. Only hosts (`cpl-cli`, `cpl-lsp`, `cpl-wasm`, `cpl-dev`) depend on it and pass
it to the driver as data, so an edit rebuilds the leaf and relinks hosts, never the stages, and no
stage reads `env!`. `xtask arch` fails when an answer crate `include_*`s a file outside the hashed
set (`cpl-std` includes `spec/lib/inventory.md` today).

## 9. Delivery

| host | bytes | written by | on mismatch |
|---|---|---|---|
| `cpl` CLI | `$XDG_CACHE_HOME/cpl/<lib>-<key>.bin` | the CLI, after printing its result: `export_library(fork)` demands every §3 query for every key of the library, then writes via a per-process temp file + rename; every IO error ignored; keeps the newest 4 files per library | compute; cache rewritten |
| `cpl lsp` | same cache, read only | never writes (an editor may hold unsaved library text) | compute |
| wasm worker | `std-<key>.bin` beside `cpl.wasm`, produced by `cpl-dev artifact std` in the site build | site build; the host keeps the last 5 deploys' assets so open tabs survive a deploy | text hash matches (embedded in `cpl.wasm` at build): use the text, compute answers; else `{ wasmError }`. Either is a deploy bug that `smoke.playground` fails on |
| tests, case runner | one artifact per job, exported once, preloaded into the warm db every suite forks | test harness | n/a |

- wasm: the bytes come through the worker's existing `wantWasm` ask/answer pair, are kept
  across instance restarts, and the one pump (09b967e00) awaits module and bytes before the
  first `handle`; std is never empty. The run worker gets the same bytes.
- Library edits: `--std dir` and (later) user library files are inputs; an edit makes every
  preloaded memo of that library recompute on next read (all of them read the library's
  inputs, so intermediate cutoff is lost: one full library recompute, ~0.8 s native, then
  normal incrementality). Measured nightly as `artifact.first-library-edit`. The LSP still
  refuses std edits (lsp.md); this path serves `--std` and user libraries.

## 10. Checks (rows in `plan/next/checks.toml`, step p1.11)

| id | tier | oracle |
|---|---|---|
| `artifact.load-equals-compute` | blocking | per (query, key), encoded loaded value = encoded fresh compute |
| `artifact.program-independent` | blocking | export from a db that first checked program P equals the library-only export; P over the corpus sample, mutants, and hostile programs (shadowed prelude names, a user impl of a std trait, a user role provider, `use std hiding`) |
| `artifact.same-answers` | blocking (sample), nightly (all) | diagnostics, status rows, and cursor answers (hover, completion, definition) equal with and without the artifact over conformance, `tests/recovery/` goldens, the per-commit mutant sample and the prefix family |
| `artifact.deterministic` | blocking | two native exports and one wasm32 export byte-identical |
| `artifact.ships-loaded` | blocking | the site asset loads into `cpl-wasm` (Node) and the CLI cache file into `cpl` with 0 rejections |
| `artifact.corrupt` | blocking | truncated, bit-flipped, wrong-key, huge-length, deep-nesting and empty bytes load nothing, raise nothing, leave results unchanged |
| `artifact.fuzz` | nightly | decode fuzzed behind a recomputed checksum |
| `artifact.library-edit` | blocking | edit, add and remove a library module: results equal a fresh db; second edit's computes equal a fresh db's |
| `artifact.user-library` | blocking | a std module copied into a user library gets an artifact by the same path, same answers |
| `load.zero-library-computes` | blocking | cold check of the corpus sample and the damaged sample after load: 0 computes of persisted queries for library keys (counted per key, by `rows`), `item_syntax` computes ≤ items reached |
| `syntax.item-parse-equal` | blocking | §4 |
| `artifact.size` | blocking ratchet | answers gzip and text gzip budgeted separately; start at measured + 10% |
| `artifact.first-library-edit`, `artifact.decode-time` | nightly | wall budgets: first edit ~1 s native; decode < 20 ms native / 40 ms wasm |

`smoke.playground` starts its clock at navigation, not after `networkidle`, so it measures what
a user who types at once waits; its wall budget runs nightly, and its blocking form is
`load.zero-library-computes` in the worker (a stats call), per testing.md's no-wall-clock rule.

## 11. Requirement map

| requirement | mechanism | proof |
|---|---|---|
| `editor.cold-start` 700 ms, smoke 2 s | no library recompute; ~40 ms program + decode | `load.zero-library-computes`, nightly smoke |
| broken code never changes answers | library answers read no program input; read set recorded | `artifact.program-independent`, `artifact.same-answers` on damaged code |
| hover, completion, definition into std | name ranges in `item_tree`; one per-item parse path | §4 counter tests, `syntax.item-parse-equal`, `artifact.same-answers` |
| native and wasm agree | identity rules, one byte stream | `artifact.deterministic`, `lsp.wasm-agree` run with the asset |
| no privileged stdlib, user libraries equal | per-library everything | `artifact.user-library` |
| never an error from a cache, never silently cold | total decode; events and counters | `artifact.corrupt`, `artifact.ships-loaded` |
| wasm size | text moves to the asset; decoder budgeted | `wasm.size`, `artifact.size` |

## 12. Steps (migration step p1.11, its own lane)

| # | Step | Depends on | Gate |
|---|---|---|---|
| A0 | identity rules §5 on the types that exist; `cpl-build-id` (§8) | none | pinned hashes native and wasm |
| A1 | `Db::export`/`preload`/`Reads` with §6 tests | none | cpl-db tests |
| A2 | `persist!` codec, file format, hostile-input handling; toy section | A0 | `artifact.corrupt`, `artifact.deterministic` on the toy section, decoder size delta |
| A3 | export and load §3 per library; test harness preloads; `parse_item` | items I6, A1, A2 | all blocking `artifact.*`, `syntax.item-parse-equal`, `load.zero-library-computes` |
| A4 | wasm asset, worker fetch, `cpl.wasm` without std text; harnesses take the asset | A3 | `artifact.ships-loaded`, nightly smoke and `editor.cold-start` green; debt row deleted |
| A5 | CLI cache | A3 | `artifact.ships-loaded` (CLI), `front.check-latency` second run |
| A6 | library bodies, if measured worth it | A3, check.md body keys | per-key counters |

## 13. Interim (until A4)

- Profile wins, each with before/after, measured by the case-runner counters and the nightly
  smoke; they shrink the red, they do not close it.
- Not taken: raising the smoke timeout; wasm `opt-level` changes (size is over cap); lazy std by
  reachability before prelude names resolve on use.

## 14. Alternatives

| Option | Verdict |
|---|---|
| Serialize today's `Prepared` now | rejected: deleted by I7; syntax nodes and hash maps inside |
| Persist syntax trees | rejected: decode only 2x faster than parse, +859 KB gzip |
| serde + postcard | rejected: stateless derives cannot share an `Arc` table without thread-locals; adds the syn stack to every cold build |
| Hand-written encoders | rejected: ~400 types, a second definition of each |
| rkyv | rejected: queries return owned values, so we decode anyway; largest code |
| Lazy std by reachability (W2) | after items I5, complementary: 838 → 264 ms native measured |
| Artifact embedded in `cpl.wasm` | rejected: no cross-compression; over the gzip cap |
| Release-embedded CLI artifact | rejected: a two-stage build no dev or CI path exercises |
| Second std-text-only wasm asset | rejected: a fallback path nothing exercises; one asset with a split header |
| Whole-file parse for library items after load | rejected: re-parses all of std for one hover |
| Per-item parse for workspace files too | not now: they need the whole-file parse for boundaries and diagnostics; `syntax.item-parse-equal` proves agreement |
| Lazy `Store` hook | not until decode > 40 ms wasm is measured |

## 15. What the reviews changed (rev 1 → 2)

- Claims: `Reads` lives in cpl-db; export skips stale memos; preload inside `Db::write`;
  `computed()` counts per name, so counters go per key; `parse_item` is new work; three
  `Arc<str>` per `ItemId`; `&'static str` sections; build id per top crate; size budget split;
  dependency policy; `ModId` only if it survives; all hash maps banned; §16 edits added.
- Durability: own `persist!` codec instead of serde; std as `LibId`; read set derived; one wasm
  asset; no release embed; build id in a leaf crate; cache pruning; accepted red stated.
- Product: harness preloads so every suite runs on the artifact; program-independence property
  test; damaged-code and cursor answers compared; CLI exporter demands every key; LSP keeps
  refusing std edits; name ranges; wasm harnesses take the asset; gates registered; 700 ms;
  `checkOnLoad` already exists; smoke clock from navigation.
- Adversarial: `BUILD_ID` inputs (rustc, profile, features, out-of-crate includes); key derived
  from read values (`StdModules` order); witness revision against TOCTOU; LSP never writes;
  `DefaultHasher` and floats out; `ships-loaded`; hostile lengths and depth; interner numbers
  rebuilt; determinism ordering; cache temp files and pruning; worker fetch and restart.

## 16. Changes to other documents

- db.md §4 and §10 ("likely embed std"), and the "lazily in < 20 ms" line: point here.
- items.md §7a phase 3, §6 "zero std parse" (per key, `item_syntax` excepted), §10: point here.
- web.md "std embedded, never fetched" and requirements.toml `editor.wasm-size` ("std data
  ≤ 700 KB" inside the wasm): rewritten when A4 lands, budgets split into wasm and asset.
- handbook v2 V2-A14: superseded (done in rev 1).
