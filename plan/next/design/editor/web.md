# Web: the browser worker, the site and the deploy

> Status: draft for review (2026-12-03). Part of `README.md`. Folds in review 3 (wasm, site and
> performance, `c1d8f537`): its probe of today's driver in wasm is the baseline below.

## 1. Baseline (review 3 probe, 2026-12-03)

`cpl-driver` with std embedded, `wasm32-unknown-unknown`, opt-level z, LTO, abort on panic,
no wasm-opt, Node, 8-core x86; file `tests/v02-snapshot/egoi22p4/port.cp` (183 lines).

| | Native | Wasm |
|---|---|---|
| cold check, hello world | 1.1 s | 1.7 s |
| cold check, 183 lines | 1.7 s | 2.4 s |
| warm edit check, median | 468 ms | 670 ms |
| build and run, empty input | 19 ms | 59 ms |
| size raw / gzip | – | 7.37 MB / 2.02 MB |
| memory after a run | – | 222 MB |

So `editor.keystroke-latency` failed by 4× on a warm edit and the cause is reuse, not
wasm: native is already 468 ms. Two driver work items close it, both before the thin slice
widens:

- W1 **early cutoff per item**: an edit inside one fn body re-runs that body's `body` and
  `generic` queries and nothing else (items' signatures unchanged, so dependants keep their
  memos). Check `bench.keystroke` gates it.
- W2 **lazy std**: only modules reachable from the file's imports and the prelude are checked
  (cold hello world target: 300 ms native, 600 ms wasm).

Profile of one edit inside `main_solve` of that file (`cpl-dev perf FILE --edit EDITED`,
2026-12-03, native release, 520 ms in all):

| Query | Recomputed | Own time |
|---|---|---|
| `link program` (whole program) | 1 | 290 ms |
| `check body` | 140 of 140 | 101 ms |
| `lower lowered` | 128 | 64 ms |
| `own lends` | 6 | 29 ms |
| `decls` | 1 | 9 ms |

- The editor's `Full` never runs link or lowering (`features/diagnostics.md`), so 355 ms of
  this is today's facade building the whole program for diagnostics (`Session::diagnostics`
  calls `program`), not editor work.
- Every body is rechecked on any edit, even a trailing comment: `body` reads the whole file
  through `front::load` (the `Source` input, `parse(file)` and `decls(file)`, whose spans and
  text move with every edit). W1 is therefore `db.md`'s existing design (early cutoff, item-relative positions, lazy
  per-item loading), which the driver has not reached yet: a body check reads only its own item's syntax
  (`item(id)`), the signatures it uses, and position-free declarations, with spans relative to
  the item (`core.md` R1); `decls` stops holding anything an edit inside a body changes.
  `counter.edit-work` counts recomputed bodies per scripted edit (target: 1).

## 2. Test conditions for every budget

Node harness (`bench.wasm-editor`, in CI on every push): the `cpl-wasm` artifact, the 30
replay solutions of `testing.md` at 150–300 lines, recording cold start, keystroke-to-syntax
and keystroke-to-full p50/p95, size and peak memory. Browser budgets are the Node numbers
× 4 (Chrome 4× CPU throttling as the reference device), and the smoke test checks one of them
on real Chrome.

Budgets: requirements `editor.keystroke-latency`, `editor.hover-latency`,
`editor.complete-latency`, `editor.cold-start`, `editor.wasm-size` and `editor.memory`.

## 3. Workers

- **Language worker**: one dedicated Web Worker holding one `cpl-wasm` instance. The module
  imports nothing and exports plain functions over its memory (decision 792): `cpl_input(len)`
  for where to write one message, `cpl_handle()`, `cpl_tick()`, `cpl_idle()`, and
  `cpl_output_ptr/len()` for the JSON array of outgoing LSP messages (the `Server` of
  `lsp.md`, through its `messages` transport). Its loop: drain the inbox calling `handle` per message (the server
  merges queued `Apply` jobs; the worker does not coalesce, having no `LineIndex`), then
  `tick` while the inbox is empty and `idle()` is false. So cancellation and supersession act
  between ticks.
