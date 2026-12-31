# Quality bar: how the site stays polished

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1-R26 (`handbook/guidelines/site-checklist.md`), `research/polish/PROTOCOL.md` |

The site is meant to be beautiful and to feel finished everywhere. No surface ships with a
corner cut. This page says what "done" means for a surface and which mechanisms keep the bar
from slipping once nobody is looking.

## What done means

A surface, or a change to one, is done when all of these hold.

1. **It meets its spec.** Every rule in its `handbook/design/ux/` spec that the change
   touches has a check, and the check passes.
2. **Every state is designed.** Loading, empty, error, offline, long content, narrow screen,
   keyboard only, reduced motion. A state nobody designed is a bug.
3. **Both themes, two widths.** Looked at in a real browser at 390 and 1280 px, light and dark.
4. **It uses the design system.** Tokens and shared components only
   (`site-design-system.md`, D1 and D2).
5. **Within budget.** The performance and accessibility budgets below still pass.
6. **Real content.** Shown with the longest and ugliest real cases (`dijkstra`, a 12-parameter
   signature, a 40-line error), not a tidy sample.
7. **Seen.** Before-and-after screenshots are in the change, and Ryan has looked at any new
   surface.

"Tests pass" alone is never done.

## The mechanisms

| Mechanism | Catches | When it runs | Status |
|---|---|---|---|
| Content lints (R1, R4, R5, R21-R26) | missing summary, example, cost, parameter line; dead links; examples that do not run | every land | have |
| Shrink-only gap lists (`web/doc-layout-gaps.tsv`, `doc-examples-failing.tsv`) | known debt growing | every land | have |
| Search benchmark with floors (R18) | ranking regressions | every land | have |
| Editor parity tests (R6, R15, R16, R23) | browser editor drifting from the language server and VS Code | every land | have |
| Design-system lint (D1, D2) | one-off colours, sizes, duplicate components | every land | to build |
| Visual regression (D3) | anything that looks different without approval | every land | to build |
| Budgets (below) | slow pages, heavy bundles, slow Run, accessibility regressions | every land | part (R7, R14) |
| Screenshot review | things only an eye sees: alignment, rhythm, awkward wraps | every surface change | to build |
| Cold walks (`research/polish/`) | what a new user actually hits | after each shipped step | have |
| Post-deploy smoke test | the live site lagging or broken | after each deploy | to build |
| Ryan's review | taste | each new surface | have, informal |

## Budgets

Measured in CI on a throttled mid-range profile; a regression past the line fails the land.

| Budget | Line |
|---|---|
| Docs page: first contentful paint | 1.0 s |
| Docs page change (client navigation) | 200 ms to paint |
| Playground: time until typing works | 2.0 s cold, 0.5 s warm |
| Completion and hover response | 50 ms at the 95th percentile |
| Diagnostics after a keystroke | 150 ms |
| Run, sample-sized input, warm | 500 ms from key to output |
| Search results after a keystroke | 50 ms |
| Layout shift | under 0.02 |
| JavaScript on a docs page | 150 kB compressed |
| Accessibility | no axe violations; Lighthouse 100 |

The numbers are first proposals; each is set from a measurement of today's site when its check
is built, then only tightened.

## Visual regression

- **What is pinned:** about 40 screens. Each surface's worked examples from its spec: the
  twelve hover cards, a completion menu, an error card with a fix preview, the test panel with
  a failing diff, a search result list, a reference entry (`dijkstra`), a type page (`Paths`),
  a module page, a Learn chapter, home, settings.
- **How:** Playwright screenshots at 390 and 1280 px, light and dark, fonts and time frozen.
- **Changing one:** the land shows the diff image; the commit that changes a pinned screen
  includes the new screenshot, so a reviewer sees exactly what moved.

## Screenshot review

For every change to a surface the author opens it in a browser and checks, by eye: alignment
to the grid, spacing rhythm, wrapping at 390 px, the longest real content, focus order, both
themes. The before-and-after pair goes to Ryan with the report. Anything Ryan flags becomes a
rule in the surface's spec with a check, so the same flaw is caught mechanically afterwards.

## How a finding flows

1. A flaw is found: by a check, a cold walk, Ryan, or a user.
2. It goes in the polish ledger with evidence.
3. Its cause is named: which rule should have caught it, or which rule is missing.
4. One general fix lands with the check that would have caught it.
5. The surface's spec and gap list are updated.

A fix with no check is not finished: the same flaw returns.

## No cut corners, concretely

- No placeholder text, "coming soon" or dead control ships.
- No surface ships without its phone layout and dark theme.
- No list entry is added to a shrink-only file to get a land through, except for breakage
  from someone else's change, named with its owner.
- A known flaw that cannot be fixed now is written in the spec's gap list, never left silent.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| Q1 | Every rule in every UX spec names a check that exists, or is listed as a gap. | script over `handbook/design/ux/*.md` against `tests/suites.toml` |
| Q2 | Every budget above is measured and enforced. | `site.browser` budget suite |
| Q3 | Pinned screens change only with their screenshot in the same commit. | visual regression |
| Q4 | Gap lists only shrink. | existing list checks |
| Q5 | The live site serves the build main last produced, and its key pages work. | post-deploy smoke test |
| Q6 | Each shipped step is followed by a cold walk whose findings are in the ledger. | ledger run file per step |

## Prior art

- **Stripe and Linear:** written quality bars, design review of every surface before release.
- **Chromatic and Playwright:** visual regression as a gate.
- **Lighthouse CI, web.dev budgets:** performance as a failing check, not a dashboard.
- **Rust's tidy and `x.py test`:** shrink-only allow lists.
- **GOV.UK Design System:** every component documented with all its states.

## Open questions for Ryan

1. Do you want to see screenshots of every surface change, or only of new surfaces?
2. Should a budget miss block landing (my pick) or only warn?

## Gap from today (2026-12-31)

Have: content lints, gap lists, the search benchmark, editor parity tests, contrast checks,
cold walks. Missing: the design-system lint, visual regression, most budgets, the screenshot
review as a habit, the post-deploy smoke test, Q1.

## Changes

- 2026-12-31: first written, after Ryan asked how the quality bar is kept.
