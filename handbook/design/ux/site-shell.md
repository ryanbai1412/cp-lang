# Site shell: home, navigation, loading, themes, phone

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R7 (budgets), R10-R12 (links, header, persistence), R14 (contrast), R17 (degrade) |

The shell is everything around the content: the home page, the header, how pages connect, how
fast they appear, how the site looks in each theme and on each screen. It is judged in the
first five seconds, and then never noticed again if it is right.

## What good looks like

A contestant follows a link from a Codeforces blog. In five seconds the home page has shown
them a real solution next to its C++, running. One click and they are in the tour. Throughout,
the page they want appears instantly, the back button always returns them to exactly where
they were (scroll position, editor contents, open panels), and the playground is one key away
from anywhere. Their code is never lost. On their phone on the train, the same pages read
comfortably.

## Who arrives, and where they should go

| Arriving as | First need | The shell's job |
|---|---|---|
| Skeptic from a link | "why should I care, in 10 seconds" | home: one runnable comparison, one call to action |
| Returning learner | "continue" | home and header show "Continue: Graphs › Shortest paths" |
| Mid-contest user | playground and search, now | `/play` loads fast, Ctrl+K anywhere, docs open beside the editor |
| From a search engine onto a deep page | "where am I" | breadcrumb, module nav, a visible path to the playground |
| On a phone | read, maybe run | everything readable, nothing sideways |
| An LLM or script | the docs as text | `llms.txt`, stable URLs, plain HTML |

## Design principles

1. **The playground and search are always one step away.** Header: Learn · Docs · Play ·
   search. `p` goes to Play, Ctrl+K searches, from any page.
2. **Docs come to the code, not the reverse.** From the playground, any docs link opens in a
   side panel beside the editor. The user's program is never navigated away from.
3. **Instant.** Static pages, prefetched on hover; a page change paints in under 200 ms on a
   laptop; anything slower shows a skeleton of the real layout.
4. **Nothing is lost.** Editor contents, test cases, scroll position, expanded sections and
   progress survive reloads, navigation and the back button.
5. **Two themes, both first-class**; follows the system; every colour pair is contrast-checked.
6. **Stable URLs forever** (site/R10): every entry, section, error and shared program.
7. **Degrades, never breaks** (site/R17): without JavaScript the docs read; without the
   network after first load the playground works.

## Anatomy

**Header** (every page, site/R11): logo → home; Learn; Docs; Play; search field (Ctrl+K);
"Continue" when there is progress; settings gear; theme. On a phone: logo, search, menu.

**Home.** First screen: one sentence of what CP Lang is for; a real problem's CP Lang
solution beside its C++ (runnable, with the output and the two line counts); "Take the
10-minute tour" and "Open the playground". Below: three claims each with evidence that can be
clicked (speed benchmarks, the std index by problem, an error message that fixes itself),
then "coming from C++ / Python".

**Docs layout.** Left: section nav (collapsible, current page marked, remembers its scroll).
Centre: content at a readable width (~75 characters of prose; code and tables may be wider).
Right: "on this page" outline following the scroll. Breadcrumb above the title. Previous/next
at the foot. "Edit this example in Play" on code.

**The docs side panel in the playground.** A right-hand drawer, resizable, with its own back/
forward and search; Esc returns focus to the editor; "open in a tab" for the full page.

**Feedback.** A small "Was this page what you needed? yes / no (what were you looking for?)"
at the foot of docs pages and on search misses. It feeds the polish ledger.

## Worked examples

1. **Hover → Docs → back**: from a hover's Docs link the drawer opens at the entry, flashes
   it; clicking a related item navigates inside the drawer; Esc; the caret is where it was.
2. **Deep link from a search engine** to `/docs/ref/std/graph#dijkstra`: paints with the
   entry at the top, the outline marking it, breadcrumb `Docs › std › graph`.
3. **Back button**: Learn section → reference entry → back: the section is at the same
   scroll position with the edited example intact.
4. **Slow network**: header and skeleton in 100 ms; text before fonts; the editor usable
   before the compiler arrives, with the loading state on Run (`editor-run.md`).
5. **Phone at 390 px**: nav in a drawer; tables scroll inside their box with a fade; code
   blocks scroll sideways; the playground stacks editor and results with a tab bar; tap
   targets ≥ 44 px.
6. **Theme switch**: no flash on load (read before first paint); syntax colours have equal
   contrast in both; diagrams and math follow.
7. **404**: "No page here. Closest: … " from the search index over the URL's words, plus
   search. Old URLs redirect (a redirects table, checked).
8. **Keyboard**: Ctrl+K search, `p` play, `g d` docs, `[` `]` previous/next page, `?` lists
   the shortcuts.
9. **After a deploy**: an open tab keeps working (old assets remain available); the next
   navigation picks up the new version without losing the editor's contents.
10. **Offline / flaky service**: share or feedback failing shows a small inline message; the
    rest works.

## States

| State | What shows |
|---|---|
| Loading a page | skeleton matching the layout (nav, title bar, text lines), never a blank or a spinner alone |
| Loading the compiler | progress in the Run button and a thin line atop the editor |
| JavaScript off | docs fully readable; playground says it needs JavaScript |
| Very wide screen | content stays at reading width; the outline and nav take the margins |
| Reduced motion | no slide or fade |
| Print | content only, links shown, code not cut |

## Rules and their checks

| # | Rule | Check |
|---|---|---|
| N1 | Page weight, first paint and navigation time within budgets | site/R7 (exists), plus a navigation-time test |
| N2 | No navigation shows a blank screen for > 100 ms | browser test with throttling, checking a skeleton exists |
| N3 | Back restores scroll and editor state on Learn, docs and Play | browser test |
| N4 | Every docs link clicked in the playground opens in the side panel | browser test |
| N5 | No horizontal page scroll at 390 px on any page; tap targets ≥ 44 px | sweep at 390×844 over every route |
| N6 | Contrast ≥ 4.5:1 for text and every syntax colour, both themes | site/R14 (exists) extended to syntax colours |
| N7 | axe passes on every page template | browser sweep |
| N8 | Every old URL redirects; no broken internal links | `links.mjs` (exists) + redirects table test |
| N9 | Home's first screen shows the runnable comparison and one call to action at 1280×800 | browser test |
| N10 | After each deploy, the live site passes a smoke walk (search finds `Counter`, Play runs hello) | a post-deploy workflow |
| N11 | Global shortcuts work on every page and are listed under `?` | browser test |

## Prior art

- **Stripe and Tailwind docs**: three-column layout, instant navigation, search palette.
- **MDN**: readable widths, breadcrumbs, a live example first.
- **svelte.dev, go.dev/tour**: tutorial and playground as parts of one site.
- **docs.rs**: stable URLs and keyboard shortcuts (`s`, `?`).
- **Linear, GitHub**: skeleton loading, `g`-prefixed shortcuts, command palette.
- **VS Code's side-by-side preview**: docs beside code.

## Open questions for Ryan

1. **The home comparison**: which problem? I propose a Dijkstra or a DP that is ~12 lines in
   CP Lang and ~45 in C++.
2. **Page feedback widget** (yes/no + text, stored where?): needs a small endpoint. Yes?

## Gap from today (2026-12-31)

Have: one header, stable links, persistence of the playground's code, contrast checks, link
checking, budgets. Missing: the docs side panel (docs links leave the playground or open
tabs), skeletons (a cross-page stall is in the ledger), restored scroll/editor state on back
everywhere, "Continue", global shortcuts, the 390 px sweep, a post-deploy smoke test (the
live site lagged main), feedback widget, redirects table, the home comparison as designed.

## Changes

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review.
