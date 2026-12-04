# Stage 4: journeys walked through the designs

Each journey from `handbook/product/journeys.md` is traced call by call through the designs in
`../design/`. A step no design owns, or an interface that cannot answer it, is a finding.
Findings are fixed in the design named (or listed as a spike) before stage 5.

## J1 Discover and try in the browser

site page -> wasm bundle (api compiled to wasm) -> `Workspace::apply(text)` -> `diagnostics` ->
`program(root, Job)` -> `run` on the engine -> output.

- F1.1 A long-running program must not freeze the page: the engine runs in a web worker and
  stops on a step budget (`Limit`), so the api must work inside a worker. -> web (worker, `Cancel`; landed in web.md).
- F1.2 The std artifact embedded in the wasm bundle counts against `site.wasm-size`.
  -> spike S-std-artifact measures it.

## J2 Learn

handbook page -> runnable examples (doc examples are cases) -> browser problem set -> run with
checker -> lint hints -> search by an unknown name (inventory aliases).

- F2.1 Diagnostics link to a spec rule, but a learner needs the handbook section: registry rows
  get a `learn` link. -> diagnostics.
- F2.2 The curated Div. 2 A/B problem set (statements, tests, checkers) has no owner.
  -> web owns it as site content (web.md section 1); tests run it through the case runner.

## J3 Install and configure

install script -> `cpl setup` (editor detection) -> editor client starts `cpl lsp` -> defaults.

- F3.1 No design owned the configuration schema (`cp.toml`, judge profiles, CLI flags, editor
  settings), which `architecture-invariants.md` wants as one schema. -> distribution: one schema crate (distribution.md)
  section, generated docs and editor settings, O10 sync.
- F3.2 Install failures explained: `cpl report` and crash bundles exist in CLI tests; owned by
  tools. No change.

## J4 Start and organize problems

Competitive Companion -> `cpl watch` / `fetch` (contest) -> problem directory with samples ->
config templates.

- No finding: contest owns fetch, layout, samples; `cli.layout` and `cli.config` cover it.

## J5 Write and revise

keystroke -> lsp `didChange` -> `Workspace::apply` -> new `Snapshot` (old readers cancelled) ->
`syntax(file)` reparses the edited item -> `items` equal (early cutoff) -> `body(item)` ->
`summary` equal -> diagnostics; completion at a hole -> `Missing` node -> scope + `members`.

- F5.1 "Experiment with parts of the implementation": running one fn needs `Entry::Call` in the
  api's `RunInput` (adopted in backends, missing in api). -> api.
- F5.2 Lints suggesting std alternatives need `facts` and `costs` through the api (present).
- Keystroke budget relies on per-item queries; the measured 5.3 s per 1,008-line check says the
  checker's per-body cost is unknown. -> spike S-body-cost: time `body(item)` per item.

## J6 Run and test

`cpl run` -> CLI reads files into a `Workspace` -> `program(root, Job)` -> `run_many` over the
samples on the engine -> compare with expected or run the checker program -> report.

- F6.1 A custom checker or interactor is a second program in the same workspace; interactive
  runs are two runs joined (contract 7 `Stalled`). Api needs `ProgramApi` for any root, which it
  has; `run_interactive(a, b)` is missing. -> api.
- F6.2 Cold `cpl run` < 300 ms needs link, opt and engine compilation of every reached std
  instance in a fresh process; nothing persists instances. -> spike S-cold-run.

## J7 Debug, stress, trace

wrong answer -> `cpl stress` -> `input_model` -> generate -> `run_many` with brute force via
`Job.substitute` -> shrink -> counterexample saved as a test file -> `record` -> trace viewer
(editor DAP or browser) -> edit -> `replay_call(recording, call, edited)` -> resume stress.

- F7.1 The loop's shared state is the filesystem: saved cases in the problem's tests
  directory, recordings by path. No hidden session state. -> stress and trace state it (stress.md section 3, trace.md section 3).
- F7.2 "Compare executions and investigate divergence" needs `compare(a, b)` (contract 9);
  missing in the api. -> api.
- F7.3 Breakpoints and recordings surviving edits need `StmtId` lineage (adopted).

## J8 Performance

`cpl explain` / hover -> `costs()` with certainty -> `layout` -> `checks` -> `profile`.

