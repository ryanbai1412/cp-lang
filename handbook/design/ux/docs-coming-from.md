# Coming from C++, Java, Python or Rust

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R1, R19 |

`/learn/from/<language>` is the first page for someone who already competes in another
language. It is the on-ramp: it turns what they know into CP Lang in one sitting and hands
them to the course, the idiom table and the playground. The idiom table (`docs-idioms.md`) is
the lookup; this is the guided first hour.

## What good looks like

A Java contestant picks "Java". The page speaks Java: `Scanner` and `long` overflow, not
`cin` and `long long`. In twenty minutes they solve five small problems, each showing their
Java beside the CP Lang they are about to write, each teaching two or three things. They
finish knowing how to read input, loop, index, use a map and call a std algorithm, and what
CP Lang will catch for them that Java did not. The last screen sends them to the chapters
that matter most for a Java programmer.

## Who arrives

| From | What they bring | What the page must address first |
|---|---|---|
| C++ | STL, macros, a template, UB scars | no template needed; ranges for overflow; `first_ge` for `lower_bound`; speed is the same |
| Java | collections, `long`, boxed types, slow I/O habits | no boxing; fast input by default; `SortedMap` for `TreeMap`; no `null` |
| Python | brevity, big ints, comprehensions, TLE scars | as short, at C++ speed; types only at the edges; ints are sized by their range |
| Rust | ownership, iterators, `Option` | lighter borrowing; index spaces; `?T` and `??` |
| Kotlin, Go, C#, JavaScript | close to one of the above | "closest to" pointer, no separate track |

## Design principles

1. **Speak their language first.** Every example shows their code, then ours. Their names
   for things are used in the prose and are searchable.
2. **Problems, not syntax tours.** Five graded problems in rising order carry the teaching;
   notes sit beside the problem that needs them.
3. **Lead with what they gain.** Each track opens with the three bugs or chores of their
   language that CP Lang removes, with a ten-line demonstration of each.
4. **Name the false friends early.** What looks the same and is not (`%` on negatives against
   C++ and Java, integer division against Python, sort stability).
5. **One sitting.** Twenty to thirty minutes, progress saved, resumable.
6. **Then hand off.** A track-specific path through the course, their idiom table, and
   "bring your template".

## Anatomy

```
Coming from  [C++] [Java] [Python] [Rust]                         problem 2 of 5  ●●○○○
What you'll stop doing     long overflow · Scanner TLE · null checks      (three live demos)
┌ Your Java ──────────────────────┬ CP Lang ─────────────── [▶ Run] [Check] ┐
│ int n = in.nextInt(); …         │ (they write here; samples graded)       │
└─────────────────────────────────┴─────────────────────────────────────────┘
Notes for Java programmers   • ranges at `read` replace `long` • …        Hint ▸  Solution ▸
After this:  your path through Learn · Java idiom table · bring your template · playground
```

## Worked examples

1. C++: sum with overflow; `lower_bound`; a `map` count; BFS on a grid; a DP table.
2. Java: the same five, with `Scanner`, `HashMap<Integer, Integer>`, `ArrayDeque`.
3. Python: the same five from list comprehensions and `Counter`; the note on speed.
4. Rust: where borrowing is lighter and where index spaces replace `usize`.
5. A false friend: `-7 % 3` in each language beside ours, run live.
6. The hand-off screen for Java: the chapters ordered for them.

## States

Language not listed: "closest to" with a one-line reason. Returning: resumes at the last
problem. Compiler loading: the comparison is readable at once.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| F1 | Every track has the same problems, each with that language's solution, notes and tests. | type-checked data; build test |
| F2 | Every "their language" snippet compiles in that language. | CI compiles C++, Java, Python, Rust snippets |
| F3 | Every CP Lang solution passes its tests; every hint links to docs (R19). | build |
| F4 | Every foreign name used in a track's prose is in the alias table. | generator test against `inventory.md` |
| F5 | Each track lists at least three false friends, each with a live demonstration. | lint |
| F6 | Progress persists and resumes. | browser test |
| F7 | A newcomer finishes a track in under 30 minutes. | cold walk, timed, one per language |

## Prior art

Kotlin's "for Java developers" and Swift's "for Objective-C"; Rust's "for C++ programmers"
guides; Go's "for Java programmers"; Learn X in Y minutes; Exercism's language tracks;
Rustlings (small graded problems in order).

## Open questions for Ryan

1. Is Rust a first-class track beside C++, Java and Python, or a "closest to" pointer?

## Gap from today (2026-12-31)

Have: `/learn/from/` for C++, Python, Java and Rust with shared problems, each language's
code and notes, graded in the browser. Missing: the "what you'll stop doing" openers, false
friends, saved progress, the hand-off screen per language, Java names in the alias table
(added 2026-12-31) and a Java idiom view, checks F2, F4, F5, F7.

## Changes

- 2026-12-31: first written.
