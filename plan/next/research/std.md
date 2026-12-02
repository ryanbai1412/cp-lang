# Research: std as data

## Owes

- `lang.std-ordinary`, `lang.user-libraries-equal`, `std.user-impls-honoured`,
  `std.views-never-copy`, `std.one-vocabulary` (one way per job), `std.stated-costs`, `std.library-checker-speed`, `front.check-latency` (std must not
  dominate check time).

## Today

- `std/`: 63 `.cp` files, 60,268 lines; 49 `@role(...)` uses (34 distinct roles), 53
  `@intrinsic` fns. `std/GAPS.md` lists 2 compiler gaps (bag split/join; `seq`
  `filter`/`map`/`items` still lowered as built-ins by the *old* pipeline,
  `crates/cpl-ir/src/lower/call.rs`).
- Loaded as ordinary snapshot data through queries `StdParsed`, `StdIndexed`, `StdRead`,
  `StdImports`, `StdDecls`, `StdVariadics`, `StdRecords`, `StdComponents`, `StdDeclared`
  (`impl Query for` in crates/cpl-driver*). `cpl-std` provides the files and a hash
  (`cpl-driver --std-hash`).
- Std bodies are checked by the new pipeline: `cpl-driver --std-modules`
  (`crates/cpl-driver/src/main.rs:45`, facade `std_unchecked`).

## Measured

- `cpl-driver --std-modules`: 9.4 s, 981 MB RSS; **190 diagnostics in 15 of 62 modules**: seq 44,
  prefix 40, poly 29, algebra 25, graph 16, segtree 8, dp 6, lazy 5, others fewer.
  So about a quarter of std modules do not yet pass the new checker/ownership.
- Std declarations dominate `print(1)` latency (items note).

## Defects

1. 190 std diagnostics: std is not yet valid under the language it ships with. These are the
   same false E06xx/E0302 families seen in conformance (ownership note).
2. No persisted std artefact; every process pays std parse + declare.
3. `seq` views partly built into the old pipeline's lowering (GAPS.md); on the new pipeline the
   equivalent needs checking.
4. `std-models` cases double as std's tests; there is no per-module std test inventory.

## Decisions

- Std is ordinary source, no privileged names: holds (one std-name literal in the compiler).
- `T: Copy` std rewrite (WIP branch `devin/copy-std-wip`): open.

## Questions for design

1. Std artefact: precompiled declarations (and checked bodies) embedded in the binary, keyed by
   `cpl_std::hash()`, invalidated when std or the compiler changes.
2. Gate: "every std module checks clean" as a blocking check with a shrinking allowlist.
3. Std test layout: doc examples + per-module cases, run by the one runner.
