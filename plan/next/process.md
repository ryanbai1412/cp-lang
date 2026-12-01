# Process: planning the migration

Status: draft 2, 2026-12-01. Replaces draft 1, which listed steps without saying why each
exists or how deep it must go; execution started before design as a result.

## 0. Standing principles (Ryan, 2026-12-01)

1. **Build for a year of heavy, many-agent work.** Judge every decision by its cost at 10x the
   features and 100x the commits. One owner per fact; small pure stages behind narrow typed
   interfaces; no god crates; no wildcard arms on IR/AST enums. A new feature is a row in a
   table (`forms.toml`) that a check completes. Interfaces that will grow get extension points
   now. Clean code is enforced by checks (edges, purity, caps, no shims, no dead code), never by
   trust. A design is unfinished while "the 50th agent adding the 50th feature must remember X".
2. **Evidence or it isn't true.** A number or "done" needs a measurement or a check in
   `checks.toml`. Every goal traces to a product doc, the spec or Ryan; none is invented.
3. **Generate, don't recall.** Designs and tests come from grids with no blank cells; design
   blind, then compare with today's code.
4. **One home per datum, machine-checked; failures stay visible.** Requirements, checks, phases
   and stages each live in one file. Ratchets compare every commit with its parent; the only
   escape is an expiring `tests/debt.toml` row; no gate is weakened to pass.
5. **Replace, then delete, behind a gate.** Nothing old goes until its replacement passes the same
   gate on the new pipeline; then it goes in the same change, with no shims (there are no users).
   Keep the loop under 5 minutes of tests and process per hour; stay in scope (phases 1-2).

## 1. How migrations like this fail

The process is derived from these. Each stage below exists to prevent the failures it names.

| Id | Failure | Symptom here if it happens |
|---|---|---|
| F1 | Target is vague, so it is designed during execution | Code shapes decided ad hoc; rework when the next tool needs something else |
| F2 | Target copies today's structure (path dependence) | New crates with old boundaries, old slop under new names |
| F3 | A requirement nobody owns | Discovered after the old pipeline is gone (e.g. trace replay, judge profiles) |
| F4 | Hidden coupling found mid-way | A "small" step stalls (the facade switch was 13 of 36 names) |
| F5 | Behaviour lost silently | Deletion passes because no test watched the feature |
| F6 | Long broken middle: two half-working systems | Every tool test red for weeks; no signal |
| F7 | Wasted work: porting or polishing what a later step deletes | Old tool tests ported, then rewritten |
| F8 | Slow loop makes every step expensive | 10 s per case, 20 min suites |
| F9 | New code born without guardrails | Agents reintroduce shims and duplicate facts while migrating |
| F10 | Plan rots: evidence changes, plan does not | Steps executed on stale assumptions |
| F11 | Ideas depend on prompting | The plan covers what someone thought of, not what the method finds |
| F12 | Process costs more than it saves | Planning documents nobody checks |


## Standing constraint: no compatibility

CP Lang has no users (Ryan, 2026-12-01). Nothing must stay compatible: no shims, deprecation
paths, migration tools or editions; CLI, config, std API, language and file formats change
whenever the design is better for it; old code is deleted, never kept beside the new. Strategy
choices (stage 6) are technical only.

## 2. The method used at every stage (against F2, F11)

- **Generate, don't recall.** Each stage enumerates its space with a grid (e.g. requirement ×
  component, consumer × interface, failure × input × oracle, artifact × disposition) and fills
  every cell, or writes why the cell is empty. A blank cell means the stage is not done.
- **Blind first, then compare.** Design from requirements and research facts; read prior
  designs and existing code only afterwards, and record each difference as adopt / reject with a
  reason. Prior art is an input to the comparison, never to the first draft.
- **Every claim cites a file or a measurement**, and every "must" becomes a check.
- **Depth bar per stage** (below) is a checklist the stage's output is reviewed against.

## 3. Stages

| # | Stage | Output | Prevents | Exit (checked) |
|---|---|---|---|---|
| 1 | Requirements | `requirements.toml` | F3 | every product doc and Ryan message maps to ids; `xtask req` passes |
| 2 | Research | `research/*.md`, `test-inventory.tsv` | F4, F5 | every requirement id cited; every claim cited; every test file listed |
| 3 | Target design | `design/*.md` | F1, F2, F9 | grids below complete; types and signatures written |
| 4 | Design validation | review sections in each design; `design/journeys.md`; spikes | F1, F4 | journeys trace with no unnamed hop; every objection answered or design changed; every load-bearing assumption measured |
| 5 | Gap and disposition | `gap.md` | F4, F5, F7 | every requirement has status + evidence; every crate, test file, script, workflow and doc has keep / change / rewrite / delete |
| 6 | Strategy | `strategy.md` | F6, F7 | per component: refactor in place / build beside and swap / rewrite / delete, with the gate that proves the swap |
| 7 | Plan | `migration.md` + `xtask exit` | F6, F8, F9 | every gap is reached by a step; every step has an exit check; state table complete |
| 8 | Attack | pre-mortem section; audits | all | each pre-mortem cause has a step or a trigger; constraints hold |
| 9 | Review with Ryan | message | F12 | Ryan approves designs and irreversible calls |
| 10 | Execute | commits, `log.md` | F10 | re-plan triggers below |

