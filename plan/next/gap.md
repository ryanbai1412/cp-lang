# Today against the target (process step 3, in progress)

> Early draft written before the planning process; stage 5 rewrites it from the designs. Its measurements still hold; its conclusions are not decisions.

Measured 2026-11-30 on main 6eca8701b. Regenerate the counts with the commands
beside them; prose is interpretation.

## Requirements and use cases (`cargo xtask req`)

- 56 requirements: 0 checks built; every one has an owning contract (step 2).
- 189 product use cases: 161 supported, 21 partial, 6 gap, 1 non-goal.
- Use-case evidence by crate: cpl-cli 37, cpl-lsp 28, cpl-lint 20, cpl-stress 14,
  cpl-fmt 11, cpl-wasm 1. All of it is tool tests, which reach the compiler
  through cpl-facade, which runs the old pipeline. Those tests are the
  regression suite for the switch.

## How tools reach the old pipeline (the switch is not a flip)

`grep -rho '<path>::' crates/<tool>` counts, per tool:

| Tool | `cpl_facade::today::` (old checker types re-exported) | `cpl_syntax::` (old AST) | old check/ir/interp/codegen | `cpl_next_syntax::` |
|---|---|---|---|---|
| cpl-lint | 30 | 183 | 0 | 1 |
| cpl-lsp | 38 | 47 | 0 | 8 |
| cpl-stress | 8 | 56 | 0 | 0 |
| cpl-cli | 26 | 27 | 1 | 2 |
| cpl-doc | 0 | 7 | 0 | 1 |
| cpl-contest | 0 | 1 | 0 | 0 |
| cpl-conform | 0 | 0 | 64 | 2 |
| cpl-wasm | 1 | 0 | 1 | 0 |

- cpl-fmt depends only on cpl-syntax (old lossless tree?): it must move to
  cpl-next-syntax.
- lint is written over the old AST and checker types (`Analysis`, `Ty`,
  `Facts`): the biggest single port.
- cpl-next already has a contract-9 facade (`crates/cpl-next/src/facade.rs`,
  631 lines: Snapshot, Session, Program, diagnostics, ir) beside cpl-facade's
  (2,446 lines: plus cpp profiles, trace, replay, editor queries, library).

## Sizes (non-test Rust lines / test lines)

Old pipeline: cpl-syntax 16,474; cpl-check 44,462 / 2,847; cpl-ir 55,731;
cpl-interp 40,835 / 5,202; cpl-codegen 46,650 / 8,558; cpl-prover 7,610 / 2,218.
New pipeline: cpl-next-* 81,000 total, of which check 23,343, decls 14,487,
syntax 12,984, driver (cpl-next) 8,847 / 5,295.
Tools: cpl-lint 23,825; cpl-stress 16,247 / 2,192; cpl-cli 12,217 / 32,373;
cpl-lsp 9,952 / 8,300; cpl-conform 7,483; cpl-contest 7,373; cpl-fmt 3,752.

## Loop cost

- `print(1) --check`, optimized: 0.70 s / 255 MB (was 2.5 s / 817 MB). Of it,
  std declarations 0.48 s, std parse 0.06 s, std reads 0.04 s. Target 150 ms.
- `cargo xtask req`: 0.5 s. `cargo xtask arch`: under 2 min cold build.
- Focused lib tests (`cargo test -p cpl-next --lib -- <filters>`): 44 s, mostly build.

## Open for step 3

- keep / change / delete per crate, script and workflow (scripts: 138, about 60
  unreferenced; workflows: 13).
- status per requirement (met / partial / missing with evidence).

## Keep / change / delete (first pass)

Crates:

| Today | Verdict | Why |
|---|---|---|
| cpl-syntax, cpl-check, cpl-ir, cpl-interp, cpl-codegen, cpl-prover | delete | replaced by cpl-next-*; Ryan approved deleting before phase 1 ends |
| cpl-next-* stage crates | keep, rename to contract names once the old crates are gone | they match the contracts |
| cpl-next (driver) | change | holds a CLI, trace, oracle binary, test lists and its own facade; depends up on cpl-facade, cpl-judge, cpl-conform. Becomes queries only |
| cpl-facade + cpl-contract | change into `api` | today re-exports old checker types (`today::`); cpl-next's facade.rs is the seed |
| cpl-prim + cpl-rt | merge into `ops` | one intrinsic table |
| cpl-fmt | change | uses only `cpl_syntax::{lex, parse_file, TokenKind, ParsedFile, files::collect}`: a small port to cpl-next-syntax |
| cpl-lint | change (largest port) | 183 old-AST refs, 30 old checker types |
| cpl-lsp, cpl-stress, cpl-cli, cpl-doc, cpl-contest | change | port from old AST / today:: to api |
| cpl-conform | delete after `cases` exists | a harness over the old pipeline (64 direct refs) |
| cpl-diag, cpl-json, cpl-config, cpl-env, cpl-judge, cpl-std, cpl-wait, cpl-corpus | keep | small single-owner support crates |
| cpl-wasm | keep, rebuild on api | |

Scripts: 138, of which 57 are referenced by no workflow, xtask, hook, crate or
other script: delete them. Most of the rest serve full.yml (938 lines) and the
ratchet; they go when their workflow goes, unless they prove a requirement.

Workflows (13): ci.yml (fmt, clippy, xtask arch/test, nextest) is the base of
the target CI tier. full.yml (938 lines), ci-slow, dreams, verdicts,
debugger-loop, writable-from-docs, acceptance, bin are candidates to delete or
fold into one nightly. release, site, os, jetbrains keep (release.platforms,
site.playground).

## Spike: what the switch needs from cpl-next's facade (step 4)

Of the 36 top-level `cpl_facade::` names tools use, cpl-next's facade has 13
(Checks, Definition, Hover, Layer, Outcome, Program, Root, RunInput, Session,
Snapshot, Trap, World, Typed via cpl-contract). Missing 23: run control
(Job, Limits, Stop, CANCELLED, OUT_OF_TIME, Request), trace and replay
(TraceConfig, Recording, Call, Change, Live, Step, Divergence, Checkpoint(s)),
C++ profiles and size (Profile, Part, Size, SizeBar, Choices,
JUDGE_DECORATORS), std listing (Std, COMPONENTS). Name match only; signatures
not yet compared. On top: 103 `today::` uses and 321 `cpl_syntax::` uses in
tools (table above).

Process: one person (Ryan) and one agent (me). `handbook/process/` stays,
marked deprecated (Ryan, 2026-11-30); lanes, lane queues and signoff scripts
and workflows go. Kept: one decision log (`plan/next/log.md`, later `decisions.md`)
and the mechanical checks.

## Spike: phase-1 WIP branches (step 4)

| Branch | Ahead / behind main | Size | Verdict |
|---|---|---|---|
| own-keeps-plain | 1 / 7 | 8 files, +103 -13 | fold in: three ownership fixes; its keep half is superseded by the per-type-parameter keep fix (handoff) |
| copy-std-wip | 1 / 7 | 26 files, +233 -86 | fold in after keeps: the `T: Copy` std rewrite, moved about 58 cases |
| views-wip | 8 / 5,440 | 21 files | delete: a week stale, superseded |
| slice-stage-a-wip | 1 / 3,011 | 23 files | delete: stale; reread for the idea only |
| poly-rec-e0319-wip | 1 / 7,518 | 3 files | delete: 13 lines, redo if E0319 is wanted |

Phase 1 is therefore small in code and gated on evidence: both live branches
are one commit each, and the open cause (keeps through `T`) has a written fix.
