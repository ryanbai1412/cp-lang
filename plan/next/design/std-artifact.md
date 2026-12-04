# Std artifact: std's answers built once, loaded as verified memos

Status: rev 1 (2026-12-04), under review. Owners: `cpl-db` (preload API), `cpl-items` (what is
persisted), `cpl-driver` (encoding, export, load), hosts (bytes in and out). Serves:
`smoke.playground` (first diagnostic within 2 s of typing), `editor.cold-start` (web.md: 600 ms
wasm), `bench.check-cold` (150 ms), items.md §6 (load < 20 ms, artifact < 2 MB raw), db.md §4.
Evidence: `../research/std-artifact/inventory.md` (what std computes), `floor.md` (timings,
sizes, codec prototype), `identity.md` (db, ids, versioning, prior art, format). Replaces the
artifact sketches in db.md §4, items.md §7a "phase 3" and §10, and handbook v2 02 db item 2;
amends V2-A14 (§13).

## 1. Problem, measured (7a0e72681, single thread)

| | native | wasm (Node) |
|---|---|---|
| cold `print(1)` check | 770-838 ms | 1450-1678 ms (2.0-2.7 s on CI runners) |
| of which std queries | 830 of 837 ms | 1479 of 1524 ms |
| program queries with std already present | **17-20 ms** | **33-44 ms** |

- The std queries are the same for every program: `std_decls` 415/852 ms, std `parse`
  179/269, `std_read` 78/139, `std_parsed` 57/69, `std_records` 57/56, `item*` 31/49
  (native/wasm). Std bodies a program reaches cost 3-11 ms more, on demand.
- The cold path keeps 114 MB live (70 MB wasm); 65 MB of it is std's syntax trees, which
  `Prepared` keeps alive through syntax nodes in `Form`, `Param.default`, `StructDecl.spelled`,
  `LibConst.init`, `AliasDecl.ty`, `top_values` (inventory §2).
- `cpl.wasm` is 2.98 MB gzip against a 1,875,000 B cap (debt row in `tests/debt.toml`); std's
  64 source files are embedded verbatim through `include_str!` and are 594 KB of it.
- web.md W2 ("check only std modules reachable from the imports and the prelude") reaches all
  of std today, because the prelude imports 44 modules. Cutting std to 36 modules took native
  cold from 838 to 264 ms, so laziness helps, but only once prelude names resolve on use (§12).

So the target is reachable only if no process recomputes std: 40 ms program + decode.

## 2. Decisions

