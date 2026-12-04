# std artifact research: identity (2026-12-04, at 7a0e72681; research child, unedited)

Persisted std research (HEAD 7a0e72681). I committed nothing. "Guess" marks anything I did not check.

Two things to settle first:
- **The docs disagree.** handbook/design/v2/11-amendments.md:25 (V2-A14) says "No persisted std yet… waits until `cpl run` cold start is measured too slow". 02-identity-and-queries.md:85-88 and db.md:101-102 describe persisting it. Cold `print(1)` is 0.74 s against a 150 ms target (plan/next/design/cli.md:85), which looks like that measurement, but A14 needs amending.
- **Don't key on schema alone.** db.md:101-102 says to key the artifact "not by compiler build, so a compiler change that leaves the schema alone reuses it". That is unsound: a checker fix changes std's answers without changing any type, and the stale answers would load as verified. Key on the compiler build (§3).

## 1. cpl-db
**How it works today**
- **Memo** = {value, deps, verified, changed, durable, provisional} (crates/cpl-db/src/db.rs:75). `State` has `revision` and one `durable_changed` counter (db.rs:92-95). Memo tables are keyed by `TypeId` (process-local).
- **Fast path** (db.rs:454-457): a memo that is durable, not provisional and has `verified >= durable_changed` gets `verified = rev` with no dependency walk.
- **Otherwise** `still_fresh` (db.rs:566-573) checks every dep's `changed <= verified`. A query dep fetches the query, which may recompute it (dep.rs:48-51). An input dep reads the input memo's `changed`, or the removal revision (dep.rs:69-72).
- **Early cutoff** (db.rs:514): when the old value `==` the new one, the old `changed` is kept.
- **Durability** is derived, not set: durable = not provisional and every dep durable (db.rs:549-551). An absent input key counts as durable (dep.rs:95-97).
- **Inputs**: `set_as` does nothing for an equal value. Otherwise it bumps the revision, and bumps `durable_changed` if the new or old value is durable or the key is new (inputs.rs:22-43). `remove` sweeps the readers recorded in deps (inputs.rs:52-73).
- **`fork`** clones every memo (db.rs:307-312). This is today's warm std.

**How to preload**
Call it after `set_std` (front.rs:242). Insert `Memo{value, deps, verified: rev, changed: rev, durable: true, provisional: None}` with `rev = st.revision`. The fast path then serves it with no recompute until a durable input changes.

Editing std in the LSP calls `set_durable` on a std `Source`, which bumps `durable_changed`. The fast path then switches off, the deps are walked, and the changed `Source` has `changed > verified`, so the answer recomputes. Cutoff then compares against the preloaded value.

**Invariants**
- **I1: deps must name every input the value read, transitively, including absent keys.** Empty deps make `still_fresh` return true forever (db.rs:573), and `remove` could no longer sweep the memo. The simplest sound option is one shared dep list for the whole snapshot: `StdModules(())` + every std `Source(std_file(m))` + `StdKeysSalt(())` + any absent keys std reads. That means any std edit drops every preloaded answer, and each one recomputes lazily when next read. Intermediate cutoff is lost, which doesn't matter here.
- **I2: `verified >= durable_changed` at insert time**, so preload after `set_std`. Only the driver can check that the held std texts are the ones the snapshot was built from. It must check the std hash before preloading.
- **I3: `changed <= verified <= revision`.** Rebase the stored revisions to the current revision; never persist them.
- **I4: compute `durable` the way `store` does**, not by forcing it. Tests set `StdKeysSalt` with plain `set` (front.rs:722), and such memos should come out non-durable. That is still correct.
- **I5: `Eq` must mean "interchangeable".** Pointer-identity `Eq` types are sound, but a decoded copy never equals a recompute, so they never cut off. These are `Built` (cpl-driver/src/linked.rs:45-48), `LoadedOnce` (front.rs:440-443) and `SyntaxNode` (cpl-syntax/src/tree.rs:213-215). Don't persist those, and test load == compute by encoded bytes, not `Eq`. `Layer` (decls/layer.rs:44-45) and `Shared` (db.rs:723-725) fall back to deep equality, so they are fine.
- **I6: persist only settled, `Ok`, durable answers.**
- Register `names` the way `claim` does (db.rs:611), so `keys()` and `cpl-dev query` can see preloaded memos. Do not bump `computed`, because the "zero std parses" counter depends on it.

