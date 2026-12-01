# Process for planning and running the migration

Draft, 2026-11-30 (Devin). The plan is derived from a measured gap between the
target and today, never written from intuition. Every step has one deliverable
and an exit check that is run, not argued.

## Planning (steps 1-6 produce `migration.md`)

| Step | Deliverable | Exit check |
|---|---|---|
| 1 Define done as checks | `requirements.toml`: atomic requirements, each with id, source doc, proof (test / bench / lint / gap) | every product doc maps to >= 1 id; every id has a proof kind; `xtask req` parses it |
| 2 Target structure as contracts | `architecture.md`: a contract per crate, tool and test suite (owns, inputs, outputs, deps, public surface) | every requirement id names exactly one component; no fact is computed by two components |
| 3 Measure today vs target | gap table: status (met / partial / missing, with evidence) per requirement; keep / change / delete per crate, script, workflow | no blank cells; generated mechanically where possible (`xtask req`, dependency and size scans) |
| 4 Spike the unknowns | time-boxed (<= a few hours each) experiments: std decl cost floor, what breaks on facade switch, state of the ownership WIP branches | every candidate step has a size and a risk |
| 5 Derive the plan | `migration.md`: each gap -> a step with deps, size, exit check; ordered by dependency, then irreversible/risky first, then what speeds every later step | `xtask exit <step>` exists for each step |
| 6 Attack the plan | pre-mortem; coverage (every requirement reached by a step); constraints (< 5 min/hour testing, no subagents) | Ryan approves the irreversible calls only |

## Executing (step 7)

Run steps in order. When a step's evidence contradicts an assumption, update
`migration.md` and `log.md` before continuing.

## Rules for every step

- Tests, hooks and CI cost < 5 min per hour: focused tests in the loop, full
  suites in the background.
- Code diverges from `architecture.md` only by editing it in the same commit.
- Guardrails are mechanical and fast.
- No subagents (Ryan): reviews are self-reviews against the requirements.
- `log.md` records decisions and evidence so any agent can resume.

## Decisions so far

- Ryan approved deleting the old pipeline before phase 1 finishes (it stays in
  git history), with a comprehensive test suite as the gate.
- Provisional order (to be re-derived in step 5): loop speed, phase-2 facade
  switch and old-pipeline deletion, phase-1 ownership, F1-F6 tool rebuild.

## Already done

- Requirements prose draft (`requirements.md`), architecture prose draft
  (`architecture.md`).
- Spike: std declarations in one pass instead of 39 re-merged groups, id maps
  without rehashing, std modules read in parallel: `print(1) --check` 2.5 s /
  817 MB -> 0.70 s / 255 MB (uncommitted). The grouped std path now runs only
  in tests and std body checking.