- **Run worker**: a second worker with its own instance, kept between runs and serving them
  one at a time, each as the next version of one document: a fresh instance checks std again
  (about 2 s), a kept one runs in milliseconds. Background warming starts after the first
  current diagnostics so the two workers don't compete to check std. An explicit Run starts immediately.
  The language worker never runs programs; diagnostics stay live during a run.
  Cancel: `terminate()` the run worker; a fresh one starts warming at once.
  The page sends it `didOpen` with the source and then `cpl/run` with the input; it has its
  own `Server` and builds itself (59 ms for 183 lines); `features/run.md` §2's wasm row is
  this worker.
- **Std**: embedded in the wasm (`cpl_std::TEXTS`, one artifact matching `cpl_std::hash`),
  never fetched; comments kept (they are hover and completion docs).

## 4. Panics and failure states

- Profile `[profile.wasm] inherits = "release", panic = "abort", opt-level = "z"`, with a
  panic hook that keeps the message in the module's memory (`cpl_panic_ptr/len()`), which the
  worker reads after the trap. The worker knows the message it was handling, and before each
  tick the module records the job's `{method, uri, version, id}` (`cpl_busy_ptr/len()`), so a
  trap in either names the `(method, uri, version)` that panicked, and the worker answers the
  request `id` it was on (if any) with a JSON-RPC `-32603` error, so the editor never waits on it.
- After a trap the page always creates a fresh instance and replays open documents.
- On replay the worker first sends `cpl/skip {textDocument: {uri, version}}` for the pair that panicked; the
  server answers that pair's jobs with an internal-error diagnostic instead of running them.
- A request that panicked is not retried at the same `(method, document version)`; after 3
  panics in a minute the worker stops restarting and the page shows a banner with the message
  and a report link.
- The page tells apart: load failure, panic, timeout, user cancel, stale reply
  (`ContentModified`, never shown).

## 5. Site integration

The playground and every code block use LSP over the language worker (`web/lib/lsp.ts`
keeps its fresh-worker replay and serialised requests). `code-editor.tsx` moves from
`check`/`lint` calls to pushed diagnostics. The browser transport sends incremental
`didChange`s (`lsp.ts` changes; tested both ways). First-release site methods:

| Site call today | First release |
|---|---|
| `check`, `lint` | pushed diagnostics |
| `run` with stdin (`runner.tsx`, `exercise.tsx`, `live-code.tsx`) | `cpl/run` on the run worker |
| `build` (the playground's Copy C++) | `cpl/build` on a run worker: `Snapshot::emit_cpp` for the file's judge, and its size against the source limit (decision 762) |
| `trace`, `stress`, `explain` | cut: their UI and the Trace smoke step are removed; back in release 2 over `ProgramApi` |

## 6. Deploy

`.github/workflows/site.yml`, recreated:

1. Runs when a CI run on main ends (`workflow_run`), on a half-hourly schedule, or by hand
   with a SHA. It deploys the newest main commit whose `site build` and `site browser tests`
   CI jobs passed (`scripts/site-deployable.sh`), so a red conformance shard elsewhere does not
   hold the site back, and a red site job always does (ci/R25).
2. Builds `cpl-wasm` (`cargo build --profile wasm`), `wasm-opt -Oz` (pinned), and checks
   `wasm.size` against §2's budget; the JS shim is hand-written (`crates/cpl-wasm/js/`).
3. Builds the site with content-hashed names for the JS shim and the wasm, long-lived cache
   headers, and `index.html` uncached, so a deploy never pairs new JS with old wasm.
4. `wrangler versions upload`, then the Playwright smoke test (`smoke.playground`) against the
   version's preview URL, then `wrangler versions deploy` to cp-lang.org. A failing smoke
   test leaves production untouched.
5. Secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` (present on the repo).

`smoke.playground`: load, type an error and see it within 2 s, apply its fix, complete after `.`,
run a program and cancel an infinite loop, check `crossOriginIsolated` is not required, and
get completion in a practice editor typed into while `cpl.wasm` still loads, and see an error typed
into a practice editor that focus alone started loading (a page fetches no wasm before focus).

## 7. Checks this adds to `plan/next/checks.toml`

`smoke.playground`, `site.wasm-pure` (structural: the wasm imports nothing),
`wasm.size`, `bench.wasm-editor`, `test.lsp-protocol`, `lsp.wasm-agree`, `api.schema-current`.
