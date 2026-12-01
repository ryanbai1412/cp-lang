# Migration plan (process step 5, draft)

> Early draft written before the planning process; stage 7 re-derives it. Do not execute steps from it.

Derived from `gap.md`. Each step closes only when `cargo xtask exit <step>`
passes. Ordered by: dependencies, then irreversible and risky first, then
what makes every later step cheaper. Sizes: S < half a day, M about a day,
L several days (Devin time).

| Step | Gap it closes | Depends on | Size | Risk | Exit check (`xtask exit <step>`) |
|---|---|---|---|---|---|
| m1 cruft | 57 unreferenced scripts; many-owner process; workflows that only serve the ratchet | - | S | low | no script is unreferenced; `handbook/process/` marked deprecated; workflows <= 6 |
| m2 baseline | no record of what works today | - | S | low | `plan/next/baseline.tsv` holds pass/fail per tool test and conformance case on today's main, from one background run |
| m3 cases | statuses split over passing.txt, wrong.tsv and lists; a 20-min runner | m2 | M | med | one status file; `xtask cases --changed` prints only verdicts that moved against the baseline; hot loop under 30 s |
| m4 api | cpl-next's facade lacks 23 names tools use, and `today::` types (103 uses) | m3 | L | high | `api` exports what tools need; an arch rule forbids tools from depending on cpl-next-* or old crates |
| m5 fmt | fmt reads the old tree (5 names) | - | S | low | cpl-fmt depends on cpl-next-syntax only; fmt use cases at baseline |
| m6 tools | cli, contest, doc, stress, lsp, lint read the old AST (321 uses) | m4 | L | high | per tool: no `cpl_syntax`/`today::`; its use-case tests at baseline, or each loss listed in `baseline.tsv` with a requirement id |
| m7 delete | old pipeline (about 210k lines), cpl-conform, old facade | m5, m6 | S | irreversible (git keeps it) | the crates are gone; arch forbids their names; `xtask req` passes |
| m8 phase 1 | every fact has one owner (`handbook/design/v2/12-reorder.md`): 757-761 in the walker (with both wip branches and keeps through `T`); lender-cell region, `min=` order and E0302 bugs; `fields` bounds (756); R7 legality per generic body, `own::after` only copies and drops | m3 | L | med | each 757-761 `gap` case flipped; every one-owner rule of design 01-06 has a mechanical check or a listed gap |
| m9 latency | `print(1) --check` 0.70 s vs 150 ms | m3 | M | med | bench `front.check-latency` under 150 ms; corpus check in budget |
| m10 shape | crate names differ from contracts; cpl-next holds a CLI, oracle and lists | m7 | M | low | crate names equal contract names; arch.toml derived from the contracts table |
| m11 checks | 56 requirements, 0 checks built | m3 | L | med | `xtask req` reports every requirement's check built and run |

m1, m2 and m5 have no dependencies and come first. m8 and m9 can run between
m6's tools when a port is blocked.

## Attack (step 6)

Pre-mortem: three weeks on, the migration failed. Likely causes and guards:

- The api becomes a second old facade (re-exported internals). Guard: m4's
  arch rule; tools see api types only.
- Lint's port stalls m7. Guard: lint may lose rules temporarily if each loss is
  listed with a requirement id; deletion waits only for listed, not zero, loss.
- The baseline is itself wrong (stale lists). Guard: m2 records today's actual
  verdicts, never the lists.
- Test time creeps past 5 min/hour. Guard: m3's changed-only runner; full runs
  in the background only.
- Agents re-add old patterns. Guard: arch rules for removed crates, size caps,
  `xtask req` in the hook.

Coverage: every gap in `gap.md` is a step above; every requirement reaches a
built check in m11. Constraints: no subagents; Ryan approved m7's deletion.
