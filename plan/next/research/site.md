# Research: docs, wasm, site, playground

## Owes

- `site.wasm-pure`, `site.wasm-size`, `site.playground` (usable before wasm loads),
  `docs.generated` (std reference from `///`), `docs.chapters` (every handbook example runs).

## Today

- `cpl-wasm` 2,659 lines, 22 tests: front end, debug interpreter and C++ back end behind one
  `Playground` interface answering JSON; depends on `cpl-facade`, `cpl-lint`, `cpl-lsp`,
  `cpl-stress` (Cargo.toml), so it is old-pipeline.
- `cpl-doc` 2,890 lines, 40 tests: docs from `///` comments; uses old and new syntax.
- `web/`: Next.js site (`app/`, `content/`, `worker/`, `tests/*.mjs` for completion parity,
  diagnostics, lint fixes, a11y). `site.yml` runs on `workflow_run` and cron `23,53 * * * *`.
- `web/doc-examples-failing.tsv`: **754 doc examples fail on cpl-driver** (755 lines incl.
  header), e.g. `algebra.each` fails with `E0201 unknown name fields` inside std.

## Measured

- 754 failing doc examples (above). wasm size: not measured this session.

## Defects

1. wasm and doc depend on the old pipeline and on lint/lsp/stress crates directly rather than
   on the api.
2. Doc examples are a large failing list outside the status file.
3. The site rebuilds twice an hour by cron regardless of change.

## Questions for design

1. wasm = api compiled to wasm, nothing else; size budget measured in nightly.
2. Doc examples become cases (`doc/<path>#n` rows), run by the one runner.
3. Site deploy only on change to `web/` or docs.
