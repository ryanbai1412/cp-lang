# std artifact research: floor (2026-12-04, at 7a0e72681; research child, unedited)

Std is the whole cold cost. With std already present, the program's own queries take **17–20 ms native and 33–44 ms wasm**. A full snapshot is too big for the size cap, though: it would add about 0.26 MB gzip for parse trees plus an estimated 0.4–0.6 MB for `std_decls`. Nothing was committed; the only file in the repo is an untracked `todo.md`. The test program lives outside the repo at `~/repos/cpl-probe`.

Measured at HEAD `7a0e726811` on this VM, which is faster than the numbers you gave. The wasm smoke cold here is **1509–1569 ms**; you saw 2.0–2.7 s. `cpl check` cold was 0.60–0.66 s wall / ~0.93 s CPU. Native ran single-threaded (`threads: false`); parallel threads still cut cold only from 770 to 703 ms.

**1. Cold, per query (`print(1)`; playground default)**
"Self" time excludes nested queries. The playground default is `examples[0]`, which I took to be the first hero program, `web/content/landing/hero/input.cp`, at `web/app/play/playground.tsx:28-28` and `web/lib/landing.ts:74-76`. I assumed it passes the `runs` filter but didn't check.

| query (self) | native ms | wasm ms | heap kept |
|---|---|---|---|
| `std_decls` (one query for all of std) | 415 | 852 | 36 MB / 188K blocks, includes `std_read` |
| `parse` (64 std files) | 179 | 269 | 65 MB / 2.19M blocks (syntax trees) |
| `std_read` | 78 | 139 | 8 MB / 60K blocks |
| `std_parsed` | 57 | 69 | |
| `std_records` | 57 | 56 | |
| `item`, `item_at`, `item_nodes` (std) | 31 | 49 | |
| `body` (std) | 3.5 | 21 | |
| `decls`, `top`, other program queries | ~7 | ~25 | |
| **total `print(1)`** | **770–838** | **1450–1678** | live heap 114 MB native / 70 MB wasm |
| **total playground default** | 755–823 | 1545 | same shape: `std_decls` 407 / 855 |

Std-side queries are 830 of 837 ms native and 1479 of 1524 ms wasm. Profiling `std_decls` points at red syntax-tree walking: freeing tree nodes (`Arc<NodeData>` drops) 5.8%, `descendants` 5.5%, `Decls::live` 3.9%, `each_token` 3.1%, SipHash 1.7%.

**2. Std already present, new program file in the same db**

| query (self) | native ms | wasm ms |
|---|---|---|
| `load` | 4.6 | 8.0 |
| `decls` | 4.5 | 8.7 |
| `body` (25 std function bodies the program uses) | 3.2 | 11.3 |
| `lends` (std; 11.8 / 39.5 ms with nested queries) | 1.1 | 3.4 |
| `growing`, `own_check`, `lowered`, `top`, others | ~2.5 | ~6 |
| **wall** | **17–20** | **33–44** |

117–133 computes remain. The std-keyed rows (`body`, `lends`, `lowered`) are std bodies checked on demand: about 5 ms native / 16 ms wasm more that a snapshot could also hold.

**3. Encode/decode prototype (hand-written varint encoder; serde would need derives across crates)**

| answer | raw | gzip -9 | decode native | decode wasm | for comparison |
|---|---|---|---|---|---|
| std syntax trees (the bulk of `StdParsed`), measured; decoded trees equal the originals | 4,898,643 B | 858,497 B | 87 ms | 157 ms | parsing: 170 / 313 ms; 2.19M allocations either way |
| `Prepared` (`std_decls`), **extrapolated, not prototyped** | ~2.7 MB | ~0.4–0.6 MB | ~5–10 ms | ~10–20 ms | heap ~28 MB native / ~19 MB wasm, ~118K blocks |

- I didn't prototype `Prepared`: it has no Debug or serde, and has private fields across `cpl-items` and `cpl-ty` (`crates/cpl-items/src/decls/collect.rs:26-27`).
- I estimated it from the tree prototype: decode time from its per-block cost (~40 ns native, ~72 ns wasm) times `Prepared`'s block count, plus rebuilding its hash maps. Bytes come from the trees' encoded-to-heap ratio (0.14).
- Decoding trees is only 2× faster than parsing, because allocation dominates.
- Estimated wasm cold with a snapshot: 40 ms program + ~20–40 ms decode, or ~200 ms if the trees are decoded eagerly.

