# LSP transcripts

Protocol sessions against the server core (plan/next/design/editor/lsp.md §11): checks
`test.lsp-protocol` and `lsp.wasm-agree`.

Each `<worker>/<name>.jsonl` is a session of client messages, one per line, sent verbatim (a line
need not be JSON). `language/` plays them to a language worker, `run/` to a run worker, which
serves `cpl/run`. A blank line ends a block: the lines of a block are handled one after another,
then the server runs its queued work until it is idle, so a block can cancel or supersede what
it queued. Lines starting with `//` are comments.

`<name>.out` is the session's record: `> ` and each message sent, `< ` and each JSON array the
server sent back, from `handle` after each message and from each `tick` at the block's end.
Two runners play every transcript and compare the record with `<name>.out` byte for byte:

- natively, `crates/cpl-lsp/tests/transcripts.rs` (`CPL_BLESS=1` rewrites the records);
- under wasm, `node crates/cpl-wasm/tests/transcripts.mjs dist/wasm/cpl.wasm`.

The one thing both replace before comparing is `serverInfo.version`, which names the build and
so changes with every commit: it reads `VERSION`.
