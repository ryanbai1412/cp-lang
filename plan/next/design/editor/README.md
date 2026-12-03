# Editor design: api, language server, playground

> Status: reviewed (2026-12-03): five independent reviews folded in (`core.md`, `lsp.md`,
> `web.md`, `recovery.md`/`testing.md`, and a final pass over the set). A change found while
> building edits the document first. Budgets are requirements (`plan/next/requirements.toml`,
> `editor.*`); documents cite their ids and state no numbers of their own.

## Scope of the first release

On cp-lang.org: diagnostics (with fixes as code actions), hover, completion, signature help,
definition, references, document highlight, rename, formatting, semantic highlighting,
outline, folding, and running a program on the engine with its output or trap. The same
server runs natively (`cpl lsp`, stdio) and in the browser (Web Worker). Later, unchanged in
their designs: costs and layout in hover, inlay hints, code lenses, stress, trace/replay,
DAP, `run_many`, refactors, C++ in the playground, call hierarchy, workspace symbols.

## Build order (migration step p2.2a)

1. The checks of these documents written as failing cases (cursor goldens in the case runner).
2. Thinnest slice: `Workspace` + `diagnostics` -> `cpl-lsp` push diagnostics -> `cpl-wasm` ->
   site worker -> deployed, proving the whole path before features widen.
3. Widen feature by feature, each feature module with its goldens.

The editor features of the first cp-lang.org release, natively (`cpl lsp`) and in the browser,
answered by one in-process api over the compiler's queries. Builds on, and does not repeat:
`handbook/design/next/incremental.md` (layers, identity, early cutoff), `facade.md` (the
first front door), `plan/next/design/db.md` (queries, threads), `diagnostics.md`, `api.md`,
`lsp.md` and `web.md` (`plan/next/design/`), which these documents supersede.

| Document | Settles | Review angle |
|---|---|---|
| `core.md` | `Workspace`/`Snapshot`, revisions, what one keystroke recomputes (query by query, with costs), cancellation in `cpl-db` (memo validity per revision, the check at query boundaries, wasm), determinism, panics, the result types, `LineIndex`, the JSON schema and its versioning | durability; incrementality and cost |
| `recovery.md` | what each stage keeps from a broken file: parser `Missing`/`Error` nodes, items with broken signatures, bodies checked around `Ty::Error`, which facts an answer may read from a body that did not check, and the corpus of broken programs (prefixes, single-token mutants, mid-edit states) every feature is tested on | checker owner; editor user |
| `features/diagnostics.md` | stages and their order, one root cause per error, push timing (syntax first, then full), rule ids, fixes and their safety, the mapping from checker failures to messages, golden cases | diagnostics quality |
| `features/hover.md` | the node chosen at an offset, type text for generics, domains, views, closures and std items, docs, what broken code shows | LSP client on paper |
| `features/complete.md` | candidate sources (scope, members through traits and UFCS, std, keywords, snippets), the trigger contexts, filtering, ranking, edits and imports, broken-receiver behavior, the replay benchmark | LSP client on paper |
| `features/signature.md` | the call at an offset, overloads, generic instantiation in labels, closures and method calls, the active parameter | LSP client on paper |
| `features/navigation.md` | declaration, uses, highlights and rename: what a name resolves to (locals, fields, methods, trait items, std), rename safety and collisions, the round-trip checks | durability |
| `features/structure.md` | semantic token classes and legend, outline, folding, selection ranges, formatting | LSP client on paper |
| `features/run.md` | running on the engine: input, limits, output streaming, traps with spans, cancellation of a running program in one-threaded wasm | wasm and performance |
| `testing.md` | the test layers (golden cursor cases, recovery families, mutants, edit replay, properties, fuzz, transcripts, wasm parity, browser smoke), the invariants checked on every answer, the edge-case catalogue, the metrics that gate a commit | adversarial edge cases |
| `lsp.md` | the adapter: method table, capabilities, sync, encodings, scheduling, versions and stale replies, error codes, transcript tests | LSP client on paper |
| `web.md` | the worker, `handle(msg)`, std in the wasm, panics and restart, site integration, size and latency budgets with measurements, the deploy workflow and its smoke test | wasm and performance |

Every feature document has the same sections: semantics (with examples, including broken code),
the compiler facts it reads, edge cases, acceptance checks with their golden cases, budgets.
