# CP Lang for VS Code

Open a `.cp` file to use CP Lang syntax highlighting and contest snippets. Install `cpl` for completion, diagnostics, hover, signature help, inlay hints, navigation, rename and quick fixes.

Type `a.` to explore a value. For a subset, `a.in` offers `contains`. You can write the same test as `a.contains(i)` or `i in a`.

## Install and develop

Build `cpl` once from the repository root, then install and test the extension:

```bash
cargo build --release -p cpl-cli
cd editors/vscode
npm install
npm test
```

Set `cp.server.path` to the absolute path of `target/release/cpl` (`cpl.exe` on Windows), or put that directory on `PATH`. Then launch the development host from `editors/vscode`.

```bash
code --extensionDevelopmentPath="$PWD" ../../std
```

Package and install a local `.vsix` (build artifacts `*.vsix` stay `.gitignore`d):

```bash
npm run package
code --install-extension cp-lang.vsix
```

To run the full VS Code extension-host integration suite against the real `cpl lsp`:

```bash
npm run test:integration
```

Set `VSCODE_EXECUTABLE` if you want `test:integration` to use an existing VS Code or VSCodium binary instead of downloading one.

## Syntax highlighting

VS Code, the Playground and the docs share `syntaxes/cp.tmLanguage.json`. In `print("expected {a} but got {b}")`, the expressions inside braces use the same grammar as the surrounding code. Doubled braces and raw strings keep their literal text.

## Contest snippets

Type a prefix in a `.cp` file to insert a contest snippet.

- `memo` / `@memo` — choose `@memo(array)` for a domain index or `@memo(map)` for a sparse key
- `tropical` / `dist` / `dijkstra` — niche-packed `[V]?Int = None` table with `min=` and `?? -1`
- `first_true` / `last_true` — binary search over ranges
- `compress` — iterate over the rank domain `C`, read `xs[r]` and look up a rank with `xs.index_of(v)`
- `segtree` / `segtree-monoid` (`Monoid`) / `lazysegtree` / `lazysegtree-action` (`Action`) / `sparsetable` — domain-indexed range structures with built-in operators/actions and `Action(id, (new_f, old_f) => ..., (f, val, span) => ..., over: op)`
- `rooted` / `hld` — build a segment tree from `t.reorder(a)` for path and subtree queries
- `dsu` / `touched` / `small-to-large` / `mod` — explicit `dsu.mark()` / `dsu.undo_to(snap)`, 1-byte `[V]Bool` + touched-list reset, `swap` + `.take()` small-to-large merge, and `Mod<MOD>` + immutable `let comb = Comb<Z>()`
- `multitest` — run the body once per input case with `@!multitest`
- `generator` — print a length and a row of random integers using a reproducible seed
- `stress`, `@alt`, `@check`, `interactor` — scaffold a typed input generator, an alternative solution, an output check or an interactive judge. The current CLI can type-check these declarations. Use the Playground for running Stress.

## Language server (`cpl lsp`) and inlay hints

The extension launches `cpl lsp` over stdio (`cp.server.path`, default `cpl` from `PATH`; VS Code reads the login shell's `PATH` even when started from the dock).

- **From `cpl lsp`:** live diagnostics with error codes and related spans, hover types, go-to-definition, find-references (Shift+F12), rename (F2, refused for library names), document outline symbols and diagnostic quick fixes.
- **Completion and signature help from `cpl lsp`:** `xs.` lists the receiver's fields, `@get` properties (shown as properties, so `q.len` never gets parentheses) and methods, even on a half-typed line; bare names list locals, this file's declarations, imports and prelude exports with signatures and `///` docs; `use std.` lists modules. Typing `(` or `,` shows the parameter names, types and the argument being typed.
- **Inlay hints** show inferred types beside unannotated bindings. Use VS Code’s **Editor › Inlay Hints** setting to control their display.

## Run a solution

Open a saved `.cp` file in a trusted workspace and click the play button or choose **CP: Run File…**. Pick an input file, paste into the terminal or choose **No input**. Finish pasted input with Ctrl+D on a new line (Windows uses Ctrl+Z then Enter). The command saves the active file before running. To repeat a sample after saving a fix, use **Tasks: Rerun Last Task**.

From a terminal with `main.cp` and `sample.in` in the current directory, use

```sh
cpl check main.cp
cpl run main.cp sample.in
```

Omit the input file to read from standard input. For a custom generator, a brute and a recording of one run, open [Stress and Debug in the Playground](https://cp-lang.org/play).

The current server supplies editing features. The extension also includes commands for older servers that advertise `cpl.exec`. Check `cpl --help` for the commands available in your build.

## Server settings

| Setting | Default | What it does |
|---|---|---|
| `cp.server.path` | `"cpl"` | Executable on `PATH` or an absolute path to your build. |
| `cp.server.args` | `["lsp"]` | Arguments for starting the language server over stdio. |
| `cp.trace.server` | `"off"` | Log the messages between VS Code and the language server. |

## Layout and tests

- `syntaxes/cp.tmLanguage.json`, `language-configuration.json`, `snippets/cp.json` — grammar, indentation/bracket config, and contest snippets.
- `src/languageData.ts` — a pure Node-testable module (no `vscode` import).
- `src/extension.ts`, `src/client.ts` — VS Code commands and language client.
- `test/unit/*.test.ts` — grammar and snippet checks, name tables checked against `cpl doc` and the library imports, and a real `cpl lsp` session over stdio.
- `test/integration/suite.ts` — end-to-end VS Code extension host suite.
