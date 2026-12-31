# Site shell: navigation, loading, theme, phone

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Draft for Ryan's review |

The shell answers "where am I, and where next?" on every page, fast, on any screen.

## What good looks like

One header on every page (site/R11); Ctrl+K search anywhere; a page change shows content in
under 200 ms, with a skeleton, never a blank stall; dark and light themes have equal contrast
(site/R14); at 390 px every page reads without sideways scrolling and the playground stacks.

## Worked examples

1. From a hover's Docs link to `dijkstra`'s entry: the page opens scrolled to the entry, the
   left nav shows `std/graph` open, the back button returns to the playground with code
   intact.
2. On a phone at 390 px: nav collapses to a menu, tables scroll inside their box, the
   playground shows editor then output stacked.
3. On a slow network: a skeleton within 100 ms, text before fonts, search usable before the
   page finishes loading.

**Is three enough?** Also: a 404 that suggests the closest page, and the theme switch.

## Rules

1. **Navigation never stalls**: prefetch on hover; skeleton for anything slower than 100 ms.
2. **Budgets in CI** for page weight, first paint and docs load (site/R7).
3. **Themes are equal**: every colour has a checked contrast in both (site/R14).
4. **A failed service degrades the page** (site/R17).

## Prior art

- docs.rs and MDN (fast static pages, prefetch); VS Code's web UI (skeletons).

## Gap from today (2026-12-31)

- An occasional cross-page navigation stall and no skeleton (pass-2 walk).
