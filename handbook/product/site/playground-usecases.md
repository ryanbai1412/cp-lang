# Playground use cases

### play/U1: run a program on an input without installing
Need: try an idea in the browser and see its output and time.
Design: editor, input pane, Run (Cmd+Enter); the in-page compiler runs it as `cpl run` would.
Milestone: M1-critical. Status: supported
Evidence: integration `web/tests/smoke.mjs`; differential in `web/scripts/gate.mjs` (browser and `cpl run` agree on stdout and success)

### play/U2: see an error while typing, as the CLI would report it
Need: find out the program is wrong before running it.
Design: live diagnostics with the code, message and help of `cpl check`, linked to the error page.
Milestone: M1-critical. Status: partial (the editor shows the language server's diagnostics; the browser test that compared them with `cpl check` used `cpl explain`, cut from release 1 until `cpl explain`/`lint`/`build`/`stress` return (plan/next/design/cli.md 10.5))
Evidence: none until it returns

### play/U3: see a lint and apply its fix in place
Need: learn the idiomatic form without leaving the editor.
Design: lint underline, tooltip with the fix, one click applies `cpl lint`'s edits.
Milestone: M1-differentiating. Status: missing (cut from release 1 until `cpl explain`/`lint`/`build`/`stress` return (plan/next/design/cli.md 10.5))
Evidence: none until it returns

### play/U4: discover a std function while typing
Need: find the operation you want from what you are holding.
Design: completion after `.` and in names, with signature, named options and cost; parameter hints; inlay types.
Milestone: M1-critical. Status: partial (recall is a ratchet below 100%)
Evidence: integration `web/tests/intelligence.mjs`; `crates/cpl-cases-bin/tests/editor_replay.rs`

### play/U5: jump from code to its documentation
Need: read the exact contract of a call you are looking at.
Design: Cmd+click (or Cmd+K then Cmd+click for a new tab) opens the std reference entry.
Milestone: M1-critical. Status: supported
Evidence: integration `web/tests/intelligence.mjs`

### play/U6: get the C++ to submit
Need: submit to a judge that only takes C++.
Design: Copy C++ builds the program for its judge (`// judge:`) with every check off and copies
the one file, headed by a generated-by-CP-Lang note and the CP Lang source; one line gives its
size against the judge's source limit, and over the limit it still copies and the line warns. Show the C++ opens the file.
Milestone: M1-critical. Status: partial (the build is tested; the button is not, and library-heavy programs are still over the limit)
Evidence: integration `crates/cpl-wasm/tests/smoke.mjs` (a build's C++, its source header, size and judge)

### play/U7: find why a run trapped or went wrong
Need: see the state that first went wrong.
Design: trap message with local values; Trace tab with the step-by-step state.
Milestone: M1-differentiating. Status: partial (one trap and one trace are tested)
Evidence: integration `web/tests/smoke.mjs` (a trap's message, the Trace viewer opening and replaying an edited call)

### play/U8: find an input where the solution is wrong
Need: a counterexample before rewriting.
Design: Stress tab: solution against a brute force on generated small inputs, the first disagreement shrunk.
Milestone: M1-differentiating. Status: missing (cut from release 1 until `cpl explain`/`lint`/`build`/`stress` return (plan/next/design/cli.md 10.5))
Evidence: none until it returns

### play/U9: keep the work across a reload
Need: not lose a half-written solution.
Design: drafts saved per editor until Reset.
Milestone: M1-critical. Status: supported
Evidence: integration `web/tests/drafts.mjs`

### play/U10: share a program with someone
Need: show a teammate or a forum the exact code and input.
Design: Share makes a short link that opens the same code and input; with the share service down it copies the full link, which needs none.
Milestone: M1-differentiating. Status: supported
Evidence: integration `web/tests/smoke.mjs` (a shared link reopens the same code and input); `web/tests/resilience.mjs` (the share API down)

### play/U11: use it on a phone or from the keyboard alone
Need: read and run code on a phone, or without a mouse or sight.
Design: layout fits 390 px; every control has a name and a key; WCAG 2 AA contrast.
Milestone: later. Status: partial (25 known axe-core violations)
Evidence: integration `web/tests/phone.mjs`, `web/tests/a11y.mjs`

### play/U12: start working before the compiler has loaded
Need: type immediately on a slow connection.
Design: the editor is usable at once; checks and Run start when the compiler arrives, with a visible loading state.
Milestone: later. Status: partial (no test of the loading state)
Evidence: integration `web/tests/page-weight.mjs` (bytes before first edit)
