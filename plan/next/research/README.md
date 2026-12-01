# Research notes

One note per area, written before any design (plan/next/process.md step 1 redone,
Ryan 2026-12-01: "we jumped the gun ... havent been doing thorough research").

Each note has these sections, in order:

1. **Owes:** the requirement ids (`requirements.toml`) and product-doc lines the area serves.
2. **Today:** how the code does it, read from the code: crates, modules, entry points,
   data types, line counts. Every claim cites `path:line` or a command's output.
3. **Measured:** numbers (time, memory, sizes, case counts), with the command.
4. **Defects:** known bugs, gaps, duplication, wrong boundaries, with evidence.
5. **Decisions:** past design calls (`decisions.md`, `handbook/design/`) and whether
   the reason still holds.
6. **Questions for design:** what the design must decide, with the options seen.

Exit for the research step: every requirement id is cited by some note's *Owes*,
and no claim lacks a citation.

| Area | Note |
|---|---|
| syntax | syntax.md |
| items (names, modules, signatures) | items.md |
| check (types, traits, domains, facts) | check.md |
| own (ownership) | own.md |
| IR, lower, link, opt | ir.md |
| interp, engine | run.md |
| C++ backend, judge profiles | cpp.md |
| std as data | std.md |
| db, driver, incremental | db.md |
| api, facade, JSON | api.md |
| cli, contest | cli.md |
| lsp, editors | lsp.md |
| fmt, lint, fix | fmt-lint.md |
| stress, trace, replay | stress-trace.md |
| doc, wasm, site, playground | doc-wasm.md |
| tests, CI, dev loop | tests.md |
