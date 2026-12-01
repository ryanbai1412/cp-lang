# 10. Migration plan and end state

Each step is a series of small commits, each green on its own; each step's
exit is a number a command prints. Order: first make the loop fast and the
rules mechanical (every later commit is cheaper and guarded), then the
boundaries the traits reveal, then the moves, then the switch. Moving types
into new crates comes *after* the input traits, because a layer's trait is
what says which crate each type belongs in.

## Where we are (stock-take, 2026-11-30)

Phase 1 (`handbook/design/next/structure.md`, W1–W14) is partly done. What
is true on main today, with the evidence:

| Item | State | Evidence |
|---|---|---|
| W12 by-value ids | done | `FnId(ItemNo)`, `ItemNo` = hash of `ItemKey` (`cpl-next-ir/src/ids.rs`) |
| W2/W3 keyed answers | done for bodies, instances, context copies, top level, constants | `check: answer the top level as a BodyAnswer`, `check: work out constants as keyed answers, delete the evaluator` |
| independence test | exists | `check: test that each body answered alone is its whole-program answer` |
| W7 one driver | partial | `cpl-next/src/consts.rs` (537 lines) still drives constants beside `front()`/`back()` |
| layers over input traits | partial | `check::Keyed`, `check::Consts`, `link::Inputs` exist; `decls` and `db` still depend on the database and on IR |
| front end free of IR | no | `cpl-next-check`, `cpl-next-decls`, `cpl-next-db` depend on `cpl-next-ir` (`arch-allow.toml [arch-deps]`) |
| one API | no | `cpl_next::{facade, interact, linked, trace}` + `pub struct`s in a 1.7k-line `lib.rs`, and `cpl-facade` on the old pipeline |
| tools on one API | no | ~80 tool files call `cpl_syntax::` directly |
| fast gate tests cpl-next | no | nextest `fast` excludes cpl-next's tests (each re-checks std) |
| CI | heavy | `ci.yml` 1k+ lines, 19 jobs; 16 workflows; `debt-ratchet.py` 8.6k lines |
| static arch rules | done | `cargo xtask arch` (1.5 s), `arch.toml`, `arch-allow.toml` |

## Step 1: a loop that tests the new compiler in under a minute

1. `cpl-next-testkit` (dev-only, rank 11): `warm()` checks std once per
   process and hands out forks; port `cpl-next`'s unit tests to it.
2. nextest `fast` profile includes `cpl-next --lib` and a conformance
   smoke sample; `xtask check` stays ≤ 60 s warm.
3. Hooks as 09 (pre-commit ≤ 3 s; no pre-push).
4. `ci.yml` rewritten to three jobs (`static`, `test` sharded, `conform`
   sharded) with the soundness rule blocking; product workflows folded
   into `full.yml`; process workflows deleted.
5. Delete `debt-ratchet.py`, signoffs, `land.sh`, `check.sh` and the
   scripts only they used, once the new `ci.yml` is green on main.
- **Exit:** `time cargo xtask check` < 60 s warm and runs cpl-next unit
  tests; `ls .github/workflows` = ci, full, release, site;
  `ls scripts/debt-ratchet.py scripts/land.sh` fails.

## Step 2: one API

1. Create `cpl_next::api`; move `facade`, `interact`, `linked`, `trace`
   and the public structs of `lib.rs` behind it; `lib.rs` = `pub mod api;`.
2. Split `lib.rs` (1.7k) into driver modules: `front`, `back`, `reach`,
   `said`, `unit`.
- **Exit:** `[driver-surface]` empty; no `cpl-next/src/*.rs` > 1,200 lines.

## Step 3: layers over input traits (02)

1. `decls`: move `queries.rs` and module loading's database reads into
   the driver; define `DeclInputs`; drop `cpl-next-db`, `cpl-config`.
2. `check`: fold `Keyed` + `Consts` into one `BodyInputs`; drop `cpl-next-db`.
3. `lower`, `link`, `own`: their `*Inputs` traits; drop `cpl-next-decls`
   from link and own, `cpl-next-syntax` from lower.
4. `db`: move compiler-specific inputs (files, std reads) to the driver;
   `cpl-next-db` depends on nothing.
- **Exit:** no rank 1–10 crate depends on `cpl-next-db`;
  `cargo tree -p cpl-next-db` has no workspace deps.

## Step 4: crates the traits asked for (01)

1. `cpl-next-base`: ids, msgs, build settings out of `cpl-next-ir`.
2. `cpl-next-ty`: `Ty`, `CTy`, handles (by value), `Intr` table row.
   After this `check`/`decls` drop `cpl-next-ir`.
3. `cpl-next-opt`: facts, canonical rewrites, events, optimizations.
- **Exit:** `[arch-deps]` and `[shims]` empty.

## Step 5: semantics left from Phase 1 (03, 05)

1. Constants through the ordinary pipeline; delete `consts.rs`.
2. Instance discovery and fn-value set closure only in link; ownership
   decisions only in own; remove what remains of them from check.
3. Range `for` through the `Iter` role; operators through trait roles.
4. Link growth detection replaces the instance cap.
- **Exit:** `rg "of_program|MAX_INST|iteration cap" crates/cpl-next*` empty;
  `[no-name-gates]` empty; independence + determinism suites pass.

## Step 6: correctness backlog

Product work under the architecture, guided by the milestone scenario:
drive `status.tsv` toward all `ok`. Runs in parallel with 7–9.

## Step 7: port the tools (07)

Per tool, in order of risk: fmt, doc (syntax only) → lint (syntax rules
on `cpl-next-syntax`, semantic rules on `api`) → lsp → cli → stress →
contest → wasm. Each with a parity suite (old vs new output on the
corpus) that must pass before the tool's old-pipeline edge is removed.
`cpl-conform` runs on `api`.
- **Exit:** `cargo tree -p cpl-facade` and every tool contain no
  old-pipeline crate.

## Step 8: delete the old pipeline; Step 9: rename

Delete `cpl-syntax`, `cpl-check`, `cpl-ir`, `cpl-interp`, `cpl-codegen`,
`cpl-prover`; then `cpl-next-X` → `cpl-X` in one mechanical commit.

## End state

| Measure | Command | Target |
|---|---|---|
| Arch allowlist | `cargo xtask arch` | `arch-allow.toml` empty |
| Crate graph | `cargo xtask arch` | exactly 01's edges |
| Old pipeline | `ls crates/` | gone |
| One API | `arch-deps` + `driver-surface` | tools name only `cpl-facade` + `cpl-syntax`; driver exports only `api` |
| Soundness | `status.tsv` | zero `mismatch` on accepted programs |
| Conformance | `xtask conform` | every case `ok` or a spec-documented refusal |
| Agreement | `full.yml` | interp = engine = C++ on every corpus case |
| Determinism | determinism suite | byte-identical |
| Local fast gate | `time cargo xtask check` | < 60 s warm, includes cpl-next tests |
| Hooks | `time git commit` | < 3 s |
| CI | `ci.yml` duration | < 10 min |
| Edit latency | LSP latency bench | p95 < 50 ms on a 500-line file |
| Process scripts | `wc -l scripts/*` | corpus/site tooling only |
