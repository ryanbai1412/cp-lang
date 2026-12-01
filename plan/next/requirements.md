# Requirements the architecture serves

Draft, 2026-11-30 (Devin). Written from all of `handbook/product/` (25 docs:
vision, journeys, milestones, every area README, doc and use-case list) and
`handbook/principles.md`, before re-reading any design doc, so the
architecture is derived from the product rather than from the code we have.
The last three requirements are Ryan's words.
Each requirement names what it forces on the architecture (→).

## Who and what

Experienced competitive programmers (Codeforces 1500+) using CPL as their
primary language for contests, upsolving and training, instead of a tuned C++
setup. The product is the whole attempt: write, revise, test, debug, submit.
Language, std, CLI, editor, debugger, site and docs are one product (P7).

## Language and compiler

1. **One language, small core, std is an ordinary library.** User libraries
   get every power std has. → No compiler stage branches on a std name;
   behaviour std needs comes from declared roles and an intrinsic table.
2. **Errors: one per root cause**, naming place, rule and fix; fixes are
   edits. First error on the broken line ≥ 99.5%, cascades ≤ 2%. → Error
   poisoning in the checker; diagnostics carry structured fixes; one
   diagnostic registry.
3. **Front end fast:** check of a 200-line file with std < 150 ms cold;
   corpus p95 < 100 ms; whole front end < 500 ms. → Std analysed once and
   cached; per-item work; roughly linear analyses.
4. **Three engines that agree:** a reference interpreter (simplest correct
   meaning), a fast local engine (within 5x of `-O2` C++, traps with locals
   in source terms) and the C++ emitter. Byte-equal output and the same
   first failing check on every program, including input they reject. → One
   IR with one meaning per operation; engines are siblings reading it;
   agreement is a test, never shared code.
5. **Submission:** one deterministic, portable C++17 file per judge
   profile, at most 32 KB (or the judge's limit), no UB, fast to compile.
   → Emitter is a pure function of (optimized IR, profile); size measured
   in the build; determinism double-build test.
6. **Performance of emitted C++:** idiomatic p50 ≤ 1.1x, p95 ≤ 1.2x, max
   ≤ 1.5x of matched C++; tuned max ≤ 1.1x time and memory. Values take the
   fewest bytes their types allow. → A middle end that carries range/domain
   facts, layout decisions and check removal; perf suite against
   `orig.cpp` from day one.
7. **Debug and release agree on valid programs**; release does not trap by
   default. → Checks are IR nodes with a kind; a build profile decides which
   remain, never a different lowering.
8. **Costs and choices visible:** `cpl explain` and hover show
   representation, widths, loop bounds and complexity, marking proven vs
   estimated vs unknown. → Facts with provenance (`Proved`/`Estimated`) as
   a query result, not re-derived by tools.
9. **Ownership rules a contestant can predict** (no "1% I don't understand").
   → Ownership decided in one place, per item, with errors that cite one
   rule; every surprising program is a regression case.

## Editor (one server for every editor and the browser)

10. Completion in every context, **while the file does not parse**; hover
    with type, declaration, cost and options; signature help; definition and
    references into std sources; rename; inlay hints; quick fixes.
11. Keystroke to diagnostics p95 < 50 ms at 500 lines.
    → Lossless syntax tree with error recovery; item identity stable across
    edits; per-item queries with early cutoff; the editor and CLI read the
    same answers (no second analysis).

## CLI (one binary, one front end, one file layout)

12. Commands: check, fix, migrate, run, test, watch, stress, locate, build,
    submit, judges, explain, profile, bench, cover, fmt, lint, new, fetch,
    lsp, dap, setup. `--json` wherever results print. `d.cp` + `d.tests/`
    shared by all. Competitive Companion import. Interactive problems
    first-class. → Tools are thin clients of one API; one JSON schema; one
    config schema (`cp.toml`).
13. `cpl run` of a 200-line file, warm, samples in < 300 ms. Works with no
    C++ compiler installed. → Local runs on the engine, not g++.

## Debugging loop (J7, the differentiator)

14. Stress: generate inputs from the program's own `read()` types, judge by
    brute (`@alt`), checker (`@check`), interactor (`@interactor`) or
    crash/timeout; custom `@gen`; parallel; shrink; save as a test; saved
    cases first; `--explain` names the first diverging value and its lines.
    → An `input_spec` query from the checked program; entry points by role;
    cancellable, deterministic runs. Also: multitest, real-number answers,
    a brute in another language, never blaming the solution for input its
    reader rightly rejects, flagging interpreter vs judge C++ disagreement,
    running from the editor and in the browser, with no C++ compiler.
    → The reader's types validate inputs (one input model shared by run,
    stress and the generator).
