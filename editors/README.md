# Editors

Every editor talks to the same language server, `cpl lsp`: diagnostics as you
type, hover with types and doc comments, completion, signature help, go to
definition (into the stdlib too), references, rename, document symbols,
formatting, quick fixes and inlay hints. Put `cpl` on the `PATH`
(`cargo install --path crates/cpl-cli`) or point the editor at it.

Use `cpl check a.cp` for diagnostics and `cpl run a.cp sample.in` to run a
saved sample. In the [Playground](https://cp-lang.org/play), use Tests to
save examples, Stress to find and shrink counterexamples, Debug to inspect
one input and Copy C++ for submission.

The [setup checklist](https://cp-lang.org/setup) includes the VS Code
download and instructions for each editor. The paths below are relative
to this checkout.

`editors/tree-sitter-cp/` is a tree-sitter grammar for highlighting: tokens,
`fn` names, calls, members, types and constants. Blocks and everything else
come from the server.

## VS Code

Install the [VSIX](https://cp-lang.org/cp-lang.vsix) through Extensions →
Install from VSIX… and open a saved `.cp` file. Set `cp.server.path` in
User Settings if the executable is outside your PATH. In a trusted folder,
choose **CP: Run File…** to save the document and run it with a sample file,
pasted input or no input. Use **Tasks: Rerun Last Task** after saving an edit.

Or build it from this repo (no marketplace needed):

```sh
cargo build --release -p cpl-cli
cd editors/vscode
npm ci
npm run package
code --install-extension cp-lang.vsix
```

Or run an Extension Development Host without packaging:

```sh
cd editors/vscode && npm ci && npm run compile
code --extensionDevelopmentPath="$PWD" /path/to/your/workspace
```

`editors/vscode/smoke.sh` runs the grammar and unit test suite (`npm test`)
and checks the live `cpl lsp` handshake. See `editors/vscode/README.md` for
settings, snippets, and extension-host integration tests.

## Neovim (0.11 or later)

Add the checkout to your runtime path in `init.lua`, then restart Neovim.

```lua
vim.opt.rtp:append('/path/to/cp-lang/editors/neovim')
```

Use `gd` for the definition and Ctrl-X Ctrl-O for completion. To change
the executable, set `vim.g.cpl_path` before the plugin loads. Set
`vim.g.cpl_format_on_save = false` to disable formatting when you write a
file, or `vim.g.cpl_autocomplete = false` to turn off automatic completion.

For tree-sitter highlighting, build the parser into the folder (or add
`editors/tree-sitter-cp` to nvim-treesitter's parser configs and `:TSInstall cp`);
the plugin starts it on every `.cp` buffer, with the queries in
`editors/neovim/queries/cp/`:

```sh
cd /path/to/cp-lang/editors && mkdir -p neovim/parser &&
  cc -O2 -shared -fPIC -I tree-sitter-cp/src tree-sitter-cp/src/parser.c -o neovim/parser/cp.so
```

## Vim (8.2 or later)

Add these lines to your vimrc, before enabling filetype plugins.

```vim
set runtimepath+=/path/to/cp-lang/editors/neovim
filetype plugin on
```

Save the file, then run `:make` to check it and `:copen` to browse errors.
Use `gggqG` to format the buffer. Set `g:cpl_path` to the executable’s
absolute path if needed. For live diagnostics, install vim-lsp and add
`editors/vim` to the runtime path after `editors/neovim`.

## Emacs

The [setup checklist](https://cp-lang.org/setup) has a standalone Eglot
configuration for Emacs 29 and later. It registers `.cp` before the default
C++ association and starts `cpl lsp` when the buffer opens.

## JetBrains IDEs (2024.3 or later)

Download the plugin ZIP on [Setup](https://cp-lang.org/setup). Install
LSP4IJ first if your IDE lacks the JetBrains language server client.
Choose **Settings → Plugins → Install Plugin from Disk**, select the ZIP
and restart. Open the folder as a project and set the compiler path in
**Settings → Tools → CP Lang** if needed.

## Helix

Append `editors/helix/languages.toml` to `~/.config/helix/languages.toml`
with its grammar `path` pointing into your checkout, link the queries, and
build the grammar; `hx --health cp` then shows the server, the parser and the
highlight queries:

```sh
mkdir -p ~/.config/helix/runtime/queries
ln -s /path/to/cp-lang/editors/helix/runtime/queries/cp ~/.config/helix/runtime/queries/cp
hx --grammar build
```

## Zed

`editors/zed/` is a Zed extension: the language, highlighting from the
tree-sitter grammar, and `cpl lsp` as its server. In Zed, run
`zed: install dev extension` and pick `editors/zed` (it needs Rust with the
`wasm32-wasip1` target). It starts `cpl` from the PATH; to use another, set
`lsp.cpl.binary.path` (and `lsp.cpl.binary.arguments`) in Zed's settings:

```json
{ "lsp": { "cpl": { "binary": { "path": "/path/to/cpl", "arguments": ["lsp"] } } } }
```

Zed fetches the grammar at the commit `extension.toml` names; when
`editors/tree-sitter-cp` changes, point `rev` at the new commit.