**4. wasm size (gzip -9, as in `wasm-size.mjs:81`)**

| | raw B | gzip B |
|---|---|---|
| `cpl.wasm` today | 14,429,550 | 2,979,571 (cap 1,875,000) |
| std source zeroed (64 modules, all embedded verbatim) | – | 2,385,394 (−594,177) |
| plus the tree snapshot | +4,898,643 | +858,628 |

- `cpl.wasm` is now 2.98 MB gzip, higher than the 2.65 MB in the debt row.
- A snapshot of N bytes adds about gzip(N) on its own: there is no cross-compression with the code (+858,628 vs 858,497 alone).
- The trees hold every token's text, comments included, so the std source could be rebuilt from them. Replacing source with trees nets +264 KB; adding `Prepared` brings it to about +0.7–0.9 MB, roughly 3.7 MB total.
- Std source reaches the wasm through `include_str!` (`crates/cpl-std/build.rs:25-25`) into `TEXTS` (`crates/cpl-std/src/lib.rs:8-8`), then into the db via `set_std` (`crates/cpl-driver/src/host.rs:120-120`).

**5. Alternatives**
- **Lazy std (measured natively):** I cut std to the modules reachable from core, show and io (36 of 64, 866 KB of 2.59 MB) and trimmed the prelude to match. `print(1)` cold dropped from 838 to 264 ms; `std_decls` 415 → 122 ms, `parse` 179 → 58 ms, heap 114 → 43 MB.
  - Wasm is not measured; by the observed wasm/native ratio it would be about 500 ms.
  - Doing this for real needs the prelude's names resolved on use: it imports 44 modules today (`std/prelude.cp:12-14`).
  - It also needs `std_decls`, now one query keyed `()`, split per module (`crates/cpl-driver/src/front/std_decls.rs:6-12`).
- **Snapshot as a separate cached HTTP file (not measured, arithmetic only):** the gzip cap counts only `cpl.wasm` (`web/scripts/wasm-size.mjs:2-5`).
  - With std source moved out, `cpl.wasm` is 2.39 MB and the file is ~1.3 MB.
  - At 10 Mbit/s that is about 1.1 s, fetched alongside the wasm's ~1.9 s, so first-visit time doesn't grow. Repeat visits hit the cache when the file name carries `cpl_std::hash`.
  - Decode cost is the same as embedded.
  - In Node, compiling the wasm took 23–33 ms and instantiating 3.5 ms.

**Commands**
- `cargo build --release -p cpl-cli -p cpl-cases-bin`
- `scripts/build-wasm.sh`, then `node crates/cpl-wasm/tests/smoke.mjs dist/wasm/cpl.wasm` ×3 (the CI step at `.github/workflows/ci.yml:79-79`)
- `/usr/bin/time target/release/cpl check {p1,play}.cp`
- `~/repos/cpl-probe`, a test crate depending on `cpl-api`: per-query timer, allocation counter, tree encoder.
  - Native: `cargo build --release`, then `cpl-probe {trace|wall|threads} A B` and `cpl-probe codec`; `CPL_STD_DIR=/tmp/std-lazy` for the lazy run.
  - Wasm: `cargo build --target wasm32-unknown-unknown --profile wasm --lib`, then `node run-wasm.mjs probe.wasm {trace|wall|codec} A B`.
- `python3 /tmp/size.py` for zeroing std source and the gzip deltas.
- `perf record -g` after `sudo sysctl kernel.perf_event_paranoid=1`.

**Other evidence**
- `db_with`'s `threads` switch: `crates/cpl-driver/src/host.rs:51-61`; `cpl-dev perf` is already single-threaded at `crates/cpl-cases-bin/src/bin/cpl-dev/perf.rs:271-271`.
- `StdParsed` / `std_read`: `crates/cpl-driver/src/front.rs:45-49`, `crates/cpl-driver/src/front.rs:149-149`.
- Size debt row: `tests/debt.toml:101-102`; 600 ms target: `plan/next/design/editor/web.md:28-28`.