**Minimal API** (in cpl-db: no serde, no I/O):
```rust
pub struct Reads(Arc<[Dep]>);   // opaque
impl Reads { pub fn new()->Self; pub fn input<I: Input>(self, k: I::Key)->Self; pub fn query<Q: Query>(self, k: Q::Key)->Self; }
impl Db {
  pub fn durable_answers<Q: Query>(&self) -> Vec<(Q::Key, Q::Value)>;      // export
  pub fn preload<Q: Query>(&self, kv: impl IntoIterator<Item=(Q::Key,Q::Value)>, reads: &Reads) -> Result<usize, DbError>; // one lock, never overwrites a held key
  #[doc(hidden)] pub fn input_reads<Q: Query>(&self, k: &Q::Key) -> Vec<(&'static str, Shown)>; // test-only, built on Dep::named
}
```
- The whole-layer loader lives in cpl-driver: a table of `(Q::NAME, export fn, preload fn)`. Only the driver can name the query types, and `TypeId` can't go in a file.
- **Phase 2 (lazy loading):** a hook such as `Db::with_store(Arc<dyn Store>)` that `fetch` checks on a miss before computing. It would decode only the keys `print(1)` touches, as db.md §4 asks.

**Tests**
- **cpl-db toy queries:** preload then hit; preload, edit an input, then recompute; preload then `remove` sweeps it; an equal recompute cuts off; preloading before `set` recomputes; a missing dep gives a stale result (documents I1).
- **Driver:**
  - (a) Load == compute, byte-equal per (query, key), with `computed()` showing zero std queries.
  - (b) A program check after preload gives the same diagnostics and status rows.
  - (c) Editing one std module recomputes and equals a fresh compute.
  - (d) Adding or removing a std module recomputes.
  - (e) The `StdKeysSalt` renumber test (front.rs:722) still passes with a snapshot loaded.
  - (f) `fork` keeps preloaded memos.
  - (g) I1 coverage: every persisted memo's transitive input reads are a subset of the snapshot's `Reads`.
  - (h) Corrupt, truncated or wrong-key bytes load nothing, compute normally and raise no error.
  - (i) The bytes are identical across two builds and on native vs wasm32.

## 2. Identity
| id | made from | stable across processes and machines | native vs wasm32 |
|---|---|---|---|
| FileId | `Arc<str>` path (cpl-diag/src/file.rs:7); std paths are `std/x.cp` (modules.rs:208-217) | yes | yes |
| ItemId | {module, name, nth: u32, file} by value (ids.rs:16) | yes | yes |
| SourceId | ItemId + item-relative `Span{u32,u32}` (ids.rs:46, cpl-diag/src/lib.rs:30) | yes | yes |
| Sym | SipHash-2-4 with fixed keys over the bytes (sym.rs:8-18) | yes | yes |
| FnId, StructId, ImplId, TraitId, TopValueId, AliasId | `ItemNo::of_key(salt, key)` (cpl-ty/src/ty.rs:6-27, ids.rs:162-167): FNV-1a + splitmix over the key's derived `Hash` (ids.rs:197-206). The interner hashes keys, no counter (ids.rs:273-280) | yes, with a caveat | **no, see below** |
| ModId | `usize` index into the module list (decls.rs:74); std modules are sorted (cpl-std/build.rs:19) | yes for the same std | **no**: the `usize::MAX` sentinel (collect.rs:249) doesn't fit a 32-bit usize |
| DomainId | no such type exists; domains are `DeclKey::Domain{..}` by value (ids.rs:136) | yes | yes |
| StdKeysSalt | a `u64` input, 0 when unset (front.rs:235) | yes | yes |

