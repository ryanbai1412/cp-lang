# How tools share the compiler

An editor can tell you what a CP Lang function takes before you run
the program. A terminal and the browser playground can show you what
it prints. All three ask the same compiler through a shared programming
interface, `cpl-api`.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

Point at `twice` on the last line. The editor can find its declaration
and show that it takes and returns an integer. Run the file and you get
`10`, because key 1 selects 5 and the function adds it to itself.
Change the body to `x + x + 1`. The type stays the same while a fresh
run prints `11`. Any displayed result of 10 belongs to the earlier text.

## Follow a hover

An editor sends a document location over the Language Server Protocol
(LSP). The language server tracks the document text and version,
converts the position to a UTF-8 byte offset and queues the request.
The server keeps the open files and cached compiler answers in a
*workspace*. It takes a *snapshot*, a view of that workspace at one
revision, to answer the request.

```rust
// FileApi
pub fn hover(&self, at: u32) -> Answer<Option<Hover>>
pub fn complete(&self, at: u32) -> Answer<crate::Completions>
pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>>
```

These Rust methods read one file. `at` counts bytes from the start.
An `Answer` can be cancelled. A completed hover can also return
`None`, for example when the pointer is over empty space. Completion
returns suggestions. Diagnostics returns a list of messages, with
`Depth::Syntax` for parsing alone and `Depth::Full` for checking all
the way through ownership, including conflicting writes.

The driver coordinates the compiler stages. It builds a name index
from declarations, top-level statements and checked bodies. It connects
each use of a name to the declaration it denotes. The
index can also say what the resolved function returns and which public
fields that value exposes. `cpl-ide` turns these facts into suggestions
and documentation cards. The API assembles the hover and the server
converts locations back to the editor's encoding.

A snapshot can reuse its file's name index. A later snapshot builds its
own index on demand, using body answers the database can still reuse.
That distinction matters if checking is fast but the first hover after
each edit feels slow.

If the answer arrives after another edit, the server checks whether it
has been superseded. A hover on old text can be discarded. A run the
user explicitly started belongs to the program they asked to run.

## Follow a command

The command-line interface (CLI) reads arguments, source, configuration
and any input. It supplies changes to a workspace and writes the
result. To see the commands a particular binary supports, use
`cpl --help`. With `cpl` installed, save the example as `tour.cp` and
run `cpl check tour.cp` followed by `cpl run tour.cp`.

- `cpl check` requests full diagnostics, including ownership.
- `cpl run` builds a program and supplies input to its engine.
- `cpl fmt` formats the token stream, checks the result and returns edits or text.
- `cpl doc` reads documentation through the API.
- `cpl lsp` hosts the language server over standard input and output.

A CLI invocation usually lives for one command. It benefits from a
standard-library cache on disk. A language server lives through many
edits and primarily benefits from the answers kept in its workspace.

## Follow a browser run

The web build packages the Rust language server as WebAssembly (WASM),
a format browsers can execute. JavaScript copies a structured text
message (JSON) into the module's memory. It asks the server to handle
it and periodically gives queued work time to advance. Outgoing messages
come back as a list.

The browser uses separate workers, background tasks with their own
state, for language assistance and execution.
A long-running solution can be stopped while the editor keeps answering.
The run worker handles `cpl/run` and `cpl/build`. Those are protocol
methods available when the host enables them. `cpl/run` executes a
solution and `cpl/build` requests C++ for submission. The terminal has
its own list of commands. Check the server's advertised operations
before wiring an editor action to a method.

The playground keeps the source text and input with each sample result so it
can label it stale after an edit. It compares expected and actual
output in the browser. It splits both into whitespace-separated pieces
and compares decimal values after removing redundant zeros. For example,
`10` and `10.0` compare equal. A screenshot of a passing sample can
therefore hide a difference in the exact bytes the program printed.

## Where a bug belongs

If all clients underline the wrong name, start with the checker's
resolution record. If only an editor shifts the underline after a
non-ASCII character, look at position conversion. If a feature appears
in a menu but the server rejects the method, compare the extension's
request with the running server's capabilities. These three failures
look similar to a user and involve different code.

# Reference

- [CLI parser](../../../crates/cpl-cli/src/args.rs), [command host](../../../crates/cpl-cli/src/main.rs) and [native LSP host](../../../crates/cpl-cli/src/lsp.rs) own the native entry points.
- [Language server](../../../crates/cpl-lsp/src/lib.rs), [tasks](../../../crates/cpl-lsp/src/task.rs) and [run requests](../../../crates/cpl-lsp/src/run.rs) own the protocol.
- [Name index](../../../crates/cpl-driver/src/index.rs), [display facts](../../../crates/cpl-driver/src/index/shows.rs) and [completion ranking](../../../crates/cpl-ide/src/complete.rs) turn compiler answers into editor information.
- [WASM exports](../../../crates/cpl-wasm/src/lib.rs), [browser workers](../../../web/lib/cpl.ts), [sample runs](../../../web/components/use-samples.ts) and [output comparison](../../../web/lib/cases.ts) implement the playground.

[All chapters](../overview.md) · [Next · How to investigate a change](investigation.md)