- F8.1 "Potential time-limit problems" needs the input's bounds and the problem's limits:
  cost notes take the input model's bounds and the judge limits from contest metadata.
  -> api (`costs(limits)`) and check (facts read `input_model`).

## J9 Build and submit

`cpl build` -> `program(root, Job { strip })` -> `cpp` -> judge profile checks (source size,
standard) -> clipboard or file.

- No finding: covered by backends (judge profiles, size), tools (cli), `release.reproducible`.

## J10 Libraries and old solutions

`cp.toml` pins -> library fetched (`cpl vendor`) -> `library_artifact` cached by hash ->
upgrade -> old solutions still build.

- No finding. Ryan (2026-12-01): old-solution compatibility across upgrades is out of scope for
  now; no suite, no edition mechanism.

## Summary

10 findings: 8 interface or ownership changes (F1.1, F2.1, F2.2, F3.1, F5.1, F6.1, F7.2,
F8.1, applied to api, diagnostics and tools) and spikes S-body-cost, S-cold-run, S-std-artifact.

## Re-walk after the design split (2026-12-01)

Each journey re-traced through the 20 component docs instead of `tools.md`. Every earlier
finding now has a home: F1.1 web (worker, `Cancel`), F1.2 spike S-std-artifact, F2.1
diagnostics (`learn` link), F2.2 web (learning corpus), F3 distribution (one config schema),
F5 api `Entry::Call` in backends, F6 `run_interactive` (api) used by cli, F7.1 stress/trace
file state, F7 trace `compare`, F9 `costs_under` (api) used by cli `explain`. New findings:

- R1 (J4 contest): `cpl build` copies to the clipboard; clipboard access is a process concern,
  so it lives in cli, not api. Confirmed in cli.md section 1; no change.
- R2 (J7 wrong answer): `cpl stress` -> saved input -> `cpl run --trace` needs the trace crate to
  accept a saved stress input path directly; trace `record` takes `RunInput`, which the cli
  builds from the path. No change.
- R3 (J3 configure): the editor reads lint levels from `cp.toml` through the LSP; LSP must reload
  `Config` on `cp.toml` change -> `Workspace::apply(Change::Config)` (api model already has it).
- R4 (J10 libraries): a user library supplying a role std also supplies needs the conflict
  rule (items.md invariant 4); without it J10 would silently pick one. Landed.

## Re-walk, phases 1-2, after both external reviews (2026-12-01)

Three journeys traced call by call through the phase 1-2 designs as they now stand.

**J5 write and revise (editor keystroke).** lsp `didChange` -> api-edit `Workspace::edit` ->
new `Snapshot` -> driver queries: `syntax::parse(file)` -> `items::item_tree` /
`interface_hash` (unchanged for a body edit, so dependents keep their answers) ->
`check::body(item)` for the edited item only -> `own::check(item)` -> diagnostics. Hover ->
api `hover(pos)` -> `check::type_text`. Finding F1: an edit inside a function whose return type
is omitted changes `items::result_type(scc)` and rechecks its callers; `counter.edit-work`
must include such a file, else the keystroke budget is measured on the easy case (added to the
check's corpus requirement). Finding F2: hover cost facts come from `own::copies(inst)`, which
needs a linked instance; in a generic item hover shows the instances reachable from the open
file's main, or "per instance" when none: recorded in api.md's hover need.

**J6 run and test (CLI).** `cpl test d.cp` -> contest reads `d.cp` + `d.tests/` -> api-run
`run_many(program, inputs)` -> driver: link -> `own::lower` -> engine `Backend::start` ->
`Session::run` per input -> `Outcome` -> api result -> CLI verdict table / `--json`. No C++
compiler is touched (`case.no-cxx`). No gap.

**J7 wrong answer -> stress.** `cpl stress d.cp --brute b.cp` -> api-run builds both programs ->
`check::input_model(root)` grammar -> stress generator -> `run_many` on both, compare ->
shrink. Phase 2 only re-plumbs stress onto these calls; the generator redesign is phase 4.
Finding F3: phase 2's stress gate must use today's generators against the new input model, so
p2.6 keeps stress tests at baseline rather than adopting the grammar's new shapes early.
