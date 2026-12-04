# Library artifacts: a library's answers built once, loaded as verified memos

Status: rev 3.3 (2026-12-04; per-library inputs moved to A3a because `FileId` names no library; A1 landed in d9f2bab1c, explicit export keys and durable
settled cycles from its review), after two rounds of 4 independent reviews (claims vs code,
durability and simplicity, product and proof, adversarial); §15 lists what each changed.
Owners: `cpl-db` (preload API), `cpl-persist` (the codec), `cpl-items` (what is persisted), `cpl-driver`
(export, load), hosts (bytes in and out). Migration steps p1.11 and p1.12 (§12). Serves:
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
   persisted answers read, sorted by (input name, encoded key), the keys of the artifacts they
   depend on). The read set is recorded by the db during export, stored in the artifact and
   re-checked at load. Never a schema hash: a checker fix changes answers without changing a
   type. Library inputs are per library: `LibModules(LibId)`, `LibSource((LibId, path))`,
   `LibSalt(LibId)` replace `StdModules`, std `Source` and `StdKeysSalt`, and today's
   program-keyed `Libraries(root)` only maps a program to its `LibId`s, read by program
   queries only (A0).
5. **Our own codec, no third-party crates:** a new std-only crate `cpl-persist`, below
   `cpl-diag` in `arch.toml` so every crate holding a persisted type can use it. Beside each
   ordinary type definition, `persist!(Signature { params, ret })` generates `Encode`/`Decode`
   over an explicit context; the generated code destructures exhaustively (no `..`), so a field
   added without being listed is a compile error, and definitions stay rustfmt-formatted. serde's derives are stateless, so a string or `Arc` table would
   need thread-local state (forbidden in stage crates by `clippy-stage.toml`) or a hand-written
   seed per type.
6. **One db API, no IO in `cpl-db`:** `Db::preload` inserts verified durable memos inside one
   `Db::write`, against a witness revision, with the recorded read set (§6).
7. **Loud internally, silent to the user.** A missing, stale or corrupt artifact computes
   instead and never yields a diagnostic or panic (one exception: wasm, whose std text ships
   only in the asset, shows `{ wasmError }` when the asset is unreachable, §9); every rejection is a `log` event and a
   counter, and a blocking test proves each shipped artifact loads with zero rejections.
8. **Delivery:** native CLI: an on-disk cache, written off the reply path by one exporter.
   wasm: one asset per deploy holding std text and answers, fetched with `cpl.wasm`;
   `cpl.wasm` stops embedding std text. Tests: every suite's warm std comes from preload.
   No release-embedded artifact.
9. **Accepted red until A4:** `editor.cold-start` and the nightly cold-from-navigation smoke
   budget stay red under a `tests/debt.toml` row expiring at A4. The blocking deploy smoke
   (`smoke.playground`, 2 s from typing) is unchanged until A4 so deploys keep flowing. A3 needs items I6, because before it every program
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
| `lib_modules(lib)` | `LibId` | yes | module list in load order |
| library-scoped `members`/`impls_for`/`role` | library vis | yes | the unions a library's own signatures read |
| item diagnostics | with each answer | yes | a library's errors are part of its artifact |
| `item_syntax`, `parse`, docs | | no | recomputed from shipped text |
| bodies (`body`, `lends`, `lowered`) | | no; A6 | 5 ms native / 16 ms wasm; needs body keys without the program (check.md `vis_of` keys) |

Before A3 starts, the A3 commit's description lists every query `signature` and `module_index`
read transitively, each marked persisted or recomputed with the reason; a recomputed one that a
cold program check demands for every library key fails `libart.zero-library-computes` (§10).

## 4. Library item syntax: one parse path

- `item_syntax(item)` for a library item parses `text[item range]` with a new public
  `cpl_syntax::parse_item(text, start)` that takes the item's own tokens (an indented member
  parses with its impl's indentation passed in). Library files never get a whole-file parse
  after load; workspace files keep the whole-file parse (they need it for item boundaries and
  diagnostics).
- An item's range covers its leading decorators and doc comments; tabs, CRLF and inline `mod`
  indentation are handled by passing the item's start column.
