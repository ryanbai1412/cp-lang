# Design: query database and incrementality

Status: design draft, written blind; section 8 compares with prior designs and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `front.check-latency`, `front.corpus-latency`, `editor.keystroke-latency`, `release.reproducible`; serves `editor.same-answers`, `site.wasm-pure`, `loop.focused`.

## 1. Responsibilities

- Holds inputs (file texts, config, std and library artifacts) and memoizes every compiler query
  as a pure function of them.
- Decides what to recompute after a change; cancels outdated readers; counts work for tests.
- Not responsible for any compiler logic. A compiler crate defines its queries; the driver
  (`cpl-driver`, today `cpl-next`) wires them; the api exposes answers.

## 2. Inputs

| Input | Durability | Changes when |
|---|---|---|
| `file_text(FileId)` | low | every keystroke |
| `config` (judge, checks, lint levels, std version, library pins) | medium | cp.toml edit |
| `std_artifact`, `library_artifact(LibId)` | high | never within a process; versioned by content hash |

High-durability inputs let revalidation skip everything that depends only on them in O(1)
after a low-durability change.

## 3. Query graph (granularity is the item, keyed by a stable path, not by position)

```text
file_text ─> parse(file) ─> item_tree(file)          names + signature syntax only
item_tree* + artifacts ─> scope(module) ─> signature(item) ─> body_check(item)
body_check ─> ownership(item) ─> generic_ir(item)
generic_ir* + job ─> instances(job) ─> link(job) ─> opt(job) ─> {engine_code, cpp}(job)
```

- Early cutoff: a query whose result equals the previous one stops propagation. Editing a body
  leaves `item_tree` and `signature` equal, so only that body's `body_check` onward reruns.
- Signatures are the firewall: a body never reads another body, only signatures (needed for
  per-item recheck; the checker design must keep it: inference does not cross items).
- Program-level queries (`instances` onward) run only on demand (run, build, explain), never on
  the typing path.

## 4. Std and libraries as artifacts

- Problem: building std's declarations from source costs 0.7 s even after the one-pass fix,
  and checking std 9.4 s / 981 MB (research/db.md, std.md); the 150 ms cold target cannot be
  met by recomputing std per process.
- Design: std is compiled when `cpl` is built into an artifact: every module's item tree,
  signatures, impls, roles and generic IR, serialized and embedded in the binary. Libraries get
  the same artifact on first use, cached on disk under their content hash.
- The artifact is produced by the same queries a program uses (no second implementation), and a
  test asserts loading it equals computing it (`eng.one-owner`).
- Loading is lazy per module and per item (an index plus offsets), so `print(1)` touches only
  what it names.
- Std development: `--std <dir>` reads std from source through the on-disk store keyed by the
  std hash; only release binaries embed the artifact (objection db 3).
- Reproducible: artifact key = hash of sources + compiler version; pins select it
  (`release.reproducible`).

## 5. Concurrency and cancellation

- One writer (`Workspace::apply`), many readers (`Snapshot`). A write increments the revision and
  sets a cancel flag; readers check it at every query boundary and unwind with `Cancelled`.
- Native: independent `body_check`s run in parallel. Wasm: single thread, same answers.
- No query reads the clock, environment, files or threads directly (G2).

## 6. Observability

- Per query kind: executions, cache hits, revalidations, wall time (wall time only outside tests).
- Exposed through the api behind a test feature as O7 counters, and as `cpl check --stats`.

## 7. Budgets and how they are met

| Scenario | Budget | Mechanism |
|---|---|---|
| Cold `cpl check` of a 200-line file | < 150 ms | std artifact lazily loaded (< 20 ms), parse + check own items |
| Keystroke in a 500-line file, body edit | p95 < 50 ms | reparse file (incremental or full, < 5 ms), recheck one body |
| Keystroke, signature edit | p95 < 50 ms on typical fan-out | recheck dependents of that signature only |
| Corpus front end | p95 < 100 ms, max < 500 ms | same, cold |
| LSP memory, one 5,000-line file | < 300 MB | bodies' derived IR evicted by LRU; recomputed on demand |

## 8. Tests

- I6 × O2: after each edit, every query answer equals a fresh database (C sample, N all).
- I6 × O7: executions per edit kind (body edit: 1 `body_check`), ratcheted.
- Artifact load = artifact compute, per std module.
- Cancellation: a write during a long query returns `Cancelled` before the write completes.
- Determinism: same inputs, same answers, also on wasm.

## 9. Alternatives

| Option | For | Against | Verdict |
|---|---|---|---|
| No query db: recheck the whole file each time | simplest | 5.3 s today on 1,008 lines; even 50x faster misses 50 ms at 5,000 lines | rejected |
| `salsa` crate | mature (rust-analyzer), durability, cancellation, parallelism built in | dependency and compile time; wasm single-thread support and memory need checking | not now: v2 review D9's criterion adopted, switch only if the editor budget misses with per-item queries on the own db (measured by the O8 keystroke bench) |
| Own `cpl-next-db` | exists (53 queries), small, fits wasm | no cancellation, no durability, 7 tests | **chosen**; gains durability, cancellation and counters |
| Check std from source, lazily by reachability only | no artifact format | `print(1)` still pulls the prelude and its impls; measured 0.7 s for declarations | **spike S-std-artifact** measures the floor of both |
| Persist every query on disk (rustc-style) | fast cold start for programs too | large complexity; programs are small | rejected for programs; used for std and libraries only |

## 10. Differences from prior designs and code

Compared after drafting with `handbook/design/next/incremental.md` (decided 2026-11-26, mostly
unbuilt) and `crates/cpl-next-db`.

| Prior | This draft before comparison | Decision |
|---|---|---|
| Spans item-relative; a separate `spans(ItemId)` query is all a blank line invalidates | item granularity, spans unspecified | adopt prior |
| `providers(name)` query replaces the "load more std and restart" loop | not mentioned | adopt |
| `summary(ItemId)`: lends and effects from the signature, so ownership is per item | ownership per item, no summary | adopt; ownership design must define it |
| Per-instance caching after link (`owned`, `optimized` keyed by `InstKey` + IR hash) | program-level queries monolithic | adopt; run/build latency after an edit depends on it |
| Each query returns its diagnostics with its answer; no span-overlap filtering | not specified | adopt |
| Whole-program steps never report an error the typing path did not | not specified | adopt; constrains own/link designs |
| Std answers in an on-disk store written on first use | std artifact embedded in the binary at build time | **open, spike S-std-artifact**: embedding avoids a multi-second first run (friend-run, first impression) and works in wasm with no disk, but costs binary and wasm size against `site.wasm-size`; disk store costs the first run. Likely: embed std, disk store for libraries |
| Store robustness: corrupt file never errors; deterministic encoding; no process-local handles in persisted values | not specified | adopt for both forms |
| "Measure after making std queries lazy before building the store" | spike | same intent; keep the ordering |
| No durability levels, cancellation, counters, memory budget, `salsa` option | present | keep mine |

Method note: the misses are all about identity and granularity below the item (spans,
instances). The stage 4 journey "type one character, trace every recomputed query" would have
found them; it is run for every design.