1. **Persist the items layer's per-module answers, not today's `Prepared`.** `Prepared`/`Decls`
   is the monolith items.md I7 deletes; it holds ~45 `RandomState` maps, live syntax nodes, a
   `usize` module index with a `usize::MAX` sentinel, and private fields in two crates. Serde on
   it is code with a known end date. The persisted queries are items.md 2a's `item_tree`,
   `scope`, `signature`, `module_index` (and `role`'s inputs), plus the std-only answers in §3.
2. **Syntax trees are not persisted.** Decoding trees is only 2x faster than parsing (both
   are 2.19 M allocations) and costs 859 KB gzip. Std text ships; a std item's syntax is parsed
   on demand, one item at a time (§3, `item_syntax`).
3. **Version key = H(format version, compiler build, std sources).** Not a schema hash: a
   checker fix changes std's answers without changing a type, and a schema-keyed artifact
   would load stale answers as verified. This corrects db.md §4 and items.md §10.
4. **Total failure handling.** Missing, stale, truncated, corrupt or undecodable bytes load
   nothing and the db computes; never a diagnostic, never a panic (db.md row "store robustness").
5. **One db API, no IO in `cpl-db`:** `Db::preload` inserts verified durable memos with an
   explicit read set (§5). Editing std in the LSP drops and recomputes them correctly.
6. **Format: postcard over serde derives.** Derives go on persisted value types only; the
   encoder, header, index and `Arc` table live in `cpl-driver::artifact`; bytes move through
   the host (CLI cache dir, wasm fetch). Stage crates do no IO (arch.purity holds).
7. **Delivery:** native CLI and LSP: an on-disk cache written on first use. wasm: one
   separate asset `std-<key>.bin` holding std's text and answers, fetched in parallel with
   `cpl.wasm` and HTTP-cached by its content-keyed name; `cpl.wasm` stops embedding std text.
   Native and wasm32 produce identical bytes.
8. **Interim, before the artifact exists:** the measured profile wins (in flight) and the
   worker starting std's queries at page load (§11). No timeout or opt-level change.

## 3. What is persisted

One artifact per library (std is the only library today). Values are exactly what the query
would return; keys are the query keys.

| query (items.md 2a / driver) | key | persisted | why |
|---|---|---|---|
| `item_tree(file)` | std `FileId` | yes | item ids, kinds, names, byte ranges: lets `item_syntax` parse one item |
| `scope(module)` | std module | yes | names and imports per module |
| `signature(item)` | std `ItemId` | yes | the firewall every program body reads |
| `module_index(module)` | std module | yes | members, impls, marks per module; `members`/`impls_for` of a program union these |
| roles std provides (`role` inputs) | std module | yes | `role(program, r)` reads them |
| std's records, variadics, `without` forms (today `std_records`, `std_variadics`) | std module | yes | program record shapes read them |
| std item diagnostics | per query | yes (with each answer) | a library's errors are part of its artifact (items.md §5) |
| docs (doc comments, heads) | std `ItemId` | no | hover reads std text, which ships |
| syntax (`parse`, `item_nodes`, `item`) | | no | §2.2 |
| std bodies (`body`, `lends`, `lowered`, keyed per program scope today) | | no, phase 2 | 5 ms native / 16 ms wasm; needs body keys without the program scope (check.md `vis_of` keys) |

`item_syntax(item)` for a std item parses `text[range]` from `item_tree`'s range with the item
parser (one top-level item; `cpl-syntax` already parses each item from its own green node).
Budget: < 0.5 ms per item; 25 std bodies reached by a typical program = ~10 ms wasm.

Size budget (blocking, ratcheted, items.md §6): artifact < 2 MB raw. Estimate from the
prototype's encoded-to-heap ratio: answers ~0.4-0.6 MB gzip; with std text (594 KB gzip) the
wasm asset is ~1.0-1.2 MB gzip, and `cpl.wasm` drops by 594 KB.

## 4. Identity rules (step A0; blocking before any byte is written)

- `StableHasher::write_usize`/`write_isize` hash `(n as u64).to_le_bytes()` (rustc's
  `HashStable` rule). Today they write native width, so `TopValueId` of a multi-name `let`
  (`decls/collect/top_values.rs:43-47`) and every slice length prefix differ on wasm32.
  Test: a fixed key hashes to a pinned `u64` on native and in the wasm smoke.
- `ModId(usize)` becomes `ModId(u32)`; "no program module" is `Option<ModId>`, not
  `usize::MAX` (`collect.rs:249`). Every other `usize` in a persisted value is encoded as a
  varint `u64` and rejected on decode above `u32::MAX`.
- No persisted value holds a `RandomState` map: such fields become `BTreeMap`, a sorted `Vec`,
  or a map whose encoding sorts by key (a `Sym` sorts by its `u64`). The `hash-order` and
  `answer-hash-order` counts fall accordingly.
- A library item carries `LibId` (items.md §7a) where it carries a file today; std's
  `FileId("std/<m>.cp")` is already by value and stays valid.
- Pointer-identity `Eq` types (`LoadedOnce`, `Built`, `SyntaxNode`) are never persisted.
  `Shared`/`Layer` fall back to deep `==` and may be (identity.md I5).
- `DefaultHasher` hashes (`item.hash`, `ModuleRead.hash`) are stable only per rustc; the
  compiler-build key covers them.

## 5. cpl-db: preload (step A1)

```rust
pub struct Reads(Arc<[Dep]>);                       // opaque; built by the driver
impl Reads {
    pub fn new() -> Reads;
    pub fn input<I: Input>(self, key: I::Key) -> Reads;   // present or absent key
}
impl Db {
    /// Inserts each (key, value) of `Q` as verified at the current revision, reading exactly
    /// `reads`. Never replaces a held memo. Returns how many were inserted.
    pub fn preload<Q: Query>(&self, answers: impl IntoIterator<Item = (Q::Key, Q::Value)>,
                             reads: &Reads) -> Result<usize, DbError>;
    /// Every settled, `Ok`, durable answer of `Q`, sorted by key (the exporter's view).
    pub fn durable_answers<Q: Query>(&self) -> Vec<(Q::Key, Q::Value)>;
}
```

Invariants (each with a cpl-db test on toy queries):
- **P1, reads are complete:** `reads` names every input any persisted answer read, transitively,
  absent keys included. The driver passes one set for the whole artifact: `StdModules(())`,
  every std `Source(std_file(m))`, `StdKeysSalt(())`. Any std edit then makes every preloaded
  answer recompute lazily on next read. Intermediate cutoff is lost; std edits are rare.
- **P2, preload after the inputs:** call after `set_std`, so `verified >= durable_changed` and
  the durable fast path (`db.rs:454`) serves the memo with no walk. The driver checks the std
  hash in the key against the texts it just set before preloading.
- **P3:** stored revisions are never persisted; `verified = changed = current revision`.
- **P4:** `durable` is derived from `reads` as `store` derives it, never forced.
- **P5:** preloaded memos register names like `claim` (`db.rs:611`) so `cpl-dev query` sees
  them, and do not bump `computed()` (the "zero std parses after load" counter reads it).
- Tests: preload then hit with no compute; edit an input then recompute; `remove` sweeps;
  an equal recompute cuts off; preload before `set_std` is refused; `fork` keeps preloaded
  memos; a deliberately missing read gives a stale answer (documents P1).

No lazy store hook in phase 1. If decode of the whole artifact exceeds 20 ms wasm, phase 2
adds `Db::with_store(Arc<dyn Store>)` consulted on a miss, with a per-entry offset index.

## 6. Format and file (step A2)

```text
magic "CPLA" | format: u16 | key: [u8; 32] | payload_len: u64 | payload | blake3(payload): [u8; 32]
payload = postcard(Artifact)
Artifact { strings: Vec<Arc<str>>, sections: Vec<Section> }
Section { query: &'static str /* Q::NAME */, entries: Vec<(Key, Value)> sorted by encoded key }
```

- `Arc<str>` (every `ItemId` holds two) goes through the string table: encoded as an index,
  decoded to one shared `Arc` per string. Strings are numbered in first-seen order of the
  sorted section walk, so the bytes are deterministic.
- Key = blake3(format || compiler build id || sorted (module name, text) pairs || salt).
  Compiler build id: a hash of the sources of the crates that produce answers plus the rustc
  version, computed in a build script (as `cpl_cases::build_id` already does). Not the git
  commit (dirty trees).
- Decode is total: lengths and indexes are checked, ids above `u32::MAX` rejected, and the
  interner's collision `assert!` (ids.rs:280) is never reached from decoded data (decode
  validates before interning). Any failure returns `None`.
