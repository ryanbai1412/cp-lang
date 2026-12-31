# Design system: how the site looks and feels

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R14 (contrast), R16 (one grammar colours code), R7 (phone) |

Every other spec in `handbook/design/ux/` says what a surface holds. This one says what it
looks like, so that the hover card, a search row, a reference entry and the test panel read as
one product. It is the spec the quality bar (`site-quality.md`) measures against.

## Starting point: the site's current look stays

Ryan likes how the site looks today (2026-12-31). This spec therefore writes down the look
the site already has and changes none of it: every token below takes the value in use now,
and where a number here differs from the site, the site wins and this page is corrected. A
visible change to an existing page is a bug (D3 catches it). What is new is only:

- the surfaces that were never designed: the hover card and the completion menu, which today
  look like a default editor popup; and
- pieces that do not exist yet: cost badges, verdict colours, the test panel, the diff.

Both are built from the existing tokens so they look like the rest of the site.

## What good looks like

A contestant opens a reference page, then a hover in the playground, then an error card. They
never notice a change of voice: the same type is the same colour, a cost sits in the same
badge, code is the same size, a link looks like a link. Nothing jumps as it loads. On a phone,
in the dark, on a slow laptop mid-contest, the page is calm, dense and legible. The site looks
like a tool made by people who compete, not a marketing page.

## The character

Three words decide every choice below.

1. **Quiet.** Content is code and facts. Chrome is neutral; colour is spent only on meaning
   (syntax, verdicts, links, the one primary action per screen). No gradients, no shadows
   beyond one elevation step for things that float, no decorative illustration.
2. **Dense, but ordered.** A contestant wants a lot on screen. Density comes from a tight
   scale and strong alignment, never from small type. Tables and labelled rows over paragraphs.
3. **Exact.** Things line up on one grid; numbers are tabular; nothing shifts after paint.

## Tokens

One source: CSS variables in `web/app/global.css`. A component names a token, never a raw
value. The lint (D1) rejects a colour literal, a pixel font size or an off-scale space in
`web/components` and `web/app`.

### Type

| Token | Size / line | Use |
|---|---|---|
| `text-xs` | 12 / 16 | badges, table meta, keyboard hints |
| `text-sm` | 14 / 20 | hover and completion body, tables, side navigation |
| `text-base` | 16 / 26 | prose in docs and Learn |
| `text-lg` | 18 / 28 | entry headings (`dijkstra`) |
| `text-2xl` | 24 / 32 | page titles |
| `text-4xl` | 36 / 40 | the home headline only |

- Two families: Geist Sans for prose and UI, Geist Mono for anything the user could type.
- Code is 14 px in the editor, hovers and docs alike (the user's font-size setting scales all
  three together). Never smaller than 13 px anywhere, 16 px in inputs on a phone (no zoom).
- Prose measure is 60 to 75 characters. Code blocks may be wider than prose and scroll rather
  than wrap.
- Numbers in tables, timings and costs use tabular figures.
- Weights: 400 body, 500 labels and links, 600 headings. No bold inside code.

### Space and shape

- One scale: 2, 4, 8, 12, 16, 24, 32, 48, 64 px. Inside a component 4 to 12; between
  components 16 to 24; between sections 32 to 64.
- Radius: 6 px controls, 10 px cards and popovers, 0 for full-bleed code.
- Borders are 1 px `--border`. A card is a border, not a shadow. Only floating things (hover,
  completion, dialogs, toasts) take the one shadow.
- Hit targets are at least 32 px with a pointer, 44 px on touch.

### Colour

| Role | Token | Notes |
|---|---|---|
| Page, card, popover | `--background`, `--card`, `--popover` | neutral, three steps at most |
| Text | `--foreground`, `--muted-foreground` | two levels only; muted still passes 4.5:1 |
| Lines | `--border` | |
| Action | `--primary` | one primary button per screen |
| Link | `--link` | underlined on hover; always distinguishable without colour in prose |
| Verdicts | `--ok`, `--warn`, `--bad`, `--info` | pass, slow or lint, fail or error, note; always with an icon or word, never colour alone |
| Cost badge | `--cost-const`, `--cost-log`, `--cost-linear`, `--cost-heavy` | O(1), O(log n), O(n), worse: the same four everywhere |
| Syntax | `--syn-*` from the grammar | one palette for the editor, docs, hovers, errors (R16) |

