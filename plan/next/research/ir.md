# Research: IR, lower, link, opt

## Owes

- `lang.std-ordinary` (no stage branches on std names), `cpp.speed`, `engine.local-speed`,
  `cost.visible` (facts flow to explain), `eng.guardrails` (purity, dependency edges).
- Contracts 4–6 (handbook/design/next/contracts/04..06).

## Today

| Crate | Lines | Tests (`#[test]`) | Role (crate doc) |
|---|---|---|---|
| `cpl-next-ir` | 4,132 | 25 | types every layer shares; generic and canonical IR; linked program; op meanings |
| `cpl-next-lower` | 2,008 (lib.rs 1,949) | 0 | typed tree -> generic IR, "no inference, no solver, no lookup" |
| `cpl-next-link` | 3,596 (lib.rs 1,993) | 1 | generic IR -> instances; function-value sets from the whole program |
| `cpl-next-opt` | 885 | 3 | canonical -> optimized: checks proved away (`facts.rs` 561), scalar globals to locals, flag folding, temp forwarding |

- **One IR type, stage-indexed** by `IrStage` (`cpl-next-ir/src/ir.rs:87`; implemented for `Ty`
  generic and `prog::CTy` canonical). Not separate data types per stage.
- **Verifiers exist:** `cpl-next-ir/src/verify.rs` (598 lines, 312 lines of tests) checks each
  stage's promises and "runs after every stage in a debug build, which the programs test runs".
  Called from lower (`lower/src/lib.rs:174 verify::all(.., Stage::Generic ..)`), own
  (`inst/after.rs:8`), the driver (`cpl-next/src/lib.rs:1188`) and the engine
  (`engine/src/exec.rs:180`).
- Facts used by opt live in `opt/facts.rs`, not in check: range facts are recomputed on IR.
- **Driver glue holds pipeline logic:** `cpl-next/src/lib.rs` (1,684 lines) wires
  front/back/canonical/compile and also computes std-unchecked reports, item tables, types for
  hover (`types`, `units`, `items`); `linked.rs` (1,019) runs ownership marking. The driver is
  14k lines including tests (`tests.rs` 2,127, over its arch cap of 1,200 by allowlist).
- Old pipeline for comparison (frozen, `arch.toml [group.old]`): cpl-syntax 16.5k, cpl-check
  47.3k, cpl-ir 55.9k, cpl-interp 46.0k, cpl-codegen 55.2k, cpl-prover 9.8k, cpl-rt 0.4k =
  231k lines. The new compiler stack (syntax..opt, interp, engine, cpp, driver, db) is about 92k.

## Measured

- Stage time per program: not measured separately. `print(1)` whole check is 0.8–1.0 s and
  dominated by std declarations (items note).
- link: 34 non-pass status rows reject in `link:` (32 wrong-reject, 2 wrong-error).

## Defects

1. lower has 0 unit tests and link 1: both rely on whole-pipeline cases plus verifiers.
2. `lower` and `link` lib.rs files sit at about 2,000 lines each; little internal structure.
3. Facts are computed in opt (IR) while `cost.visible` needs them at hover/explain time on the
   typed tree: two possible owners of "what is proven".
4. The driver does analysis (std-unchecked, items/types tables) that belongs to stages or the
   API.

## Decisions

- Function-value sets decided at link (round 5): holds; needs whole program, so link is the
  first non-incremental stage. Matters for `front.check-latency`: check must not need link.
- Executable stage contracts (verify): holds; keep and make them part of the case runner.
- Reference interpreter over canonical IR, engine over optimized IR, compared on every case:
  holds (`opt` doc, `engine` doc).

## Questions for design

1. Facts ownership: one facts component on the typed tree that opt consumes, or opt-only
   facts plus a separate explain analysis.
2. Whether lend legality (R7) moves before lower, so lower/link/opt carry no diagnostics.
3. Stage-level test harness: IR text in, IR text out (snapshot), to test lower/link/opt
   without the front end.
4. What `link` costs on a big program; whether incremental link is needed for LSP or only
   check is on the keystroke path.
