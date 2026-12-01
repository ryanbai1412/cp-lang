# 5. The old pipeline

Status: findings plus a proposal for phase 2 order, 2026-11-30.

## What it looks like today

**Every user-facing tool runs on the old pipeline.** `cpl-cli`, `cpl-lsp`, `cpl-lint`,
`cpl-stress`, `cpl-wasm`, `cpl-contest`, `cpl-doc` and `cpl-conform` all depend on
`cpl-facade`, which depends on `cpl-check`, `cpl-ir`, `cpl-codegen` and `cpl-interp`. The new
pipeline (`cpl-next*`) is reached only through its own binary and tests. The LSP reads
`cpl-next-syntax` in three places (cost, outline, completion), nothing deeper.

| | Crates | Lines |
|---|---|---|
| Old compiler | `cpl-ir` 55.9k, `cpl-codegen` 55.2k, `cpl-check` 47.3k, `cpl-interp` 46.0k, `cpl-syntax` 16.5k, `cpl-facade` 2.8k | ~224k |
| Tools on it | `cpl-cli` 44.6k, `cpl-lint` 23.8k, `cpl-stress` 18.4k, `cpl-lsp` 18.3k, others | ~120k |
| New compiler | `cpl-next*`, 16 crates | ~92k |

## What that costs

- **Users get the old behavior.** The 83% conformance figure is the new pipeline's. What a
  contestant runs today is the old pipeline, and on 1,310 cases the two disagree about errors.
- **Every language change is two changes or a drift.** `Copy` and `fields` bounds will exist
  only in the new pipeline; the editor won't know them until the LSP moves.
- **Two mental models for every contributor and agent**, and two places a fix can wrongly land.

## Proposal: port the tools in order of what users touch

1. **`cpl-api`**, built from today's `cpl-next` driver and `facade.rs` (doc 07 of the v2 design).
2. **CLI run/build/test on `cpl-api`**, behind a flag, then the default once its parity suite is
   green (the conformance lists, plus the judge-style runs).
3. **LSP on `cpl-api`**, with the tool suites (hover everywhere, `.` completion, goto, prefixes,
   latency, CLI/editor diagnostic diff) as its gate. Your top priority after phase 1.
4. **Lint, stress, doc, wasm, contest.** Lint is the biggest (23.8k): its checks need to read
   `facts(item)` instead of old checker internals.
5. **Delete each old crate when its last user leaves**, not at the end. `cargo tree` in CI shows
   what still depends on it.

Gaps to close on the way: the 85 refused-unbuilt cases (features the new pipeline lacks) and any
old-only tool feature found during each port (each one becomes a `todo.md` item or a decision
to drop it).

## Estimate

Several sessions; mostly mechanical. The LSP port is the one with real design work (error
recovery, incremental answers), which is why it gets the tool suites.
