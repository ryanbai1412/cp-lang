# How tools share the compiler

Point at `twice` in the editor, run the file from a terminal, then run
it in the playground. The three hosts have different ways to load files,
wait for work and show results. The workspace API gives them a common
understanding of the source.

## Follow a hover

An editor sends a document location over the Language Server Protocol
(LSP). The language server tracks the document text and version,
converts the position to a UTF-8 byte offset and queues the request.
It takes a snapshot to answer it.

```rust
// FileApi
pub fn hover(&self, at: u32) -> Answer<Option<Hover>>
pub fn complete(&self, at: u32) -> Answer<crate::Completions>
pub fn diagnostics(&self, depth: Depth) -> Answer<Vec<Diagnostic>>
```

The driver builds a name index from declarations, top-level statements
and checked bodies. It ties a token to the declaration it denotes. The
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

The native CLI reads arguments, source, configuration and any input.
It supplies changes to a workspace, asks for a report and writes the
result. To see the commands a particular binary supports, use
`cpl --help`.

- `cpl check` requests full diagnostics, including ownership.
- `cpl run` builds a program and supplies input to its engine.
- `cpl fmt` formats the token stream, checks the result and returns edits or text.
- `cpl doc` reads documentation through the API.
- `cpl lsp` hosts the language server over standard input and output.

A CLI invocation usually lives for one command. It benefits from a
standard-library cache on disk. A language server lives through many
edits and primarily benefits from the query answers in its workspace.

## Follow a browser run

The web build packages the Rust language server as WebAssembly (WASM).
JavaScript puts a JSON message into the module's memory and asks the
server to handle it. A tick advances queued work. Outgoing messages
come back as a JSON array.

The browser uses separate workers for language assistance and execution.
A long-running solution can be stopped while the editor keeps answering.
The run worker handles `cpl/run` and `cpl/build`. Those are protocol
methods. The list of terminal commands comes from the CLI parser.

The playground keeps a source and input with each sample result so it
can label it stale after an edit. It compares expected and actual
output in the browser. To investigate a disputed verdict, first check
the program's raw output, then inspect the comparison policy.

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

[Next · How to investigate a change](investigation.md)
