# 00. What the architecture must deliver

The product is in `handbook/product/` (vision, journeys J1–J10, milestones
M1/M2). This page turns it into requirements on the compiler's shape. Each
requirement names the mechanism in this directory that meets it, so a reader
can check that no journey is left without an owner.

## Requirements, by journey

| Journey | What the user does | What the architecture must provide | Met by |
|---|---|---|---|
| J1 discover | tries CPL in the browser | the whole front end, the reference interpreter and the C++ emitter compile to wasm32 with no threads, files or clock | layer purity (01, rule P1); `cpl-wasm` over `cpl-facade` |
| J2 learn | runs doc examples, reads lints and hints | one diagnostic type with fixes and doc links; doc snippets run through the same `Session` | `Diag` (07); doc-snippet suite (09) |
| J3 install | one binary, editors work at once | one binary holds CLI + LSP; no external toolchain except g++ for `cpl build --check` | `cpl-cli` (07) |
| J4 contests | imports samples, organizes workspaces | tools read problem packages and `cp.toml` through `cpl-config`/`cpl-contest`; the compiler sees only the `Snapshot` | snapshot inputs (02) |
| J5 write and revise | edits broken code, gets completion, one error per mistake | per-item queries with early cutoff, error recovery in the parser, poisoned subtrees that say nothing more, hover/complete from the checker's typed tree | 02 incrementality, 03 poisoning |
| J6 run and test | `cpl run` runs samples, custom checkers, interactive peers, `@test` fns | entries are roles (`main`, `@test`, `@alt`, `@check`, `@interactor`); one `Program` runs any entry on any backend with `RunInput` and `Peer` | 05 roots, 06 `RunInput` |
| J7 debug | stress brute vs fast, shrink, trace, time-travel, edit-rerun | one event stream, identical across backends; `Recording` replays; input schema from the program's reads for generators; deterministic runs | 06 events; 05 determinism |
| J8 performance | `cpl explain`: bounds, memory, widths, copies; proven vs estimated | facts with provenance (`Proved` vs `Estimated` vs `Unknown`) produced by `opt`, attached to `SourceId`s, read by tools | 05 facts |
| J9 submit | `cpl build -c`: one self-contained C++17 file per judge profile | the emitter reads only `Optimized` + `JudgeProfile`; output is byte-deterministic; size limit checked | 06 C++ |
| J10 libraries | own and shared libraries with std's powers, pinned versions | libraries are modules found through `cp.toml`; no std privilege; the compiler version and std hash are part of `BuildKey` | rule 4; 02 `BuildKey` |

## Contexts the shape must survive

- **Live contest:** `cpl run` of a 200-line file returns samples in
  under 300 ms warm, offline. That bounds the front end (per-item caching)
  and pushes the engine, not the reference interpreter, onto the run path.
- **Unusual problems:** multitest, interactive, nonunique output, graders.
  All are entry roles plus `RunInput` shapes; none is a special case in a
  layer.
- **Failure paths:** a program the compiler cannot yet handle is an
  `Unbuilt` refusal with a location, never a user error code and never a
  silent acceptance. A crash in the compiler is a `CompilerBug` outcome
  with the instance it happened in.

## Quality bars the architecture is judged by (from M2)

| Bar | Target | Why it constrains architecture |
|---|---|---|
| Engine vs C++ agreement | every corpus case, byte-equal output and same first failing check | backends may not decide semantics (rule 5) |
| Engine speed | within 5x of `-O2` C++ on the corpus median | engine compiles `Optimized`, a register VM, not a tree walker |
| Edit latency | keystroke to diagnostics p95 < 50 ms on a 500-line file | per-item queries; no whole-program pass on the typing path |
| Cold check | 200-line file with std, < 150 ms | std's signatures and bodies are cached on disk per compiler version (02) |
| C++ output | < 32 KB typical, deterministic bytes | emitter reads a program where unreachable std is gone |
| CI | fast tier < 8 min wall, local fast gate < 60 s | 09 |

## Non-goals for the next year

- No full package manager: libraries come from paths or git revisions
  pinned in `cp.toml`.
- No parallel query execution inside one database. The database is
  `Sync`-safe so this can come later, but no layer may rely on it.
- No second user-facing backend (LLVM, native). The engine and C++ cover
  local runs and submission.
- No macro system. Synthesized items (derives, memo) are produced by
  `decls` from declared roles.
- No salsa migration. Our `cpl-next-db` is 1.2k lines, already has
  cycle fixpoints with a declared bottom and early cutoff; it stays.

## What "done" means

The end state and its numbers are in [10-plan.md](10-plan.md#end-state). In
short: the old pipeline crates are deleted, every tool is on `cpl-facade`
backed by `cpl-next`, the crate graph check and the rule checks in
[08-enforcement.md](08-enforcement.md) have empty allowlists, and the local
fast gate is under 60 s.
