# plan/next: the migration to the target architecture

How the plan is made: [process.md](process.md). Each stage's output lives in one place:

| Stage | Output | State |
|---|---|---|
| 1 Requirements | [requirements.toml](requirements.toml) (authoritative, checked by `cargo xtask req`); [requirements.md](requirements.md) is the narrative it was written from | done |
| 2 Research | [research/](research/), one note per area, [summary](research/summary.md) | done |
| 3 Target design | [design/](design/): 20 component docs listed in [design/components.toml](design/components.toml); structure checked by `python3 plan/next/tools/design_grid.py` (0 empty cells); [architecture.md](architecture.md) is the old contracts table | structure done; objections and journeys for the 9 new docs next |
| 4 Validation | journeys, objections and spikes, in `validation/` | not started |
| 5 Gap and dispositions | [gap.md](gap.md) | early draft, rewritten at stage 5 |
| 6–7 Strategy and plan | [migration.md](migration.md), checked by `cargo xtask exit`; [end-state.md](end-state.md) | executing |
| 8 Attack | pre-mortem and audits, in `validation/` | not started |

The order of the remaining compiler-core work, with its evidence: [core-plan.md](core-plan.md).

Decisions and evidence, one line each: [log.md](log.md).