**What breaks a snapshot**
- **`StableHasher` only overrides `write`.** So `write_usize` writes `to_ne_bytes`: 8 bytes on native, 4 on wasm32. Every slice/Vec/String `Hash` also writes a usize length prefix. Concrete break: `TopValueId` for a multi-name `let` hashes `(item, k)` with `k: usize` from `enumerate()` (decls/collect/top_values.rs:43-47). Fix: override `write_usize` to hash `(n as u64).to_le_bytes()`. This is rustc's `HashStable` rule. It also relies on std's `Hash for str` (bytes + `0xff`), which can change between Rust versions; keying on the compiler build covers that.
- **Process-local state:** `TypeId` table keys, `ThreadId` in `provisional`, the revision counters, and cpl-ir's `Prepared(NEXT.fetch_add)` (cpl-ir/src/session.rs:106). That last one is a backend token, so keep it out of the snapshot.
- **`HashMap` with `RandomState`** is iterated in a different order in each process, e.g. `Prepared.writers` (collect.rs:42). Sort when encoding (`Sym` has no `Ord`, so sort by `.0`), or keep moving to `BTreeMap` as HEAD's last commit did.
- **`Arc` sharing:** serde writes every `Arc` separately, so the shared `Arc<str>`s inside every `ItemId` multiply the size. The `Interner::same_keys` (ids.rs:291) and `Layer` base pointer fast paths are also lost. The encoder needs an `Arc` table.

## 3. Versioning
**Key** = H(format version, compiler fingerprint, std fingerprint).
- **std fingerprint:** a hash over the sorted (module name, text) pairs that `set_std` sets, plus `StdKeysSalt`.
- **compiler fingerprint** (recommended): a source hash of the crates that produce answers, plus the rustc version. `cpl_cases::build_id::of` (cpl-cases/src/build_id.rs:77) and `cpl-cases-bin/build.rs` already compute this.
- **Git commit** is wrong for dirty trees. **Schema hash** is unsound (see the top).

**Failure handling:** the file has a magic number, the key, a length and a payload checksum. A mismatch, a decode error or a missing file means ignore it, compute, and maybe rewrite. That matches db.md:226 ("corrupt file never errors"). Decoding must be total: validate rather than hitting the interner's collision `assert!` (ids.rs:280).

**Determinism** needs sorted maps, usize encoded as u64 or varint, no addresses, `Arc` table numbered in first-seen order of a sorted walk, and floats by their bits. CI test: export twice natively and once under wasm32/node, and compare the bytes.

## 4. Prior art
These are from memory, not re-checked this session. Treat the details as likely, not verified.
- **rustc rmeta:** a custom LEB128 encoder (`rustc_serialize`) with lazy offset tables. Cross-crate ids are `DefPathHash`, a stable 128-bit hash of the def path. The header holds the rustc version, and a mismatch is a hard error (E0514).
  - **rustc incremental:** `dep-graph.bin` + `query-cache.bin`. Nodes are keyed by a fingerprint from `HashStable`, which hashes usize as u64 and sorts unordered collections. Values decode lazily by index. A version mismatch or corruption silently discards the cache.
  - **Lesson:** our §2 hashing fix, persist deps with values, and treat every failure as a cache miss.
- **rust-analyzer:** persists nothing, in memory only. The sysroot is loaded as library source roots with `Durability::HIGH` and re-indexed on every launch. Guess: newer salsa has experimental persistence.
- **salsa durability:** a last-changed revision per durability level (LOW/MEDIUM/HIGH). The deep verify is skipped when a level's last change is <= `verified_at`. cpl-db already does this with two levels.
- **Lean `.olean`:** a compacted region of heap objects, mmap'd at a stored base address and relocated if that fails. Ids are hierarchical `Name`s. The header holds a git hash, and a mismatch means rebuild.
  - **Lesson:** zero-copy pays at Mathlib's GB scale, not for a 2.6 MB std.
