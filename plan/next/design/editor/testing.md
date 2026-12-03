# Editor testing: how broken code and edge cases are kept right

> Status: draft for review (2026-12-03). Part of `README.md`. The editor is judged on broken,
> half-typed code; this is how every feature is tested there, and which numbers gate a change.

## 1. Layers

| Layer | What | Where | Gate |
|---|---|---|---|
| Golden cursor cases | a `.cp` file with `|` cursors and the expected answer per cursor, per feature | `tests/editor/<feature>/*.cp` | every case, every commit (`editor.golden`) |
| Recovery families | the edit states of `recovery.md` §3, one directory per state | `tests/recovery/` | every case, every commit |
| Mutants | every token-boundary prefix of the last fn and every single-token deletion, for the 200 longest corpus solutions | generated | no panic, every stage answers (`recover.mutants`), hover stability ≥ 95% (`recover.hover-stable`) |
| Edit replay | each of 30 corpus solutions typed character by character into one workspace, with the requests an editor sends at each keystroke (diagnostics, completion after `.`, signature help after `(`/`,`, hover on the previous identifier) | generated | no panic, no stale reply, budgets (`editor.replay`), completion recall (`api.complete-replay`) |
| Properties | `LineIndex` round trips; `apply(diff(a, b), a) == b`; rename round trip; fixes apply cleanly and remove their diagnostic | unit | every commit |
| Fuzz | random bytes and token mutations into `Server::handle` sequences (open, change with random ranges, every request at random positions, cancel) | `cargo fuzz` target `lsp_session`, nightly | no panic, no invariant break (versions, sorted tokens, ranges in bounds) |
| Transcripts | protocol-level JSON-RPC sessions | `tests/transcripts/` | every commit (`lsp.transcripts`) |
| Parity | every golden and transcript run natively and under wasm (`wasmtime`), outputs identical | CI | `lsp.wasm-agree` |
| Browser smoke | open the site, type an error, see it, fix it with the code action, complete after `.`, run | Playwright, gates the deploy | `site.smoke` |

## 2. Golden case format

```text
// feature: complete
fn main():
    let a = [3, 1, 2]
    a.so|
// expect: sort, sorted, sort_by ...   (first three, in order)
// expect-not: len                    (filtered by prefix in ranking, still present)
```

One file can hold several cursors (`|1`, `|2`), each with its `expect` line. Expectations are
checked by the case runner (`cpl-cases`), with `--bless` to rewrite them; a blessed change
shows in review as a diff of expectations, never of code.

## 3. Invariants checked on every answer, in every layer

- Every returned span lies in its file and on char boundaries.
- Same snapshot, same request: same answer (repeat each request twice, and once from a fresh
  workspace).
- Answers never reference a revision older than the request's.
- Semantic tokens are sorted and never overlap; outline children nest inside parents.
- No answer depends on whether earlier requests were made (warm vs cold workspace agree).
- The fixes a diagnostic offers parse after applying.

## 4. Edge-case catalogue

Kept in `tests/editor/EDGE.md` with one golden case each; review adds to it. Starting set:
empty file; file of only whitespace or comments; CRLF and CR-only files; astral characters
and combining marks in identifiers, strings and comments; tabs mixed with spaces; a cursor at
offset 0, at end of file, inside a string, inside a comment, between `\r` and `\n`; a
10 000-line file; a 2 000-character line; an unterminated string or block comment spanning
the rest of the file; deeply nested brackets (500 levels); an identifier shadowing a std item;
a local shadowing a fn; recursion and mutual recursion mid-edit; a generic fn with an
unfinished bound; a trait impl missing methods; a duplicate fn being typed; a `use` of a
module being renamed; a std name used before its `use` line is typed; paste of a whole
solution over the file; undo of that paste; two documents with the same basename.

## 5. Metrics recorded per commit

Mutant hover stability, completion recall and median rank, replay p50/p95 per request kind
natively and in wasm, the number of panics found by fuzzing (must be 0), recovery rate.
Each is a row in `plan/STATUS.md`; a drop beyond its noise band fails the commit like a
status row.
