# Tools: the CLI reference

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R3 (generated from the compiler that ships), R15 |

`/tools` documents every `cpl` command. It is reference for the terminal the way the std
reference is for code: generated from the tool, complete, and organised by what the user is
trying to do.

## What good looks like

Mid-contest, a contestant wants to run their solution against a brute force. They search
"stress", land on `cpl stress`, and the first thing on the page is the command they need,
copyable, with the output it prints. Flags are a table below. They never read a synopsis.

## Who arrives

| Arriving as | Question | Answer |
|---|---|---|
| Doing a task | "how do I test against samples / stress / get C++?" | the tools index, by task |
| Knows the command | "what was that flag?" | the flag table, searchable, with defaults |
| From an error or guide | a specific command | deep link to it |
| Scripting | exit codes, `--json` shapes | a "For scripts" section on every command |
| In the terminal | `cpl run --help` | the same text, from the same source |
| Setting up an editor | the language server | `cpl lsp` and its capabilities |

## The index (`/tools`)

Grouped by the contest loop, not alphabet: **Write** (new, fmt, lint, lsp, watch) · **Run** (run,
test, stress, locate, bench) · **Understand** (check, explain, profile, cover, doc) ·
**Submit** (build, submit, judges) · **Maintain** (self, setup, migrate, report). Each row: command, one line, the most common
invocation.

## A command page

```
cpl stress                                   Find an input where two programs disagree
Most common     cpl stress a.cp --brute brute.cp --gen gen.cp            [Copy]
                ▸ output shown: the failing input, both answers, the seed
Examples        five, each a task: "only small n", "a checker instead of equality", …
Arguments and flags    name · value · default · what it does           (filter box)
For scripts     exit codes · `--json` shape with a sample
Related         guide: Stress testing · playground: the Stress tab · `cpl test`
```

- Every example shows its real output, recorded at build.
- A flag row links to the guide section that explains when to use it.
- Where the playground has the same feature, the page says so and links it.

## Worked examples

1. `cpl run`: input from a file or stdin, debug against release, time limit.
2. `cpl test`: samples in files, a failing case with its diff.
3. `cpl stress`: as above.
4. `cpl build` and `cpl submit`: the single-file C++ and what each judge accepts.
5. `cpl explain`: an error code and a lowering.
6. `cpl doc --format json`: the shape, for tool authors.
7. `cpl lsp`: capabilities and editor configuration, linking the setup page.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| T1 | Every command and flag `cpl --help` lists is on the site, and nothing else. | generated; build test (exists) |
| T2 | Every example's command runs and prints the output shown. | build runs them |
| T3 | Every command opens with its most common invocation and has at least three task examples. | lint; gaps in a shrink-only list |
| T4 | Every `--json` output has a documented shape matching `spec/tools/cli.md`. | golden test |
| T5 | `cpl <command> --help` prints the page's content. | CLI golden test |
| T6 | Task words find the command ("brute force" → `cpl stress`). | search benchmark category "tools" |

## Prior art

`gh` and Stripe CLI manuals (examples first); tldr pages (the most common invocations);
Cargo's book (commands grouped by purpose); `clap`-generated help kept identical to the docs;
Docker's CLI reference.

## Open questions for Ryan

None that block.

## Gap from today (2026-12-31)

Have: `/tools` and a page per command generated from `cpl --help`. Missing: grouping by the
contest loop, the most common invocation, examples with recorded output, "For scripts",
related links, tool queries in the search benchmark, checks T2 to T6.


## Changes

- 2026-12-31: first written.