- **Go export data** (unified IR): per-package tables of objects named by package path + name, decoded lazily by index. The build cache keys on input hash + toolchain id. Since Go 1.20, std is not shipped precompiled; it is built on demand into GOCACHE.
  - **Lesson:** a lazy content-addressed cache is enough for std.
- **Swift:** a binary `.swiftmodule` is tied to the exact compiler. For the SDK, the textual `.swiftinterface` is the source of truth and is rebuilt into a module cache keyed by (interface hash, compiler). Toolchains ship a prebuilt module cache.
  - **Lesson:** this is our model. std `.cp` is the truth, the binary is a keyed cache, and a stale file means rebuild, never an error.
- **TypeScript:** `lib.*.d.ts` is plain text. tsserver parses and binds it per process and shares files through `DocumentRegistry`. The checker is lazy. Monaco and the Playground ship the libs as strings in the worker and accept the parse cost. `.tsbuildinfo` stores only file versions and signatures.
  - **Lesson:** laziness can replace persistence. Our std decls step is one eager pass over all of std (per db.md, 0.95 s of 1.37 s in a debug build). Per-module item queries are the alternative.

## 5. Format
**Recommendation: postcard over serde derives.** 02:88 already names it.
- **Why postcard:** the wire format is specified and stable, it has small code, it supports no_std and wasm, and it is deterministic if we feed it in a deterministic order. Schema evolution isn't needed because we regenerate every build.
- **Cost:** serde, postcard and bincode are not in Cargo.lock today. Derives are pure code, so `arch.purity` (no I/O) allows them; check that `xtask arch` accepts an external dependency in stage crates.
- **wasm size:** Serialize code is only instantiated in the native exporter. Deserialize code only exists in wasm if wasm loads a snapshot; otherwise it is dead code.
- **Scope it down** (partly a guess): persist only the `StdDecls` family (`Prepared`/`Decls`, ~0.95 s) first. That keeps derives mostly to cpl-items + cpl-ty, not all of cpl-syntax (green trees, pointer `Eq`).
- **Needed alongside:** `#[serde(serialize_with = sorted)]` on `HashMap`s or a move to `BTreeMap`, plus an `Arc` table.

**Rejected**
- **bincode 2:** about equivalent but less settled; no gain.
- **rkyv:** archived types differ from the live types, but queries return owned `Clone + Eq` values, so we would deserialize anyway. `Arc`/`HashMap` need wrappers, and it has the biggest code size.
- **Hand-written:** ~400 types, or a new proc-macro crate.

**Who owns encoding:** cpl-driver, which owns every query and snapshot input (plan/next/architecture.md:99). The header, index and `Arc` table go there; file I/O goes in the driver's host side or the CLI. cpl-db gets only the §1 API.

## 6. Build integration
**Options**
- **build.rs that runs the compiler:** it needs a build-dependency on cpl-driver, so the whole compiler builds twice (host profile) on every build. Rejected.
- **Committed artifact + `--check`:** the key includes the compiler hash, so the binary changes on nearly every commit, causing churn and conflicts. Rejected.
- **Lazy cache:** `~/.cache/cpl/std-<key>.bin` (02's plan), written atomically (tmp + rename; concurrent writers are both valid). The first run pays about 1 s once.

**Per target**
- **Native CLI:** the lazy disk cache. Optionally, release CI can do two stages: build `cpl`, dump the snapshot, then relink with `include_bytes!` from an env path, falling back to empty if it is absent.
- **LSP:** the same disk cache for startup. `Db::fork` already covers sessions after that. Editing std works through I1/I2.
- **wasm:** don't embed. The gzip cap is 1,875,000 bytes (web/scripts/wasm-size.mjs:41). std source is already ~600 KB gzipped (my measurement), and the answers would likely be several times bigger (guess).
  - Ship the snapshot as a separate lazy asset from the same site build, keyed by build id, and cache it in Cache Storage or IndexedDB.
  - Decode it in the worker and fall back to computing.
  - This needs native and wasm32 to produce the same bytes, i.e. the §2 fixes.
