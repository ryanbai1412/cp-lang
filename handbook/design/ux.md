# Learner and contest UX design

| | |
|---|---|
| Kind | Design |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31): the best UX we can find, from first principles and prior art; each spec ends with its gap from today |
| Describes | every surface a learner or contestant touches in the browser and editors: `web/`, `crates/cpl-lsp` presentation, `editors/` |

The journeys (`handbook/product/journeys.md`) say which moments matter. They do not say what a
good hover, search result or reference entry looks like, and without that each surface drifts
on its own. This document maps every surface, states the ideas they all share, and points to
one spec per surface in `ux/`. The specs describe the target, not today's site.

## What good looks like

A Codeforces 1700 who writes C++ tries CP Lang on a Sunday. They never read a manual. The home
page shows a real solution beside its C++; the tour has them running code in a minute. When
they type `lower_bound`, completion offers `first_ge` and tells them why. When they point at
`dijkstra`, a card shows how to call it, what comes back and how to read it, what it costs,
and which neighbour handles negative weights. When they print an optional, the error says
what is true of their value and fixes it with one key. When they run, their samples pass or
show a diff. Everything they see about one item (search row, completion row, hover card,
signature strip, reference entry, error) says the same thing in the same words, because it
is the same content cut to fit. An hour later they submit a real problem.

## The ideas every surface shares

1. **One content model, many cuts.** What we know about an item is a fixed list of parts
   (`ux/docs-reference.md`: summary, short, signature, parameters, returns, examples, cost,
   empty/ties, traps, related, elsewhere). A surface shows a cut of it; nothing is authored
   per surface. So most UX work here is *writing those parts for std* under a lint.
2. **Layered: glance, scan, study.** Each surface answers in its first line or row, organises
   the rest under fixed labels, and puts the full depth one click away. Verbose is fine;
   unorganised is not.
3. **About this use.** Wherever the checker knows more (solved types, arguments passed, where
   a value came from, whether a trap can apply), the surface shows the item as used here.
4. **Their words in, our words out.** C++, Java, Python, algorithm and task vocabulary is accepted
   everywhere from one table (`ux/docs-idioms.md`), and every answer teaches our name.
5. **Costs are visible at the point of choice.** Every member shows what reading or calling
   it costs: "field · O(1)", a method's cost, a named copy. A computed property never passes
   for a field.
6. **Every dead end has a way out.** An error offers a fix; a search miss offers the nearest
   thing; a hover links to related tools; a failed test shows the diff.
7. **Docs come to the code.** Help appears beside the program (cards, side panel), and the
   program is never navigated away from or lost.
8. **Familiar hands.** Keys and editor behaviour match VS Code by default, and the user's own
   setup (keymap, font, how much the editor talks) is honoured everywhere.
