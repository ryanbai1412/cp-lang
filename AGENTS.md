# AGENTS.md

Read this first if you are working on CP Lang, agent or person: what we are
building, what it owes the contestant, and the rules every change follows.

The handbook (`handbook/README.md`) is the home for how we work. Read, in
order:

1. `handbook/product/`: `vision.md` (who CP Lang is for and why),
   `journeys.md` (the journeys we owe them) and `milestones.md` (the
   milestone every lane works toward). When choosing what to do next,
   unblock a step of the milestone's acceptance scenario first.
2. `handbook/principles.md` (summarised below) and
   `handbook/process/handbook-and-rfcs.md`: how the handbook is kept true,
   when to write an RFC, and the escape hatch.
3. `handbook/process/`: `factory.md` (the loop), `ownership.md` (who
   decides), `change.md` (how a change flows), `quality.md`.
4. `handbook/domains/README.md`: find your domain, read its charter, then
   `plan/domains/<domain>/` and `plan/QUESTIONS.md`.
5. `handbook/language/` and `spec/` (`spec/core/`, `spec/lib/`,
   `spec/tools/`, with `std/`): handbook leads design; spec/ is its
   downstream exhaustive form. The two change together; a disagreement is a
   bug to resolve, not a rule to pick from.
6. `plan/STATUS.md` (generated: every domain's metrics and open questions),
   and `spec/README.md`: where the work stands today.
7. As needed: `handbook/design/` (architecture; the target is
   `handbook/design/architecture.md`),
   `REPO.md` (where everything lives), `decisions.md` (every design call,
   searchable), `handbook/process/porting.md` (porting solutions).

`plan/agent-context.md` has Ryan's own words; historical design debates live
under `research/design-history/`.

## The mission

Make turning an algorithmic idea into a correct, efficient, accepted
solution as fast, natural, and enjoyable as possible. We build for
experienced competitive programmers (about Codeforces 1500+) who would make
CPL their primary language for contests, upsolving and training, in place
of a C++ setup tuned over years. Quick to write and to revise, common
mistakes hard to write, failures easy to explain, with the speed and control
of hand-written C++ and a predictable path onto the judge.

Judge the whole contest attempt, not the finished program. A language can
produce a beautiful final solution and still cost ten minutes when the DP
needs another dimension, the binary search must return an end position, or
the first idea was wrong. Revision and discovery are part of the mission.

The feel we are after, in Ryan's words: "when i use the language it should
just feel like the pieces fit together beautifully and everything just works
... i never should need to feel like i have to hack stuff together."

## Principles in brief

The goals, the design rules and how every agent works are in
`handbook/principles.md`; read it once in full. The rules in one line each:

- Rethink, don't translate.
- Fix frictions generally.
- The obvious way is the correct and fast way.
- Small core, no privileged stdlib.
- Coherent stdlib.
- Nothing secret under the hood.
- Costs are visible.
- Types carry the proofs.
- Every checked operation answers three questions.
- Gate, then compare.
- Zero-cost safety.
- Familiar unless novelty removes a P0 bug class.
- Compile speed beats exotic analysis.
- Writable from the docs.

How every agent works: Evidence or it isn't true; Goals, commitments and hypotheses stay separate; Read before you write; Fix the cause, not the symptom; Every fix lands with its test; Main stays green; Build it to last; Break freely, for now (no users yet: change names and syntax in place, no shims or migrations); Leave it better; Ask what the maximal version is; Own ordinary decisions; Report crisply; Nothing sensitive in the repo.

Process never costs more than 10% of your time: if it does, skip it and add
`Skipped: <process>, <reason>` to the commit
(`handbook/process/handbook-and-rfcs.md`).

## Commits

- Subject: `area: summary`, lowercase imperative, at most 72 characters,
  e.g. `stdlib: add interval map` or `port(cf2237h): rethink with interval
  map`. A body, when needed, says why, not what.
- Areas: `syntax`, `check` (types and analysis), `codegen`, `interp`,
  `stdlib`, `diag`, `lsp`, `editors`, `fmt`, `lint`, `stress`, `judge`,
  `tools`, `cli`, `docs`, `site`, `design`, `spec` (the normative `spec/`),
  `plan`, `port`, `frictions`, `bench`, `factory` (scripts, briefs,
  retros), `ci`, `deps`, `revert`. An optional scope in parentheses
  narrows it.
- One logical change per commit, each green on its own; a port and its
  friction report go together. Use `cargo xtask tests --suggest` to pick
  focused tests. Stage the change and commit. The hook runs fast checks on
  the staged tree. Then `cargo xtask land` rebases, verifies the candidate
  and pushes directly to main. It repeats checks when the base changes.
  Never rewrite pushed history without Ryan's say-so.
- Land once per finished step, a batch of commits each green on its own,
  not after every commit; never hold finished work back past the end of a step.
  Use `cargo xtask land --list` for broader suites you can replay locally.
  CI finishes its active run and checks the newest waiting main revision.
- Test cheaply, then ship: before landing run the touched crates' tests
  and the conformance cases for what you changed (`cargo xtask cases <prefix..>` or
  `--changed`; C++ only with `--cxx`, which a change to the C++ emitter or runtime needs);
  full suites run in CI, or locally with `cargo xtask full`, in the
  background on copied binaries. For a red job, give the recovery owner
  the job link, tested SHA and reproducer. Coordinate one tested repair
  and verify it on main. See [Landing and CI](handbook/process/landing-and-ci.md).
- Never run anything locally that takes over 3 minutes; it goes to CI or
  `cargo xtask full`. Start land in the background. It tests the committed
  tip in `target/commit`, so keep editing. Start any command that may take over 10 s in the
  background (on a copied binary if it runs one) and keep working on
  something else meanwhile; never sit waiting on it.
- `scripts/install-hooks.sh --warm` installs and prebuilds the hooks once per clone.

## Rules

Each rule is one line naming the check in `plan/next/checks.toml` that
enforces it; `cargo xtask arch` (the hook and CI) runs them.

- Crate edges follow `arch.toml`; fix the code, never raise a count in `arch-allow.toml`, which is checked commit by commit. [check: ratchet.per-commit]
- A new test file, test script or workflow joins a suite in `tests/suites.toml`. [check: suite.declared]
- A crate uses only the contracts its row in `plan/next/architecture.md` lists. [check: arch.contracts]
- No compiler stage names a std item; use a role or the intrinsic table. [check: arch.std-names]
- Stage crates do no IO, clocks, env or hash-order work. [check: arch.purity]
- Answer crates declare no cargo features and `include_*` only files BUILD_ID hashes, or `std/`. [check: arch.build-inputs]
- A stage shows a decision only as a `log` event (`ev!`), never a print; debugging adds events for the general decision and keeps them. [check: arch.purity]
- Queries run through `Db::get` and optimizer passes through `pass`, so each is traced with no log line of its own. [check: arch.traced]
- A status row gets worse only through an unexpired `tests/debt.toml` row. [check: ledger.expiry]
- A migration step closes with `cargo xtask step exit`, which runs its exit check; steps on one dependency chain are never open together. [check: exit.steps, step.open]
- Every requirement cites checks that exist. [check: req.linked]
- This file stays under 150 lines and every rule names its check. [check: arch.agents-rules]