Light and dark are both first-class: every token has both values, every screenshot test runs
in both. The dark page is near-black, not pure black; the caret, selection and current-line
colours are tokens with a contrast check of their own (the invisible dark cursor in the ledger
is this rule's first case).

### Motion

- 120 ms for hover and press, 180 ms for popovers and panels, ease-out. Nothing longer.
- Motion explains a change of place (a panel sliding in); it never decorates.
- Layout never animates on load. Skeletons hold the final size, so there is no shift.
- `prefers-reduced-motion` and the site setting turn all of it off.

## Components

Each is built once in `web/components/ui` and used everywhere. A second implementation of any
of them is a bug.

| Component | Used by | Fixed parts |
|---|---|---|
| Code block | docs, hovers, errors, Learn, corpus | grammar colours, copy button, "Open in playground", horizontal scroll, optional line highlights and output pane |
| Inline code | everywhere | mono, subtle background, links when it names an entry |
| Signature | reference, hover, signature help, search rows | wraps one parameter per line past 80 columns; types linked |
| Cost badge | completion, hover, reference, search | `O(log n)` in rendered math, coloured by class, tooltip with the practical time |
| Kind icon | completion, search, outlines | fn, type, field, method, trait, module, keyword, recipe, guide: one glyph each |
| Fact rows | reference, hover | label column (Cost, Empty, Ties, Order, Traps, Related), value column |
| Parameter table | reference, hover, signature help | name, type, default, what to pass |
| Verdict chip | test panel, Learn, corpus | Passed, Wrong answer, Runtime error, Time limit, with icon |
| Diff | test panel, type mismatches | token-level, two colours plus `+`/`-` marks |
| Card | hover, error, search preview | sticky head, scrolling body, sticky foot with actions |
| Callout | docs, Learn | note, trap, "coming from C++/Java/Python" |
| Tabs, segmented control | language switch, panels | remembered per user |
| Side panel | docs beside the editor | resizable, closes with Esc, keeps its own history |
| Empty, loading, error states | every list and panel | one sentence and one action; a skeleton of the final shape |
| Keyboard hint | menus, tooltips | `Ctrl` `K` as key caps, Mac symbols on a Mac |

## Layout

- Three page shapes only: **reading** (side nav, 720 px column, outline), **working** (the
  playground: editor, panels, optional docs panel), **landing** (home, Learn start).
- Breakpoints: 390 (phone), 768 (tablet), 1280 (desktop), 1600 (wide: the outline and the docs
  panel may both show). Every page is checked at 390 and 1280.
- The header is 48 px, the same on every page, and never reflows between pages.
- A popover never leaves the viewport and never covers the line it describes.

## Writing

The words are part of the design (`handbook/guidelines/writing-docs.md` governs them).
Sentence case for every heading and button. Buttons are verbs ("Run", "Copy C++"). No
exclamation marks, no "simply", no jargon the reader was not given. Errors say what happened,
then what to do.

## Accessibility

WCAG 2.2 AA is the floor (site/R14): 4.5:1 text, 3:1 for UI parts and focus rings, a visible
focus ring on everything reachable, every action reachable from the keyboard, names on every
control, no information by colour alone, zoom to 200% without loss.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| D1 | Components use tokens: no colour literal, raw font size or off-scale space. | lint over `web/app`, `web/components` |
| D2 | One implementation of each component in the table above. | lint: a second `<pre>` styler, badge or table style fails |
| D3 | Key screens match their pinned screenshots at 390 and 1280, light and dark. | visual regression in `site.browser` |
| D4 | No layout shift after first paint (CLS under 0.02) on every page type. | browser test |
| D5 | Every token pair in use passes its contrast ratio, in both themes, including caret and selection. | axe plus a token-pair table test |
| D6 | Code is the same size and palette in the editor, a doc block and a hover. | browser test comparing computed styles |
| D7 | No horizontal scroll of the page at 390 px; hit targets at least 44 px on touch. | browser sweep over every route |
| D8 | Every list and panel has designed empty, loading and error states. | story per component, screenshot-tested |
| D9 | The same cost renders as the same badge everywhere. | golden test over one item on four surfaces |

## Prior art

- **Linear, Vercel/Geist, Stripe docs:** quiet neutral chrome, one accent, tight scale.
- **Radix and shadcn/ui** (already in the repo): accessible primitives, tokens as CSS variables.
- **GitHub Primer:** functional colour roles with light and dark parity.
- **MDN and docs.rs:** dense reference pages that stay readable.
- **Zed and VS Code:** popovers that feel part of the editor.
- **Chromatic/Playwright screenshots:** how visual regressions are caught.

## Open questions for Ryan

1. An accent colour: stay neutral (black and white with colour only for meaning, my pick) or
   give CP Lang one brand colour for links and the primary action?
2. Density: the 14 px working size above, or a user setting with Compact and Comfortable?
3. A component gallery page on the site (`/design`), public or internal only?

## Gap from today (2026-12-31)

Have: shadcn tokens for neutrals in both themes, Geist fonts, one grammar palette, contrast
checks (R14), eleven primitives in `web/components/ui`. Missing: verdict, link, cost and
syntax tokens as named roles; the type and space scales as rules; the shared Signature, Cost
badge, Fact rows, Parameter table, Verdict chip, Diff, Card and state components (each
surface styles its own today); every check D1 to D9 except part of D5.

## Changes

- 2026-12-31: first written, after Ryan asked which surfaces still lacked a spec; the same day, the
  current look fixed as the starting point after his review.