15. Traces of every change, print and call in program names, filtered;
    DAP stepping; replay (backwards) at ≤ +20% over an untraced run. → One
    execution-event model emitted by the engine; value display in source
    terms owned by one module.

## Site and docs

16. Compiler and language server in the browser (wasm ≤ ~1.8 MB gz):
    playground with check, run, trace, stress, C++ view, share links.
    → Every compiler stage is pure (no fs, env, threads, clock) so it runs in
    wasm with identical answers.
17. Reference generated from sources: std docs, spec, errors, lints;
    every example runs. → A std doc model read by hover, completion and site.
    Playground keeps work across reloads, shares links, and is usable
    before wasm has loaded.

## Standard library

18. One vocabulary over every sequence shape; positions keep their index
    type; options are named arguments; views never copy, in the local engine
    as in C++ (slicing under `cpl run` is O(n²) today); stated costs are
    tested at n = 10⁶; a user `impl Ord` is honoured by `sort` and `max`.
    → Trait dispatch is uniform for std and user types; engine performance
    tests per stated cost.

## Fix, format and lint

19. **Fix:** every fix is marked safe or needs-a-choice; `cpl fix` applies
    safe error fixes, re-checks, then safe lint fixes; a fix never changes
    output or adds an error (checked over all conformance); the editor's
    preferred quick fix is the one `cpl fix` applies; `cpl migrate` runs
    library codemods across files. → Fixes are structured data on every
    diagnostic; one edit engine shared by fix, lint, rename, codemods.
20. **Format:** one style, two knobs (`indent_width`, `line_width`);
    idempotent; a one-line edit reformats only that line; selection and
    on-type formatting; formats files that don't parse without fusing
    tokens; keeps CRLF and comments; identical in CLI, editor, playground
    and docs. → fmt is a pure fn of the lossless tree (trivia kept), in
    wasm.
21. **Lint:** ~117 lints, each with `before`/`after`/`near_miss` records;
    findings one per root cause; levels from defaults, groups, `cp.toml`
    and scoped `with lint(..)`; **libraries declare their own lints with
    `@lint`** that behave like built-ins; bound lints produce witness
    inputs that stress and tests reuse; fast enough per keystroke; read the
    checker's types, never written types. → Lints are clients of the facts
    API; a lint model that user code can extend; lint levels resolved by
    one owner.

## Long term (J10)

22. Personal libraries with std's powers; pins; old solutions rebuild byte
    for byte; codemods to migrate. → Inputs (std, libraries, config) are
    explicit, versionable snapshot inputs, never ambient files.
23. Linux, macOS, Windows; installers; stable and edge channels.

## Engineering requirements (from Ryan, for the codebase itself)

24. Clean code that lasts: one owner per fact, small public surfaces,
    no shims or fallbacks, delete what is replaced.
25. Many agents will work on it: guardrails are mechanical and cheap (crate
    edges, visibility, purity, size caps, a status table that only gets
    better), so slop fails fast without slowing anyone.
26. Fast iteration: local loop < 1 min, hooks seconds, < 5 min per hour on
    tests and process; full suites in CI or background; red main is
    acceptable, low code quality is not.
