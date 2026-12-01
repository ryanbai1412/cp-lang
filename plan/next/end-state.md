# End state after phases 1 and 2

Status: expected outcome, drafted 2026-12-01. "Expected" means the result if `migration.md`
runs as written; each claim names the check that will prove it. Numbers marked "target" are
not yet measured on the new layout.

## In one paragraph

There is one compiler and every tool uses it. The `cpl` binary, the language server, the
formatter, docs and the wasm build all call one in-process `api`, which calls one `driver`,
which wires pure stage crates: syntax -> items -> check -> lower -> own -> link -> opt ->
interp / engine / C++. The old pipeline (`cpl-syntax`, `cpl-check`, `cpl-ir`, `cpl-interp`,
`cpl-codegen`, `cpl-prover`, `cpl-facade`, `cpl-contract`, `cpl-conform`) is deleted, about
210k lines. Every case has one row per stage and config in one status file. Every commit is
checked in seconds for architecture, purity, sizes and ratchets. An agent that adds a language
form, a check or a crate edge either completes a table row or fails a check that names what is
missing.

## Repository shape

```
crates/
  base ty ops db                 vocabulary: ids, spans, types, intrinsics, query engine
  syntax items check own ir      front end and ownership, each pure, each with a `Cx` trait
  lower link opt                 IR passes; each output is verified
  interp engine cpp              backends behind one `Backend` / `Session` interface
  driver                         the only crate that implements every `Cx`; owns snapshots
  api api-edit api-run api-doc   the only surface tools may use; JSON schema lives here
  diag json config judge std     data crates
  cli contest lsp fmt lint stress doc wasm    tools: adapters over `api`
  cases                          one case format, one runner, writes tests/status.tsv
xtask/                           arch, purity, caps, ratchets, req, exit, cases --changed
tests/
  status.tsv                     case <TAB> stage <TAB> config <TAB> verdict <TAB> note
  debt.toml                      the only place a regression may live, each row expires
  cases/ ...                     conformance, regression, CLI transcripts, cursor cases
forms.toml                       one row per language and IR form, checked against the code
plan/next/                       requirements, checks, designs, migration (this folder)
```

Crate names are contract names (no `cpl-next-` prefix). Edges are exactly the table in
`architecture.md`; `arch.contracts` fails on any other.

## What a contestant sees (unchanged in scope, new underneath)

| Journey | Behaviour after phase 2 | Proved by |
|---|---|---|
| `cpl check/run/test d.cp` | same commands; runs on the engine, no C++ compiler needed | `test.cli-commands`, `case.no-cxx` |
| `cpl build` | C++ from the new pipeline; `print(1)` still over 32 KB (phase 3) | `case.conformance`, size ratchet |
| Editor: diagnostics, hover, completion, go to definition, rename, code actions | from the new pipeline; works on broken files | `corpus.broken-files`, `case.cursor`, `corpus.completion-replay`, `corpus.hover-types` |
| Hover cost facts | copies and costs from `own::copies` | `case.cost-facts` |
| `--json` on every command | one schema, add-only fields, old fixtures still parse | `test.json-schema` |
| Interactive and multitest problems | run on the engine | `case.multitest-interactive` |
| stress, lint, fmt, docs, playground | same features, re-plumbed onto `api`; redesign is phase 4 | their existing tests at baseline |
| `cpl migrate` | gone (Ryan, 2026-12-01) | - |

Editor answers equal the CLI's and the API's on the same snapshot (`case.agree`).

## What an agent sees

- **Hot loop under a minute.** `cargo xtask cases --changed` runs only cases reached by the
  edit (target < 30 s); a dev rebuild after a one-line edit stays < 20 s (`bench.loop`, today
  13-16 s). Full suites run in CI or the background.
- **Commit hook under 10 s**, blocking: crate edges, purity (no I/O, clocks or globals in
  stage crates), std-name ban in compiler crates, file and function caps, counted wildcard-arm
  allowlist that only shrinks, `forms.toml` sync, requirement links (`arch.*`, `req.linked`).
- **Per-commit ratchets.** Status verdicts, counters and allowlists compare each commit with
  its parent, so a batch cannot hide a regression (`ratchet.per-commit`). The only escape is
  a `tests/debt.toml` row with an owner and an expiry date (`ledger.expiry`).
- **CI: one blocking workflow under 10 minutes and one nightly** (`ci.wall`). A nightly failure
  opens a debt row automatically, so it cannot drift for months.
- **Adding a language form** = a `forms.toml` row; the check lists every stage still missing
  it; there are no `_ =>` arms on AST/IR enums to hide the gap.
- **Every requirement** in `requirements.toml` for phases 1-2 cites a built check
  (`req.linked`); `cargo xtask exit <step>` proves each migration step.

## Compiler guarantees

- Each stage is a pure function of its inputs through a `Cx` trait; only `driver` owns the
  database (`arch.purity`, `arch.contracts`).
- Typed IR stages `Generic -> Instance -> Canonical -> Owned -> Optimized`; a verifier runs
  after every pass on every case in the suite.
- Ownership is split: `own::check` judges legality once per generic item; `own::lower` makes
  copies and drops explicit per instance; the interpreter reads owned IR. Decisions 757-761
  are implemented (`case.ownership-rules`).
- Signatures depend on bodies only through `items::result_type(scc)` (omitted return types).
- An edit inside one body rechecks that body and, when its result type is inferred, its callers;
  the work counter proves it (`counter.edit-work`).
- No std item name appears in compiler source outside the role and intrinsic tables
  (`arch.std-names`).

## Test system

- One case format (header comments as today), one runner in `cases`, one status file in long
  format with explicit configs: `interp`, `engine`, `cpp:gcc13-O2`, debug and release.
- Every case that runs is compared across interp and engine; C++ joins in CI.
- Corpus-wide editor replays (completion at every token, hover at every name) and broken-file
  checks run against every corpus file.
- Suite time and slowest cases are reported per run; denominators (number of cases, files,
  positions) are append-only so a metric cannot improve by deleting inputs.
- The 7 hand-kept list files, the old conformance harness and the scripts nothing reaches are gone.

## Numbers (expected)

| Metric | Today | End of phase 2 | Goal (phase) |
|---|---|---|---|
| Compiler + tool source lines | ~298k (old 212k + new 86k) | target < 110k | - |
| Pipelines | 2 | 1 | - |
| Status files / list files | 1 WIP + 7 lists | 1 | - |
| Workflows | 12 | 2 (blocking, nightly) + release | - |
| Conformance pass rate (new pipeline) | 4,453 / 5,280 | at least as good; better is a ratchet | 100% (ongoing) |
| Cold `cpl check` on `print(1)` | 0.74 s | unchanged | 150 ms (3) |
| `print(1)` C++ size | 39.7 KB | unchanged | 32 KB (3) |
| Dev rebuild, one-line edit | 13-16 s | < 20 s | < 20 s |
| Commit hook | n/a | < 10 s | < 10 s |

## Not done at the end of phase 2

- Performance: precompiled std, cold start, C++ size and speed, engine internals (phase 3).
- Redesigns of trace/DAP, stress generation, fmt layout, lint rule format, wasm and site,
  judge profiles and releases (phase 4). Those tools work, re-plumbed, with their old
  internals.
- Any open conformance failures not in a debt row stay visible in `tests/status.tsv`.
