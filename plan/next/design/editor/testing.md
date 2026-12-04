# Editor testing: how broken code and edge cases are kept right

> Status: draft for review (2026-12-03). Part of `README.md`. The editor is judged on broken,
> half-typed code; this is how every feature is tested there, and which numbers gate a change.

## 1. Layers

| Layer | What | Where | Gate |
|---|---|---|---|
| Golden cursor cases | a `.cp` file with `‸` cursors and the expected answer per cursor, per feature | `tests/editor/<feature>/*.cp` | every case, every commit (`case.cursor`) |
| Recovery families | the edit states of `recovery.md` §3, one directory per state | `tests/recovery/` | every case, every commit |
| Mutants | structured damage of the 200 longest corpus solutions (§1a), generated deterministically from `tests/mutations.toml` (corpus files read at its pinned commit, their hash, generator version, seed) | generated | §1a's rows |
| Edit replay | 30 corpus solutions typed into one workspace with real editor patterns (forward typing, auto-inserted closers, backspace runs, mid-file edits, paste then undo, comment toggle, block indent), sending hover, completion, signature help, diagnostics and tokens at each step, plus out-of-order cancels and old-version requests | generated | every step equals a fresh workspace (`corpus.edit-fresh`), no stale reply, query counts per step recorded (`counter.edit-work`), budgets |
| Properties | `LineIndex` round trips; `apply(diff(a, b), a) == b`; rename round trip; fixes apply cleanly and remove their diagnostic | unit | every commit |
| Fuzz | random bytes and token mutations into `Server::handle` sequences (open, change with random ranges, every request at random positions, cancel) | `cargo fuzz` target `lsp_session`, nightly | no panic, no invariant break (versions, sorted tokens, ranges in bounds) |
| Transcripts | protocol-level JSON-RPC sessions | `tests/transcripts/` | every commit (`test.lsp-protocol`) |
| Parity | every transcript run natively and under wasm (Node, `crates/cpl-wasm/tests/transcripts.mjs`), records identical byte for byte | CI | `lsp.wasm-agree` |
| Browser smoke | open the site, type an error, see it, fix it with the code action, complete after `.`, run | Playwright, gates the deploy | `smoke.playground` |

## 1a. Damage and its oracle

Damage kinds: one token deleted; a matched pair's opener or closer only; `:`, the `-` of
`->`, `=>`; an indent, dedent or newline; a statement keyword; inserted stray `.`, `(`,
`,`, `=`, a duplicate line, a tab, a lone `\r`, a non-ASCII char; swaps `=`↔`==`,
`:`↔`=`; keyword prefixes (`fn` → `f`); cuts mid-signature, mid-type-arguments,
mid-decorator, mid-`use`, mid-string-hole. Every identifier is queried, plus the damage
point and one position each side; intact answers are recorded once per seed. A failing file
is delta-debugged to a minimal golden in `tests/recovery/found/` (`--bless`).

| Row | Exact denominator | Gate |
|---|---|---|
| `recover.stable-cross-item` | identifiers in items whose signature dependencies exclude the damaged item | 100%, blocking |
| `recover.stable-before` | identifiers of the damaged item before the damage and not reading a binding it declares | 100%, blocking |
| `recover.stable-after` | all other identifiers, against the intact program with the damaged statement replaced by `todo` | ratcheted |
| `recover.no-internal` | panics and shown `E9999`s over the mutants and the prefix family; replay steps and fuzz inputs join when built | 0, blocking |
| `recover.no-internal.hidden` | `E9999`s the driver drops under other diagnostics, over the same inputs | ratcheted to 0 by check.md K3b, then blocking |
| `recover.cause-local` | each diagnostic the intact file lacks intersects the damaged statement (with its block and the header owning it; a parse error, the damaged item); an unresolved spelling gives one diagnostic per item (check.md 6.3) | 100%, blocking |
| `recover.missing-typed` | damage points whose `Missing` node exists and has a type | ratcheted |

## 1b. Hostile inputs

`perf.hostile-growth`: families nested closed brackets, nested unclosed brackets, an operator
chain, 10 000 lines each with an unclosed `(`, one string never closed over 10 000 lines; at
n = 1k, 2k, 4k each requires `t(2n)/t(n) ≤ 2.5` and an absolute ceiling per request. Review
4 measured 3 000 closed parens at 22.5 s and 1 000 unclosed `[` over 60 s (debug), so this
gates R6 of `recovery.md`. Fuzz fails any input slower than 1 s per KB.

## 2. Golden case format

```text
// feature: complete
fn main():
    let a = [3, 1, 2]
    a.so‸
// expect: sort, sorted, sort_by ...   (first three, in order)
// expect-not: len                    (filtered out by the prefix)
```

A cursor is `‸` (U+2038), since `|` is an operator. One file can hold several cursors
(`‸1`, `‸2`), each with its `expect 1`, `expect 2` line, and every
golden pins its full diagnostic list (`// expect-diags: E0103@3:14`, the `cpl-dev --check`
format with byte spans). Expectations are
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

## 5. Metrics and gates

Every row of this document is registered in `plan/next/checks.toml` now, `built = false`
with its oracle, so `req.linked` holds. Deterministic metrics (stability, completion
precision and recall, rank, cascade, internal count, query counts) have no noise band: any
regression fails, numerator and denominator ratcheted. Wall-clock metrics are p95 over 30
runs with a 10% band, nightly. Fuzz checks the golden invariants (§3), runs 5 minutes on
every change to syntax, check or api, and its minimized corpus runs on every commit. The
`E9999` count is a `plan/STATUS.md` row from day one.