- The driver keeps one table `(Q::NAME, export, preload)` for the persisted queries; adding a
  persisted query is one row plus its derives.
- Crates: `serde` (derive) and `postcard` join the workspace (both widely used, no unsafe in
  our use). Derives only on persisted types: cpl-base ids, cpl-ty types, cpl-items query
  values, cpl-diag diagnostics. `xtask arch` must allow the dependency in those crates.

## 7. Delivery (steps A3-A5)

| target | where bytes come from | when written | first-run cost |
|---|---|---|---|
| `cpl` CLI | `$XDG_CACHE_HOME/cpl/std-<key>.bin` | after the first cold check, atomically (tmp + rename) | one cold std build, once per compiler build |
| `cpl lsp` | same cache | same | same; `Db::fork` serves later sessions |
| wasm worker | `std-<key>.bin` beside `cpl.wasm` in the site build, produced by the native `cpl-dev std-artifact`, HTTP-cached (immutable, content-keyed name) | site build | fetched in parallel with `cpl.wasm` |
| tests, case runner | in-process warm std (`Db::fork`), unchanged | | |

- wasm: the worker passes the bytes to `cpl-wasm`, which hands std text and answers to the
  driver (`set_std` then `preload`). If the fetch fails or the key mismatches, the worker
  fetches std text alone (a second small asset) and computes; slower, never broken.
- Release CLI binaries may embed the artifact (`include_bytes!` from a path a two-stage
  release build provides, empty otherwise). Not a dev path; no build script runs the compiler.
- Rejected: a committed artifact (the key changes on almost every commit) and a build script
  running the compiler (builds the compiler twice per build).

## 8. Tests and gates (step A6)

- `std-artifact.load-equals-compute` (blocking): for each persisted (query, key), the encoded
  bytes of the loaded answer equal those of a fresh compute; `computed()` shows zero std
  `parse`/`signature`/`module_index` after load.
- `std-artifact.same-diagnostics` (blocking): every conformance case's diagnostics and status
  row are identical with and without the artifact (one CI shard, `--artifact`).
- `std-artifact.std-edit` (blocking): editing one std module, adding one and removing one
  each recomputes and equals a fresh db.
- `std-artifact.deterministic` (blocking): two native exports and one wasm32 export are
  byte-identical.
- `std-artifact.corrupt` (blocking): truncated, bit-flipped, wrong-key and empty bytes load
  nothing, raise nothing, and the check result is unchanged. A fuzz target runs nightly.
