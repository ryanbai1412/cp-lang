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
| Mid-contest user | playground and search, now | `/play` loads fast, search on every page, docs open beside the editor |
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
then "coming from C++ / Java / Python".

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
   the shortcuts. Page keys yield to text controls, composition and
   [editor chords](editor-editing.md#who-gets-the-key).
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
| Very wide screen | content stays at reading width; the outline and nav take the margins. The playground starts centered. Expand gives the editor and tests the tab with a small margin, without entering browser full screen |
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

## Second pass: journeys we missed, and further improvements

### Journeys the first pass missed

| Journey | Who and when | What the shell must do |
|---|---|---|
| **Arriving at someone's program** | a shared link in a chat | opens read-only with the author's cases and results; "Run" works; "Make a copy" starts editing without touching the original |
| **Arriving from an error** | the CLI or the extension printed a link | lands on the error's page with "open this code in Play" when the link carries it |
| **The daily user** | tenth visit | home recognises a returning visitor: "Continue", recent programs and the daily problem come first; the pitch moves down |
| **Contest day** | reliability matters more than anything | an explicit "ready offline ✓" indicator once everything needed is cached; installable as an app; a status line if a service (share) is down; nothing essential depends on the network |
| **Two tabs** | the same program open twice | edits don't silently overwrite each other: the second tab says so and offers to take over or copy |
| **A new version** | std changed since last visit | a quiet "what's new" dot; never a forced reload mid-edit; old shared links still run on the version they were made with |
| **Needing a human** | stuck or found a bug | "Get help" and "Report a problem" in the header menu, with the page, version and (if chosen) the program attached |
| **Deciding whether to trust it** | "will this work on Codeforces?" | a plain page on judges (what to submit, which judges accept it, limits), and benchmarks with methods |
| **Sharing** | posting a link | link previews show the page's title, a line of description and, for programs, the first lines of code |
| **Getting the tools** | wants the CLI or the extension | "Install" is one click from the header, with the three commands |
| **First minute in the playground** | never used it | three one-time hints, each dismissed by doing the thing: Ctrl+Enter to run, hover a name, Ctrl+K to search |

### Further improvements

1. **One palette** for search and commands (`docs-search.md`).
2. **Privacy in one sentence** where storage is first used: what is kept in this browser and
   that nothing is sent, with the link to the Data tab.
3. **Speed that is felt**: prefetch on hover, keep the compiler warm across pages, restore
   the playground instantly from the last session before anything loads.
4. **Announcements** (a contest, a breaking change) as a dismissible line, never a modal.
5. **Every page has one obvious next step** at its end: the next section, a related recipe,
   or "try it in Play".

### New rules

| # | Rule | Check |
|---|---|---|
| N12 | A shared link opens read-only, runs, and copying it leaves the original unchanged | browser test |
| N13 | With the network off after one visit, home, docs, search and Play all work | browser test |
| N14 | Two tabs on one program never lose an edit silently | browser test |
| N15 | A deploy never reloads or breaks an open editor | browser test swapping asset versions |
| N16 | Shared programs keep running on their recorded version | test over stored shares after a std change |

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

- 2026-12-31: first written; rewritten in depth the same day after Ryan's review; a second
  pass added missed journeys and further improvements.
