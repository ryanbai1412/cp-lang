# Setup: from nothing to a local contest loop

| | |
|---|---|
| Kind | Design (target) |
| Owner | site |
| Status | Target design, draft for Ryan's review (2026-12-31) |
| Rules today | site/R5 (links) |

The browser needs no setup, and that stays the first path. This page is for the contestant who
has decided to use CP Lang for real contests: their editor, their terminal, the judge.

## What good looks like

They copy one line into a terminal. A minute later `cpl run a.cp < in.txt` prints an answer.
The page then walks them, in order, to the three things a contest needs: the editor showing
errors as they type, sample tests running with one key, and a file they can submit. Each step
ends with a command whose expected output is shown, so they know it worked. Ten minutes, no
dead ends, no decisions they are not equipped to make.

## Who arrives

| Arriving as | Need | The page's answer |
|---|---|---|
| Convinced by the playground | "get this on my machine" | one-line install per platform, detected and preselected |
| Before a contest | "is my setup complete?" | the `doctor` command (a proposed `cpl` subcommand, **missing** today) and the checklist |
| VS Code user | the extension | one click, then a 30-second tour of what it adds |
| Vim, Neovim, Helix, Emacs, JetBrains, Zed user | the language server in their editor | a copyable config block each |
| On a locked-down or school machine | no install rights | "stay in the browser": offline playground, what works |
| On a phone or tablet | install as an app | the installable web app |
| Something failed | the fix | troubleshooting keyed by the exact error text |
| Updating | "what changed?" | `cpl self update`, link to releases |

## Design principles

1. **One recommended path, alternatives folded.** The detected platform's command is shown
   first; others are a tab away. No list of five equal options.
2. **Every step is verified.** Each ends with a command and its expected output.
3. **The contest loop is the goal, not installation.** The page ends when a sample test passes
   and a C++ file is ready to submit, not when a binary exists.
4. **Nothing to build from source for a user.** Prebuilt binaries; building is for contributors
   and lives in the repo.
5. **Same settings as the site.** Keymap, format on save and hover detail carry the same names
   (`site-settings.md`).

## Anatomy

```
Set up CP Lang                                   [macOS] [Linux] [Windows] [Browser only]
1  Install      curl … | sh                      [Copy]      ✓ check: cpl --version → cpl 0.3.0
2  Your editor  [VS Code] [Neovim] [Helix] [Zed] [JetBrains] [Emacs]
                Install extension →               ✓ check: open hello.cp, hover `print`
3  First run    cpl new a && cpl run a.cp < a.in  ✓ expected output shown
4  Samples      cpl test a.cp                     ✓ 2/2 passed
5  Submit       cpl build --cpp a.cp > a.cpp      which judges accept it, size limits
6  Templates    your snippets and template file
Check everything: the doctor command        Troubleshooting ▾        Update: cpl self update
```

## Worked examples

1. macOS with VS Code: three commands and one click; the whole page fits one screen.
2. Windows: installer or `winget`; PATH pitfalls called out before they bite.
3. Neovim: an `lspconfig` block that works pasted as is, plus tree-sitter highlighting.
4. No install rights: the browser path, with "works offline once loaded" explained.
5. the `doctor` command reporting a missing C++ compiler: the exact install line for that platform.
6. Competitive Companion: fetching samples from a problem page into `cpl test`.
7. Codeforces, AtCoder and others: which C++ standard to select when submitting.

## States

Platform not detected: tabs with none preselected. A step's check fails: the troubleshooting
entry for that output opens in place. Offline: the page is in the offline bundle.

## Rules and their checks

| Rule | Statement | Check |
|---|---|---|
| S1 | Every command on the page runs as written on a clean machine of its platform. | CI job per platform runs the page's commands |
| S2 | Every step shows a check and its expected output, and they match the released binary. | same job compares output |
| S3 | Every editor config block is loaded by that editor in CI and produces a hover. | editor smoke tests |
| S4 | A new user reaches a passing sample test in under ten minutes. | cold walk, timed |
| S5 | Every error the `doctor` command can print has a troubleshooting entry. | generator test |
| S6 | The version shown on the page is the latest release. | build reads the release |

## Prior art

rustup.rs (one command, platform detected); Bun and Deno install pages; Tailwind's
framework-tabbed install guide (steps with verification); `flutter doctor`, `brew doctor`;
Zed and Helix language docs for editor config blocks.

## Open questions for Ryan

1. Which editors beyond VS Code do you want held to S3 from day one?
2. Prebuilt binaries for which platforms first?

## Gap from today (2026-12-31)

Have: a setup page that says to build `cpl`, install the extension and set up the loop.
Missing: prebuilt one-line installs, platform detection, per-step checks, editor tabs beyond
VS Code, the `doctor` command, troubleshooting by error text, the submit step per judge, all checks.


## Changes

- 2026-12-31: first written.