### Stage 3: target design, depth bar

One doc per component and one per cross-cutting concern (IR, query/incremental model,
diagnostics, api/JSON, testing, guardrails, std). Grids:

- **Requirement × component**: each requirement has exactly one component.
- **Consumer × need**: every consumer (CLI, LSP, wasm, fmt, lint, stress, trace, docs, tests)
  lists what it needs; each need maps to one interface. Interfaces are derived from consumers,
  not from today's facade.
- **Fact × owner**: every fact (types, spans, costs, input model, ...) is computed in one place.
- **Failure × mechanism**: per component, how it can be wrong, slow or misleading, and the
  invariant, verifier or test that catches it (the testing grid, `design/testing.md`).
- **Decision × alternatives**: each significant decision has at least two alternatives scored on
  stated criteria.

Each doc contains: responsibilities and non-responsibilities; public types and fn signatures;
data flow; invariants and their verifiers; error model; performance and memory budget with how
it is measured; tests (grid rows); alternatives rejected; differences from prior designs and
code, each adopted or rejected with a reason.

Exit check: `python3 plan/next/tools/design_grid.py` passes (every component in
`design/components.toml` has a doc with every required section filled, and every requirement's
component maps to one). Added after the first stage-3 pass declared itself done with the tool
layer squeezed into one 82-line doc: the requirement-ownership grid alone could not catch that.

### Stage 4: validation

- **Journeys**: J1–J10 traced through the designed interfaces, naming each call and the data it
  carries (e.g. keystroke → snapshot edit → which queries rerun → diagnostics). An unnamed hop
  is a design gap.
- **Adversarial review**: per doc, the three strongest objections, written as if by someone who
  wants it rejected; each answered or the design changes.
- **Spikes**: every assumption a design or the plan depends on and that is not yet measured
  (e.g. std interfaces persisted give < 150 ms check; checker restructuring can be done in
  slices; C++ size target reachable), time-boxed to hours, result recorded.

### Stage 6: strategy (decided before ordering)

Per component the swap strategy follows from three facts measured in stage 5: is there a gate
that proves equivalence, how coupled is it, how much of today's code survives. Global rules:

- Build the gate (baseline + tests that watch each feature) before changing what it watches.
- Guardrails for a component land before or with its new code, never after.
- At most one component is mid-swap at a time; nothing stays half-migrated across steps.
- Do not port what a later step rewrites; port tests whose oracle survives, drop ones that test
  old internals (decided per file in `gap.md`).

### Stage 7: plan

Each step: preconditions, change, exit check (runnable), size, risk, what it unblocks, rollback.
Ordering: dependency first; then loop-speed and gate steps (they multiply every later step); then
irreversible and risky steps once their gate exists; then the rest. A **state table** lists, after
each step, what works, what is red and whether that blocks the next step.

### Stage 8: attack

- Pre-mortem: "the migration failed or produced a mess six weeks later; why?" Ten causes,
  each mapped to a step, a guardrail or a re-plan trigger.
- Audits: every requirement reached by a step; every artifact has a disposition; every interface
  has a consumer; loop budget (< 5 min/hour) holds at every step; no subagents.

### Stage 10: re-plan triggers

Stop and update `migration.md` and `log.md` before continuing when: a step takes over 2x its
size; a spike or measurement contradicts an assumption; a new requirement appears; a design
interface must change; a guardrail has to be loosened.

## 4. Checkpoints with Ryan

After stage 2 (research summary), after stage 4 (designs, journeys, spike results), after stage
8 (plan and the irreversible calls). Nothing executes before the stage 8 checkpoint except
spikes, which are throwaway and never committed to main.

## 5. Where we are

Scope: phases 1-2 (Ryan, 2026-12-01); phase 3-4 docs are sketches.

| Stage | State |
|---|---|
| 1 Requirements | Done; all 45 phase 1-2 requirements cite checks in `checks.toml` |
| 2 Research | Done |
| 3 Designs | Done for phase 1-2; two external reviews folded in |
| 4 Journeys | J5-J7 re-walked for phase 1-2 |
| 5 Objections | External reviews 1-2 serve as objections; answered in the designs |
| 6 Spikes | rebuild, C++ size, check cost, cold run measured; std artifact deferred to p1.5 |
| 7 Gap | `gap.md` rewritten for phase 1-2 |
| 8-10 Strategy, plan, attack | `migration.md` executing (Ryan, 00:37: no approval wait); review 3 folded |
