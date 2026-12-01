# Design: tools over the api

Status: design draft. Tools' obligations come from `spec/tools/*.md` (requirements, read);
section 7 compares with prior structure designs and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `engine.no-cxx-needed`, `editor.features`, `editor.clients`, `cli.commands`, `cli.layout`, `cli.multitest-interactive`, `cli.config`, `debug.wrong-answer-loop`, `site.wasm-size`, `site.playground`, `docs.generated`, `docs.chapters`, `fmt.pure`, `lint.library-declared`, `lint.records`

## 1. Shape shared by every tool

- Depends on `cpl-api` (and `cpl-syntax` tree types for fmt only), never on another tool or a
  compiler crate. Enforced by `arch.toml` edges.
- A tool is a library crate with one entry fn per command or request plus a thin binary or
  protocol adapter; tests call the library, not the binary, except a few process-level smoke
  tests per tool.
- Output text and JSON come from the api's printers and schema; a tool never formats a type or
  a diagnostic itself.

## 2. Per tool

| Tool | Owns | Reads from api | Notes |
|---|---|---|---|
| `cli` | argument parsing, project layout (`cp.toml`, problem dirs), command dispatch, exit codes, `--json` | everything | one binary `cpl`; `cpl-next` binary deleted at cutover; depends on tool libraries, they never depend on it |
| `contest` | judges, fetch/submit, sample files, multitest and interactive flows | `program`, `run_many`, `cpp` | judge network behind a trait; fake judge in tests |
| `lsp` | LSP protocol, document sync, position encoding, request cancellation, settings | `FileApi` queries, `edit`, `costs` | no compiler logic; every feature is one api call plus conversion |
| `fmt` | layout of the tree | `syntax` | pure fn `format(tree, config) -> String`; idempotent; meaning-preserving (checked by api) |
| `lint` | rules over syntax + api facts (types, roles, costs) | `syntax`, `type_at`, `facts`, `costs` | rules are data where possible (`@lint` in std); witnesses run to prove a finding |
| `fix` | apply fix rounds to a fixpoint | `diagnostics`, `edit` | shared by `cpl fix`, `lint --fix`, editor, `migrate` |
| `stress` | generation from the input model, alternatives, checkers, shrinking, seeds, `locate` | `input_model`, `run_many`, `Job` substitution | deterministic by seed |
| `trace` / `dap` | trace file format, filters, replay UI, DAP protocol | `record`, `replay`, `show`, `eval` | one trace format for CLI, DAP, editors, site |
| `doc` | docs generation, examples as cases, search with aliases | `std_items`, inventory | examples run by the case runner |
| `wasm` | the playground: api compiled to wasm + JS bindings | api only | size budget nightly; no tool crate inside except fmt |
| `site` | static site build | `doc` output, wasm bundle | deploy on change only |

## 3. Process-level flows (J-journeys)

- `cpl new / test / run / submit` on a fresh machine without a C++ compiler (engine), offline
  (cached judge data), with CRLF and non-ASCII paths (testing I11).
- Friend-run acceptance (`accept.friend-run`): scripted end-to-end session over 5 problems on
  the CLI and editor, nightly.

## 4. Tests

Per testing design rows: CLI flows against a fake judge; LSP protocol transcripts plus api-level
feature suites; fmt idempotence and meaning preservation over the corpus; lint fires/quiet/fix
cases plus witness validation; stress self-tests with planted bugs; trace replay reproduces
output; docs examples as cases; wasm size and purity; site link check.

## 5. Budgets

`cpl run` of a 200-line program from cold < 300 ms without C++; tool crate edit rebuilds only
that tool and `cli` (< 20 s, `loop.rebuild`); each tool's blocking tests < 60 s.

## 6. Alternatives

| Option | Verdict |
|---|---|
| CLI as the hub with tool logic inside (today 44.6k lines) | every change rebuilds and retests it; rejected |
| LSP built on the CLI's JSON (subprocess per request) | latency and cancellation impossible; rejected |
| Lint rules as compiler passes | rules would see compiler internals; rejected; facts via the api |

## Journey findings (validation/journeys.md)

- F1.1 wasm: the api runs in a web worker; the engine stops on a step budget and reports
  `Limit`, so a runaway program never freezes the page.
- F2.2 site owns the curated learning problem set (statements, tests, checkers) as data, run by
  the case runner.
- F3.1 one configuration schema (`cp.toml`, judge profiles, CLI flags, editor settings) lives in
  a plain-data `config` crate; docs and editor settings are generated from it (O10).
- F7.1 the debug loop's state is files: saved counterexamples in the problem's tests directory,
  recordings by path; no tool keeps hidden session state.
## 7. Differences from prior designs and code

Compared after drafting with `handbook/design/next/facade.md`, `v2/01-crates.md` and the tool
crates (research/cli.md, lsp.md, fmt-lint.md, stress-trace.md, site.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| Tools may depend on other tools (`v2/01-crates.md`: tools -> other tools; only wasm -> cli removed) | tools never depend on each other | keep mine: shared logic moves into the api or a plain-data crate; otherwise one tool's edit rebuilds others (`loop.rebuild`) |
| Old checker's built-in member tables (`BUILTIN_MEMBERS`, ...) replaced by `members(type)`; no `is_array`/`is_optional`: lint asks `implements` or compares `decl` with a std item it was given | lint reads facts via the api | adopt the ruling verbatim as a lint-crate rule |
| Trace sites are statement lineage `StmtId { item, stmt }`, kept through lowering and inlining; breakpoints and recordings survive edits elsewhere | one trace format | adopt; this answers the syntax design's deferred `replaced` question: syntax keeps statement numbering stable across edits (syntax.md updated) |
| `layout(at)` from one layout table in the C++ backend that emitter and api both read; no second Rust `sizeof` model | layout via api | adopt; backends design owns the table |
| `cpl_next::facade` with contract 9's names, then put behind `cpl-facade` query by query so tools do not change | build `cpl-api` and port tools | strategy question for stage 6 (option S-api-first vs port-to-new-api); not decided here |
| Tool crate list includes `cpl-conform` and `cpl-judge` | not listed | `cpl-judge` profiles belong to backends (data); `cpl-conform` is replaced by the one case runner (testing design) |
