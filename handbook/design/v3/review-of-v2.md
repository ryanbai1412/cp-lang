# Review of the v2 architecture and plan

Reviewed 2026-11-30 against `handbook/design/v2/` (00–11, as amended), `arch.toml`,
`arch-allow.toml`, `xtask/`, the hooks, `.github/workflows/` and the `cpl-next*`
sources at `0fc02f43d`. Verdict first, then each finding with its evidence and
what v3 does about it.

## Verdict

v2's compiler design is right in its bones and v3 keeps them: pure layers over
`*Inputs` traits, the database only in the driver, by-value ordered identity,
one staged IR read by sibling backends, a shrink-only allowlist, one
conformance status file. The amendments (V2-A1…P7) fixed real holes.

What is wrong is mostly **around** the compiler, not in it:

1. Its enforcement leans on regex token scans where real compiler and clippy
   checks exist, and it has no check at all for its most important rule ("the
   driver makes no semantic decisions").
2. It keeps the process apparatus it says it is replacing (the debt ratchet in
   CI, 16 workflows, a 1,053-line `ci.yml`, priority-tuned nextest overrides)
   alive for the whole migration, so the dev loop stays slow until step 7.
3. Its sequence does structure first and the switch last, so the 230 k-line old
   pipeline ships, and every tool keeps two paths, for the longest possible
   time.
4. Std is still embedded by a `build.rs` inside a layer crate, which reads the
   file system: the cause of the stale-std bug class and a purity hole.

None of these needs a redesign. All four need a different order and a
different kind of check.

## Findings

### F1. The driver rule has no check (severity: high)

v2 rule 2 says layers are pure and the driver only wires queries. The only
mechanical check is `driver-surface`, which counts the driver's `pub` items.
Today the driver is the largest semantic crate in practice: `cpl-next/src/lib.rs`
is 1,725 lines and holds reachability (`Reached`, 260 lines), the front/back
orchestration with its own diagnostics filtering (`front`, `back`,
`said_alone`, `decided`), std-unchecked accounting, and unit/table printing.
Every shortcut an agent takes under time pressure will land here, because the
driver can see everything.

**v3:** `driver-thin` (reference R-D1, R-D2): driver functions ≤ 40 lines and no
path naming a layer node kind (`TK::`, `EK::`, `Stmt::`, `Rv::`, `Ty::` …) in
driver code. Reachability moves to link, the diagnostic de-duplication moves to
check (it is the checker's rule about which message wins), printing moves to
the layers' `Debug`/`print` modules.

### F2. Purity is checked by token scan (high)

`purity` greps layer sources for `std::fs`, `Instant`, `println!` … A rename,
a `use std::fs as f;`, a macro, or a method on an imported type defeats it, and
`cpl-next-decls/src/modules.rs` reads directories today. Clippy already has the
exact tools: `disallowed-methods`/`disallowed-types` in a per-crate
`clippy.toml`, and `print_stdout`, `print_stderr`, `dbg_macro`, `exit` lints.
They resolve paths, so aliasing does not escape them.

**v3:** every layer crate denies those lints in `[lints]` and carries a
`clippy.toml` banning `std::fs::*`, `std::env::*`, `std::process::*`,
`std::time::{Instant,SystemTime}::now`, `std::thread::spawn` and
`std::collections::{HashMap,HashSet}` in answer-producing crates (R-P1…R-P4).
The xtask scan stays only as a fast pre-commit approximation.

### F3. `no-name-gates` and `one-owner` are regex rules with high false-positive cost (medium)

A regex that flags `== "len"` and also every test fixture teaches agents to
paste allowlist rows. The ownership rule is better expressed by making the
owned fact's constructor `pub(crate)` in its owner: `ImplRef`, `FnSet`, `Mode`,
`Removed`, `Verdict`. Then a second selector cannot compile.

**v3:** ownership by visibility first (R-O1); the name-gate scan is kept but
limited to non-test code after the parser and before the backends, where it
has no legitimate hits (R-S2).

### F4. The debt ratchet survives in CI (high, process)

V2-E9 keeps `scripts/debt-ratchet.py` (8.6 k lines, 272 counters, HMAC
signoffs, an `owner_approved` GitHub read) in CI "until each counter has an
arch rule or is deleted". In practice that is never: every agent still has to
understand it to land, and `ci-slow.yml` requires every counter at 0.

**v3:** delete it, `plan/signoffs*.toml`, `scripts/land.sh`, the culprit,
unstick, watchdog and commit-status workflows in the scaffold step. The
handful of counters that measured real things (file size, fn size, ignored
tests, hash order, old-pipeline imports) are already xtask rules.

### F5. CI is the old CI plus a new `arch` job (high, process)

`ci.yml` is 1,053 lines and 20 jobs; `gate` alone is a 28-part matrix
(16 `lists` shards, 5 `conform:diff` shards, `ratchet`, …) and `tests` is 16
time-dealt shards fed by `research/perf/ci-test-times.json`. v2 09 describes a
smaller CI but its plan rewrites the workflows only after the old lists are
gone. Until then a push costs ~45 runner jobs and flaky failures in parts no
change touched.

**v3:** replace now. Blocking tier (`ci.yml`): `static` (fmt, arch against the
base, clippy), `test` (nextest, 4 shards, `ci` profile), `conform` (4 shards
over `status.tsv` lists, interp + engine). Non-blocking tier (`full.yml`, on
main pushes and nightly): C++ agreement, old-pipeline suites while they exist,
editors, wasm, site, OS matrix. Everything else is deleted. (reference §CI)

### F6. Structure-first sequencing keeps two compilers for months (high, plan)

v2 10 orders: adopt → scaffold → front-end moves → IR/middle moves → backends
→ API → switch → delete. Each of steps 2–6 must keep `facade-disagreements.tsv`
(2,260 rows) and the old pipeline green. The product goal is one compiler;
the architecture only pays off once the old one is gone.

**v3:** strangler order. The facade gets a per-command switch
(`run`, `check`, `cpp`, `lsp`) to the new pipeline as soon as that command's
agreement suite passes; the old crates are frozen now (no edits except
deletion, `frozen` rule) and deleted per command. Structure moves that the
switch does not need wait until after it.

### F7. Std is built into a layer (medium, correctness)

`cpl-next-decls/build.rs` `include_str!`s every std file, and
`decls/src/modules.rs` reads directories with `std::fs`. Std edits then depend
on cargo's rerun detection across a shared target dir (stale-std bugs have
happened), and a layer has I/O.

**v3:** a `cpl-std` data crate (`pub static FILES: &[(&str, &str)]`, a content
hash) with the only `build.rs`. Binaries and test kits put it into the
`Snapshot`. Decls reads modules only through `DeclsInputs`.

### F8. Two "public" surfaces (medium)

`cpl-next` exports `facade::{Session, Snapshot, Program}` and also `Diag`,
`Item`, `Type`, `Unit`, `IrStage`, `Form`, `linked::*` queries, `interact`,
`trace`. V2-A15 makes `cpl-facade` `pub use cpl_next::api`. That keeps the
surface but doesn't shrink it: the queries stay `pub`.

**v3:** `cpl-api` is a distinct crate holding the public types and the
`Session` impl; the driver's queries are `pub(crate)`. Tools depend on
`cpl-api` only; `cpl-facade` becomes that crate when the old pipeline goes.

### F9. Ranks are good; sixteen compiler crates are fine (low)

The rank table is the best part of the enforcement. Merging `cpl-diag` into
`cpl-next-base` and `cpl-next-ty` into a `cpl-types` crate later is cosmetic.
Keep.

### F10. Budgets are written but not printed (medium, process)

v2 09 sets pre-commit < 3 s, local gate < 60 s, fast CI < 8 min, but no tool
reports its own time against the budget, so budgets rot. **v3:** each xtask
command prints `took Xs (budget Ys)` and CI's summary prints job wall-clock
against budget; blowing one is a `ci:` bug.

### F11. Testing tiers lack a snapshot tier (medium)

IR, ownership decisions, diagnostics and C++ output are tested through whole
programs (`programs.rs`, ~70 min locally for the full list) or hand
assertions. A blessable snapshot tier (`tests/snap/<case>.cp` → `.ir`,
`.own`, `.diag`, `.cpp` expected files, `UPDATE=1` to bless, diff shown in
review) is the fastest way to see what a change did, and it is what makes
"run the 200 tests near your change" possible.

**v3:** `cpl-testkit::snap` (≈150 lines, no new dependency) and per-layer
snapshot dirs (R-T3).

### F12. Things v2 gets right that v3 keeps verbatim

Identity and invalidation (02, V2-A1, A12), written vs inferred facts (A2),
constants keyed by `ConstKey` (A4), build settings by value (A5), cycles as
diagnostics (A6), intrinsic fields split by consumer (A7), interp on both
stages (A10), one std key space (A11), `Show`-formatted user values (A16),
testkit only in dev-deps (A17), the ranked crate graph (01), the event stream
(06).