- Proof that the two agree: blocking `syntax.item-parse-equal`: for every item of std, the
  corpus sample, the mutant sample and the prefix family (damaged text, as an edited user
  library would be), the per-item green tree equals the file parse's subtree, offsets included.
- Without an artifact, library files parse twice (whole file for `item_tree`, then per item);
  A3 measures it, and only if it exceeds 10% of cold is a reuse designed.
- Editor reads after load (each with a counter test): hover and definition into std read
  `item_tree` name ranges plus `item_syntax` of that one item; completion after `xs.` reads
  `module_index` members and `signature`s, parsing nothing; docs read item text. Budget:
  hover/definition/completion on std names parse 0 std files and at most 1 item per std item
  touched (`libart.editor-reads`); completion stays under `editor.complete-latency` (60 ms wasm).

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
/// An opaque set of input reads, sorted by (input name, encoded key); lives in `cpl-db`
/// (`Dep` is private).
pub struct Reads(Arc<[Dep]>);
impl Reads {
    pub fn new() -> Reads;
    pub fn input<I: Input>(self, key: I::Key) -> Reads;                  // rebuild a stored set
    pub fn inputs(&self) -> impl Iterator<Item = (&'static str, &dyn Any)>;  // I::NAME, key
}

impl Db {
    /// Demands nothing. For exactly `keys`, in the caller's order, returns each answer, which
    /// must be `Ok`, durable, settled and verified since `durable_changed`, plus the sorted union
    /// of the input reads those answers made, transitively. Errs naming the key otherwise
    /// (not held, stale, not durable: it read a program input, unsettled dep); never skips.
    /// Each library exports its own keys, so read unions stay per library.
    pub fn export<Q: Query>(&self, keys: impl IntoIterator<Item = Q::Key>)
        -> Result<(Vec<(Q::Key, Q::Value)>, Reads), DbError>;
    /// Inside `Db::write`: refuses (inserting nothing) if any input in `reads` is absent or has
    /// changed since revision `at` (`revision: u64`); then stores each answer as `Ok`, `verified = changed = current`, `durable` as
    /// `store` derives it, names and rows registered as `claim` does, `computed` untouched.
    /// Never replaces a held memo.
    pub fn revision(&self) -> u64;
    pub fn preload<Q: Query>(&self, at: u64, answers: Vec<(Q::Key, Q::Value)>,
                             reads: &Reads) -> Result<usize, DbError>;
}
```

- `cpl-db` stays free of the codec (no new crate edge): keys leave `Reads` as `&dyn Any`, and
  the driver's table of library inputs downcasts and encodes them (A3). At load the driver
  decodes the stored keys, rebuilds `Reads` with `Reads::input`, compares each stored value
  with the db's current value by `Eq`, and only then preloads; so the key and the read set
  cannot drift (decision 4).
- Atomicity: the driver decodes every section before the first `preload`, and preloads all
  sections inside one `Db::write`, so a failure leaves nothing half-loaded.
- Sequence: read `at`; compare the stored read values with the db's; decode; `preload(at)`
  inside one `Db::write`. Inputs are set first; preload refuses an absent input rather than
  loading memos the next input write would discard.
- Tests on toy queries: preload then hit with no compute; an input written between witness and
  preload refuses (two threads); preload with an absent input refuses; export refuses a
  non-durable answer and a swept dep; preload then edit recomputes and equals a fresh db; `remove` sweeps; an equal
  recompute cuts off; `fork` keeps preloaded memos; export skips stale and provisional memos;
  export's read set equals the union of recorded deps.
- A lazy `Store` hook is not specified. Trigger to design one: measured decode > 40 ms wasm.

## 7. The codec (A2)

```rust
persist!(Signature { params, ret });          // beside the ordinary definition, in its crate
pub trait Encode { fn encode(&self, cx: &mut EncodeCx); }      // native and test builds only
pub trait Decode: Sized { fn decode(cx: &mut DecodeCx) -> Result<Self, Bad>; }
```

- `persist!` is a `macro_rules!` in `cpl-persist`; the enum form lists every variant with its
  fields and encodes a `u32` index; adding a variant changes `BUILD_ID` anyway.
- Shared nodes: `Arc<str>` and `FileId` encode as indexes into one string table, so sharing
  survives decode. Other `Arc<T>` decode as copies (correct: `Shared` falls back to deep `==`);
  the counter decoded heap vs computed heap (lands in A2) decides whether a per-type table is
  added.
- Determinism: entries sort by their key encoded with shared nodes **inline**; table indexes
  are then numbered in first-use order of that sorted walk.
- `Encode` is gated by `cfg(any(not(target_arch = "wasm32"), cpl_export))`, never a cargo
  feature (features would change `BUILD_ID`); the wasm32 test build sets `cpl_export`, and
  `libart.deterministic` compares payloads, not headers. Shipped `cpl.wasm` has `Decode` only. A2's gate: the decode code's
  `cpl.wasm` gzip delta, recorded against `wasm.size`.
- Hostile bytes: `payload_len` must equal the remaining length and be under 4x the budget;
  every length is checked against remaining bytes before allocating; nesting depth is capped
  (64 per value, same limit native and wasm) by the encoder as well, so a too-deep value fails
  export, never a user's load; decode is total. Trust model: after the magic,
  key and checksum match, structure is still validated, semantic invariants are trusted.
- File: `"CPLA" | key: u64 | lib_text_hash: u64 | payload_len: u64 | payload | checksum: u64`.
  Hashes are `StableHasher` (64-bit; a collision cannot load wrong answers, because the read
  values are compared after decode), no new crate. `cfg(cpl_export)` is declared in
  `[lints.rust] unexpected_cfgs` check-cfg. Sections are named by their `Q::NAME`
  string, matched against the driver's table of persisted queries (one row per query).

## 8. BUILD_ID

One implementation: a leaf crate `cpl-build-id` whose build script walks the dependency
closure of `cpl-driver` live (as `cpl_cases::build_id` does today; `cpl-cases-bin` and `cpl-lsp`
switch to it and the old copy is deleted) and hashes: those crates' sources except `std/` (std
text is an input, not code), `Cargo.lock`, the workspace `[profile.*]` tables, `PROFILE`,
`OPT_LEVEL`, `DEBUG`, `CARGO_ENCODED_RUSTFLAGS`, `rustc -vV`, `rust-toolchain.toml` and
`.cargo/config*`. Answer crates declare no cargo features (an `xtask arch` rule), because a build
script cannot see another crate's features. Only hosts (`cpl-cli`, `cpl-lsp`, `cpl-wasm`,
`cpl-dev`) depend on it and pass it to the driver as data, so an edit rebuilds the leaf and
relinks hosts, never the stages, and no stage reads `env!`. `xtask arch` fails when an answer
crate `include_*`s a file outside the hashed set other than `std/` (`cpl-std` includes
`spec/lib/inventory.md` today). A4 removes `cpl-driver`'s dependency on `cpl-std`: hosts supply
library text.

## 9. Delivery

| host | bytes | written by | on mismatch |
|---|---|---|---|
| `cpl` CLI | `$XDG_CACHE_HOME/cpl/<lib>-<BUILD_ID>-<lib_text_hash>.bin` (computable before opening; the derived key and read values are checked after decode) | the CLI, after printing its result (~1 s once per build; accepted): `export_library(fork)` demands every §3 query for every key, writes a per-process temp file + rename; every IO error ignored; keeps the newest 4 files per library; sweeps `*.tmp` older than an hour; `--no-cache-write` for the gate pool, stress, judge and test harnesses | compute; cache rewritten |
| `cpl lsp` | same cache | writes std's (std is read-only in the editor); never a user library's while it has unsaved edits | compute |
| wasm worker | `std-<key>.bin` beside `cpl.wasm`, produced by `cpl-dev artifact std` in the site build | site build; the host keeps the last 5 deploys' assets so open tabs survive a deploy | text hash matches (embedded in `cpl.wasm` at build): use the text, compute answers; else `{ wasmError }`. Either is a deploy bug that `smoke.playground` fails on |
| tests, case runner | `target/libart/<lib>-<BUILD_ID>-<hash>.bin`, through the same cache code (nextest runs a process per test); never the user's cache dir. The warm db preloads it, then warms reached bodies and `item_syntax`. Suites that edit std or set the salt use a computed warm db; `libart.same-answers` covers the whole per-commit case sample against computed std | test harness | n/a |

- wasm: the bytes come through the worker's existing `wantWasm` ask/answer pair, are kept
  across instance restarts, and the one pump (09b967e00) awaits module and bytes before the
  first `handle`; std is never empty. Run workers get a copy of the bytes per run.
- Deploys keep the last 5 deploys' assets; `libart.old-tab` loads a tab from deploy N after
  deploy N+1, and `libart.ships-loaded` fetches the asset from the preview URL.
- Library edits: `--std dir` and (later) user library files are inputs; an edit makes every
  preloaded memo of that library recompute on next read (all of them read the library's
  inputs, so intermediate cutoff is lost: one full library recompute, ~0.8 s native, then
  normal incrementality). After an edit, that file's `item_tree` needs a whole-file parse, so
  both parse paths are live for it; `syntax.item-parse-equal` covers edited and damaged
  library text. Measured nightly as `libart.first-library-edit`. The LSP still
  refuses std edits (lsp.md); this path serves `--std` and user libraries.

## 10. Checks (rows in `plan/next/checks.toml`)

Prefix `libart.` (`artifact` already names xtask's atomic file write and `signals.artifact`).

| id | step | tier | oracle |
|---|---|---|---|
| `libart.codec-roundtrip` | p1.11 | blocking | every persisted type round-trips; listed fields equal the definition's (compile-time) |
| `libart.corrupt` | p1.11 | blocking | truncated, bit-flipped, wrong-key, huge-length, deep-nesting and empty bytes load nothing, raise nothing |
| `libart.fuzz` | p1.11 | nightly | a seeded mutation loop over valid artifacts, as an ordinary test (stable toolchain, no new crate) |
| `libart.deterministic` | p1.11 | blocking | two native exports with different demand orders and one wasm32 export have identical payloads |
| `libart.load-equals-compute` | p1.12 | blocking | per (query, key), encoded loaded value = encoded fresh compute |
| `libart.program-independent` | p1.12 | blocking | export after checking program P equals the library-only export; P over the corpus sample, mutants and hostile programs (shadowed prelude names, a user impl of a std trait, a user role provider, `use std hiding`) |
| `libart.same-answers` | p1.12 | blocking | verdicts, diagnostics and hover/completion/definition answers (not work counters) equal with and without the artifact over the whole per-commit case sample, `tests/recovery/` goldens, the mutant sample and the prefix family |
| `libart.same-answers.all` | p1.12 | nightly | the same over every case |
| `libart.ships-loaded` | p1.12 | blocking | the preview deploy's asset loads into `cpl-wasm` and the CLI cache into `cpl` with 0 rejections |
| `libart.old-tab` | p1.12 | blocking | a tab opened on deploy N still loads after deploy N+1 |
| `libart.library-edit` | p1.12 | blocking | edit, add and remove a library module: results equal a fresh db; second edit's computes equal a fresh db's |
| `libart.salted` | p1.12 | blocking | export and load under `LibSalt != 0` |
| `libart.user-library` | p1.12 | blocking | a std module copied into a user library found through a real `cp.toml` `[libs]` entry gets an artifact by the same path, same answers |
| `libart.zero-library-computes` | p1.12 | blocking | after load, a cold check of the corpus and damaged samples computes no persisted query for a library key (a per-key compute count from `Db::get`'s trace events; `rows` cannot tell preloaded from computed); `item_syntax` ≤ items reached; in the worker through a non-LSP `lang.stats()` |
| `libart.editor-reads` | p1.12 | blocking | hover, definition and completion on std names parse 0 std files, ≤ 1 item per std item touched |
| `syntax.item-parse-equal` | p1.12 | blocking | §4 |
| `libart.size` | p1.12 | blocking ratchet | answers gzip and text gzip budgeted separately; start at measured + 10% |
| `libart.first-library-edit`, `libart.decode-time`, `smoke.cold-from-navigation` | p1.12 | nightly | wall budgets: first edit ~1 s native; decode < 20 ms native / 40 ms wasm; first diagnostic within 2 s of navigation (red until A4 under a debt row) |

At A4 `smoke.playground`'s clock moves to navigation and its blocking form becomes
`libart.zero-library-computes` in the worker, per testing.md's no-wall-clock rule.

## 11. Requirement map

| requirement | mechanism | proof |
|---|---|---|
| `editor.cold-start` 700 ms, smoke 2 s | no library recompute; ~40 ms program + decode | `libart.zero-library-computes`, nightly smoke |
| broken code never changes answers | library answers read no program input; read set recorded | `libart.program-independent`, `libart.same-answers` on damaged code |
| hover, completion, definition into std | name ranges in `item_tree`; one per-item parse path | §4 counter tests, `syntax.item-parse-equal`, `libart.same-answers` |
| native and wasm agree | identity rules, one byte stream | `libart.deterministic`; `lsp.wasm-agree` compares wasm with the asset against native computing std fresh |
| no privileged stdlib, user libraries equal | per-library everything | `libart.user-library` |
| never an error from a cache, never silently cold | total decode; events and counters | `libart.corrupt`, `libart.ships-loaded` |
| wasm size | text moves to the asset; decoder budgeted | `wasm.size`, `libart.size` |

## 12. Steps

p1.11 (A0-A2) depends on p1.7 and runs as its own lane now. p1.12 (A3-A6) depends on p1.10
(I6) and p1.11, so `step.open` never has two open steps on one chain.

| # | Step | Depends on | Gate |
|---|---|---|---|
| A0 | identity rules §5 (done 10f0d0948); `cpl-build-id` (§8) (done 77dcc1537) | none | pinned hashes native and wasm; status unchanged |
| A1 | `Db::export`/`preload`/`revision`/`Reads` with §6 tests; no codec | none | cpl-db tests |
| A2 | `cpl-persist` and `persist!`, file format, hostile-input handling, on a toy section | A0 | `libart.codec-roundtrip`, `libart.corrupt`, `libart.deterministic` (toy), decoder size delta against `wasm.size` |
| A3a | library-qualified files: `FileId` says which library (or the workspace) a file belongs to, so `item_tree`, `ItemId` and the per-library inputs (`LibModules`, `LibSource`, `LibSalt`) key by library; a user library's `LibId` is its root directory's identity, not its `cp.toml` name (a name is per program). Decided with the pending FileId-kinds API call (api design); renumbers library ItemNos once | items I6 | status unchanged; `libart.salted` |
| A3 | export and load §3 per library; test harness preloads; `parse_item` | A3a, A1, A2 | every p1.12 blocking row except `ships-loaded`/`old-tab` |
| A4 | wasm asset, worker fetch, `cpl.wasm` without std text, `cpl-driver` without `cpl-std`; harnesses take the asset | A3 | `libart.ships-loaded`, `libart.old-tab`, `editor.cold-start`; debt row deleted |
| A5 | CLI and LSP cache; two-writers test | A3 | `libart.ships-loaded` (CLI), `bench.check-cold` second run |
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

- Round 2: `persist!` beside definitions in a new `cpl-persist` (rustfmt; crate rank); per-library
  inputs instead of program-keyed `Libraries`; read set sorted; cache named by values computable
  before opening; `BUILD_ID` inputs a build script can see, one implementation, no features;
  steps split p1.11/p1.12; export refuses non-durable answers and swept deps; preload refuses
  absent inputs; encoder enforces depth; fuzz as a stable test; harness file under `target/`;
  LSP writes std's cache; wasm `{ wasmError }` exception stated; old-tab check; `libart.` prefix;
  blocking smoke unchanged until A4.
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
- core.md:39 `StdSource::Embedded`: wasm stops using it at A4.
- requirements.toml (done in rev 3.1): `editor.cold-start` also cites
  `libart.zero-library-computes`, `lang.user-libraries-equal` cites `libart.user-library`,
  `editor.incomplete-files` cites `libart.same-answers`; `std.firewall` is a check row.
- handbook v2 V2-A14: superseded (done in rev 1).