- `std-artifact.reads-complete` (blocking): every persisted memo's transitive input reads are
  a subset of the artifact's `Reads` (P1).
- Budgets: load < 20 ms native / 40 ms wasm (nightly wall, blocking counter); artifact < 2 MB
  raw (blocking ratchet); wasm cold first diagnostic < 600 ms (`editor.cold-start`); the
  smoke test's 2 s unchanged.

## 9. Requirement map

| requirement | mechanism | proof |
|---|---|---|
| first diagnostic < 2 s, cold < 600 ms wasm | no std recompute; 40 ms program + decode | `smoke.playground`, `editor.cold-start` |
| broken code: std answers never depend on the edited program | answers keyed by std vis (check.md `vis_of`); preload reads only std inputs | `std-artifact.reads-complete`, items std firewall (I5) |
| same answers native and wasm | identity rules §4; one byte stream | `std-artifact.deterministic`, transcript agreement |
| editing std in the LSP | P1 read set; lazy recompute | `std-artifact.std-edit` |
| never an error from the cache | total decode, key check | `std-artifact.corrupt` |
| `lang.user-libraries-equal` | a user library gets the same artifact path | phase 2 test: a std module copied into a user library |
| wasm size | std text moves out of `cpl.wasm` (−594 KB gzip) | `site.wasm-size` |

## 10. Steps

| # | Step | Depends on | Gate |
|---|---|---|---|
| A0 | identity rules §4: `write_usize`, `ModId(u32)`, sorted maps in persisted values | none | pinned-hash test native and wasm; status unchanged |
| A1 | `Db::preload` / `durable_answers` / `Reads` with P1-P5 tests | none | cpl-db tests |
| A2 | `cpl-driver::artifact`: header, key, string table, total decode; serde derives on the A3 types as each lands | A0 | corrupt and deterministic tests on a toy section |
| A3 | export and load the §3 queries | items I6 (the queries exist and the driver reads only them) | load-equals-compute, same-diagnostics, std-edit, reads-complete |
| A4 | wasm asset: site build emits `std-<key>.bin`; worker fetches; `cpl.wasm` drops std text | A3 | `smoke.playground`, `editor.cold-start`, `site.wasm-size` falls |
| A5 | CLI and LSP disk cache | A3 | `bench.check-cold` second run |
| A6 | std bodies (phase 2), lazy store if load > budget | A3, check.md body keys | per-entry counters |

A0 and A1 start now, in parallel with the checker and items migration. A3 waits for items I6,
because before it every program query reads `decls(root)`, which would still rebuild std.

## 11. Interim (now, before A4)

- The profile wins already landing (`struct_body` without copying the struct table,
  `domain_params` skipping non-generic bodies, `operator_fns` without text, the green-tree walk
  in the std parse), each with its before and after.
- The worker starts std's queries at page load: it opens the page's editor text as soon as
  `cpl.wasm` is instantiated, before the first keystroke, so a user who reads the page for a
  second pays nothing. Typing during the load queues behind the one pump (09b967e00).
- Not taken: raising the smoke timeout; switching wasm to `opt-level=s/2` (faster, but larger
  under an over-cap size debt); lazy std by reachability before prelude names resolve on use.

## 12. Alternatives

| Option | Verdict |
|---|---|
| Serialize today's `Prepared` now | rejected: deleted by items I7; syntax nodes and hash maps inside; would be redone |
| Persist syntax trees too | rejected: decode only 2x faster than parse, +859 KB gzip |
| Lazy std by reachability (W2) | not now: reaches all of std until prelude names resolve on use; worth 3x (838 → 264 ms) after items I5, complementary to the artifact |
| Embed the artifact in `cpl.wasm` | rejected: no cross-compression, already over the gzip cap |
| rkyv / zero-copy | rejected: queries return owned values, so we decode anyway; biggest code size |
| bincode 2 | equivalent, no gain over postcard's specified wire format |
| Hand-written encoder | rejected: ~400 types; derives are the one owner |
| Long-lived process only | rejected: CLI and wasm still start cold (items.md §8) |
| Committed artifact with `--check` | rejected: key changes nearly every commit |

## 13. Changes to other documents (same commit)

- db.md §4: key is (format, compiler build, std sources), not a schema hash; syntax not
  persisted; points here.
- items.md §7a "phase 3" and §10: point here; schema-hash versioning withdrawn.
- handbook v2 11-amendments V2-A14: the measurement it waited for exists (`print(1)` 0.77 s
  native, 1.5-2.7 s wasm vs 150 / 600 ms); superseded by this design.