9. **Same look everywhere.** Code is coloured by the one grammar; types are written as the
   program writes them (never `T0`, module paths or internals); std names are links (an
   item's own member never links elsewhere); math is rendered; fixed section labels.
10. **Checked, not hoped.** Every rule in a spec names its check. Whole-surface sweeps
    (every std name hovered, every alias searched and completed) beat single cases.

## How it works

1. **Journeys rank surfaces.** Contest-time surfaces (completion, hover, errors, run, search)
   come before ones a learner meets once.
2. **One spec per surface** in `ux/`, all in the same shape: what good looks like (a story),
   who arrives and what they are asking, principles, anatomy (layout, colour, line breaks),
   worked examples for every kind of case, behaviour (keys and clicks), states (loading,
   broken, narrow), where each part comes from, rules with checks, prior art, open questions,
   and the gap from today.
3. **Rules become checklist rows.** Each spec's rules join
   `handbook/guidelines/site-checklist.md` (docs and site) or a new editor checklist as they
   are built, each with its test. The spec keeps the reasoning; the checklist is the gate.
4. **Polish passes test the specs** (`research/polish/PROTOCOL.md`): a cold walk either finds
   the site failing a spec (fix the site) or a spec failing a user (change the spec).
5. **The gap lists are the work list.** Ordered by journey, they become the next passes.

## Journeys that cross surfaces

The second pass over every surface found the same missing journeys from several sides. The
first pass followed one path: learn, write a call, run the samples. These are the others;
each is designed in the specs' "Second pass" sections.

| Journey | What the user is doing | Surfaces that carry it |
|---|---|---|
| **Debugging a wrong answer** | samples pass or fail; find out why | run (stress, compare modes, pinned failing case), hover (last-run values), editing (print lens, history) |
| **Too slow** | find the hot line, judge the growth | run (scale run, per-line counts), diagnostics (cost lints), reference (practical times) |
| **Revising** | the first idea was wrong; the DP needs a dimension | editing (refactors, history with results), hover (usages), learn (solutions shown as revisions) |
| **Porting what I have** | a template or an old C++ solution | idioms (paste a file, macros, false friends), diagnostics (grouped fixes), learn ("bring your template") |
| **Reading others' code** | shared programs, model solutions, the corpus | hover everywhere code is shown, shell (read-only shares, copy), learn (solution library) |
| **Several problems in a contest** | A, B, C against the clock | editing (tabs, templates), run (limits, per-problem cases, save solved), settings (Contest preset) |
| **Contest-day reliability** | nothing may break or need the network | shell (offline-ready, no forced reloads), reference (offline, printable notebook) |
| **From learner to expert** | the same person needs less over time | settings (Learner / Contest presets), hover (adaptive depth), completion (quiet mode), reference (density) |
| **An assistant writes it** | the user asks an LLM for CP Lang | reference (text form, `llms.txt`), idioms (table as text) |
| **Getting help, giving feedback** | stuck, or the docs were unclear | shell (help, report), hover and reference (report this), diagnostics (copy as text, internal-error report) |
| **Building speed** | knows it, still slow | learn (timed drills, daily problem), editing (snippets, shortcuts sheet) |

---

# Reference

## Surface map

| Surface | Spec | Question it answers | Journeys |
|---|---|---|---|
| Hover | `ux/editor-hover.md` | what is this, how do I use it, what do I get back | J2, J5 |
| Completion and auto-import | `ux/editor-completion.md` | what can I write here; what is our name for it | J5 |
| Signature help | `ux/editor-signature.md` | what goes in this argument | J5 |
| Diagnostics and quick fixes | `ux/editor-diagnostics.md` | what's wrong, in my terms, and what do I write | J5, J7 |
| Editing: keys, Find, Format, navigation | `ux/editor-editing.md` | do my hands still work | J5 |
| Run, tests, output, C++, Share | `ux/editor-run.md` | is it right on the samples; what do I submit | J6, J9 |
| [Playground stress testing](ux/editor-stress.md) | `ux/editor-stress.md` | samples pass; what tiny input breaks my solution | J7 |
| [Time-stepping debugger](ux/editor-debugger.md) | `ux/editor-debugger.md` | when did this value change, and why | J7 |
| Settings | `ux/site-settings.md` | can I make this mine | all |
| Search | `ux/docs-search.md` | where is the thing I need, in my words | J2, J5 |
| Reference: entry, type, trait, module | `ux/docs-reference.md` | exactly how does this work | J2, J5 |
| Learn: tour, chapters, guides, recipes, practice | `ux/docs-learn.md` | how do I become productive | J1-J3 |
| Idiom table | `ux/docs-idioms.md` | what is CP Lang's word for what I know | J2 |
| Site shell: home, navigation, loading, themes, phone | `ux/site-shell.md` | where am I, where next | all |
| Design system: type, colour, space, components | `ux/site-design-system.md` | does this look and feel like one product | all |
| Quality bar: what done means, budgets, reviews | `ux/site-quality.md` | is this finished | all |
| Error pages | `ux/docs-errors.md` | why is this an error, and every way out | J5, J7 |
| Guides and live examples | `ux/docs-guides.md` | explain this one topic, and let me try it | J2 |
| Coming from C++, Java, Python, Rust | `ux/docs-coming-from.md` | turn what I know into this, in one sitting | J1, J2 |
| Corpus | `ux/docs-corpus.md` | does it hold up on real problems; show me a real use | J1, J2 |
| Spec pages | `ux/docs-spec.md` | what exactly is the rule | J2 |
| Setup | `ux/site-setup.md` | get this onto my machine for a contest | J3 |
| Tools: the CLI reference | `ux/site-tools.md` | which command, which flag | J6, J7, J9 |

The VS Code extension shows the same hover, completion, signature and diagnostics content;
where it cannot lay out a card, it shows the same parts in the same order as markdown.

## What the specs ask of std docs

The largest shared gap is content. These parts do not exist yet in std's doc format and are
needed by several surfaces at once:

| New part | Used by |
|---|---|
| a line per parameter (meaning + example value) | hover, signature help, reference |
| `short:` (≤ 6 words) | completion rows, search rows, module indexes |
| `see:` with reasons | hover Related, reference Related, search |
| field docs | hover, completion, reference |
| multi-line examples with why-comments | hover, reference, Learn |
| variables named beside a cost | hover, reference |
| a plain-words phrase per trait used as a bound | errors, signature help, reference |
| "main members" order on a type | hover Returns, completion groups, reference |
| syntax cards (operators, keywords, annotations) | hover, search, reference |
| "when to pick it" on each fix | diagnostics |

## Decisions these specs need from Ryan

Each spec ends with its own open questions. The ones that change scope most:

1. Playground: test cases with expected output as the default panel (`editor-run.md`).
2. Docs open in a side panel beside the editor (`site-shell.md`, `editor-hover.md`).
3. Anonymous usage logging for search misses and error-to-fix rate (`docs-search.md`,
   `editor-diagnostics.md`).
4. In-browser graded practice with saved progress (`docs-learn.md`).
5. Type search (`docs-search.md`).
6. Should `print` of an optional just work (`editor-diagnostics.md`; a language decision).

## Suggested build order

1. Std doc format: parameter lines, `short:`, `see:`, field docs; lint and gaps list.
2. Hover card and completion rows (they share the card and the new parts).
3. Diagnostics: situation-first wording for the top codes, fixes with "when", the error card.
4. Playground test cases and diff.
5. Search result rows and remaining categories.
6. Reference layout changes (parameters, returns, related, module "pick by problem").
7. Settings and the parity table's remaining rows.
8. Learn: tour, side-by-sides, grading, progress.

## Changes

- 2026-12-31: written after the polish-pass-2 hover findings; rewritten the same day in
  depth after Ryan's review ("we can think way deeper about the user experiences"); a second
  pass over each surface added the journeys that cross surfaces.
