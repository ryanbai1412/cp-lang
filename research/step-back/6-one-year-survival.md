# 6. Will the post-phase-1 code last a year?

Status: estimate, 2026-11-30. "Last" means no architecture-level rewrite of that part: local
rewrites, new features and file splits don't count.

## Estimate by part

| Part | Chance it lasts | What would force a rewrite |
|---|---|---|
| Crate layering, query database, pure stages | ~85% | Editor latency needing finer-grained queries than per item |
| Front end (syntax, decls) | ~80% | LSP error recovery: mid-edit code must still parse into useful items |
| Checker | ~75% | The signature changes (`Copy`, `fields` bounds) done as patches instead of a clean rule |
| IR and backends | ~65% | Performance work needing analyses the IR can't carry (aliasing and range facts, loop forms) |
| Ownership as it stands | ~40% | Doc 1: two walkers, mixed judge/plan jobs, false positives |
| **Overall** | **~65%** | **~80% if ownership is split (doc 1) within phase 1** |

## Why not higher

- **Ownership** is the one part I'd already rewrite today.
- **Performance hasn't stressed the new IR yet.** The new C++ backend is 1.6k lines against the
  old codegen's 55k. "Speed of hand-written C++" is the product promise, and the IR will meet it
  once real perf work starts. I expect extensions, but maybe a reshape.
- **The LSP hasn't stressed the front end yet.** Hover and completion on half-typed code need
  error recovery and stable item identity across edits.

## What raises the odds

1. Split ownership (doc 1) before declaring phase 1 done.
2. Tool suites as the gate for each port (doc 5): they test the API the way the editor uses it.
3. Port the CLI and LSP early in phase 2, so real use hits `cpl-api` soon.
4. The spec lint for instance-shaped rules (doc 4).
5. A perf smoke suite on the new backend early, so IR pressure shows up while it's cheap to fix.

## Leading indicators to watch

- `arch-allow.toml` counts: 82 allowlisted entries today, 21 files over the size cap; they
  should only fall.
- Fixes that touch more than one layer: each one means an ownership rule is unclear.
- Facade disagreements: 1,310 cases today; they should reach 0 by the end of phase 2.
- Time to land a typical change: it should fall after phase 2, not rise.
