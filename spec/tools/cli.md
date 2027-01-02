# The `cpl` command

Status: draft for 0.3.0. Sources: `plan/40-tooling.md` §8, decisions 34,
36. Every command takes a file (`d`, `d.cp`, a path) and defaults to the
most recently edited `.cp` file in the folder. A path may use `/` on every
platform and `\` on Windows too; `d.tests/` sits beside `d.cp`.

| Command | Does |
|---|---|
| `cpl new d` | creates `d.cp` from the template and `d.tests/`; `--json` prints `{"path", "created", "tests", "sample_count"}` as `cpl fetch --json` does |
| `cpl fetch <url> [d]` | downloads the samples of a Codeforces, AtCoder or CSES problem page into `d.tests/`, and creates `d.cp` with the title and limits if it is new; `--html` reads a page saved from the browser (Codeforces refuses scripts); a contest's page fetches each problem it lists into a folder named after the contest (`abc300/a.cp`, ...), `--json` printing `{"contest", "folder", "problems"}` |
| `cpl check d...` | every error in the files: names, types, lending, input ranges; nothing runs |
| `cpl fix d...` | applies each error's suggested fix and reports what is left |
| `cpl run d [files]` | checked build in the interpreter, on files or stdin; with neither (stdin a terminal) it runs every sample in `d.tests/` as `cpl test d` does, and `cpl run d 2` runs the sample `2`; compares with `.out` files if present; a program with `@grader` fns links `--grader FILE` or a `grader.cpp` beside it, and with neither exits 2 naming `--grader` (R10.1.3); `--release` runs the judge's C++ with every check a local build makes (`--checks` as for `build`; `--checks none` is the judge build); `--trace` writes the HTML trace (`tools/trace-debug.md`); `--time-limit MS` stops the run after MS milliseconds; on a file with an `@interactor` it runs the program against it; on a file of `@grader` fns it runs the `--release` build linked with the judge's grader, `--grader FILE` or a `grader.cpp` found where `cpl test` finds a `checker.py`, and with neither it is an error that names `--grader` |
| `cpl test d` | every case in `d.tests/` (`1.in` with an optional `1.out`, numbered from 1) and `@test` fns; with an `@interactor`, `N.in` is the hidden test and the interactor's verdict decides, so `N.out` is not needed; `--case 2` runs one; `--add FILE [--expect OUT]` adds the next numbered case (`-` reads it from standard input; each file written ends in a newline) and runs it; output matches `.out` token by token, except that two tokens which both parse as numbers, either with a `.` or an exponent, match within \(10^{-6}\) absolute or relative error (`0.625` is `0.625000000`), and a `@check` overrides both; without a `@check` or `--checker`, a `checker.py` in the cases folder (or beside a sibling `tests/` folder) judges as `--checker checker.py` does, and an `interactor.py` there judges as `--interactor interactor.py` does, run once per case with `N.case` (else `N.in`) as the hidden test and no answer file needed (a package with both is an error); a `grader.cpp` there, or `--grader FILE`, is the judge's grader (a `.cpp` with the `main`, beside the headers it includes), linked into the solution's C++ build, so a program of `@grader` fns is judged on the grader's output; `--interactor PROG` (in `cpl test` and `cpl stress`) runs `PROG <case>` talking to the solution on standard input and output, unless a line of PROG's leading `#` comments is `# interactor: spawn`: then it runs `PROG <case> -- <solution argv>` and launches the solution itself, as often as the problem needs (a run-twice problem runs it, transforms its output, and runs it again), and the case's verdict is its exit and first line of stderr; `submit` and `watch` compare the same way; `cpl test abc300`, a contest folder from `cpl fetch`, runs each `.cp` in it that has a `.tests/` folder and prints `k of n problems pass every case` (JSON: `{"problems": [{"path", "report"}], "passed_count", "problem_count"}`), exiting with the worst problem's code |
| `cpl stress d` | alternatives, generators, checkers, law sampling; shrinks and saves failures (`tools/stress.md`) |
| `cpl locate d` | the smallest failing input and the first part whose alt disagrees |
| `cpl judge d input [output answer]` | runs the file's `@interactor` as a judge program, or its `@check` on an output; exit 0 accepts |
| `cpl explain d [name]` | layouts, widths, niches, peak memory, specializations, checks, copies (`tools/explain.md`) |
| `cpl replay d --trace t.json --step n` | runs one recorded call again with the file's edited fn |
| `cpl dap` | the time-travel debug adapter (DAP) on stdio, the editors' debugger over the interpreter |
| `cpl profile d input` | per-line time and allocation on the release C++ (`--native`; `--checks` as for `build`, `traps` by default, and `all` keeps every check `cpl run` has, so a run the interpreter stops stops there too) |
| `cpl cover d` | which lines and branches the tests reach |
| `cpl bench d` | release runtime against the profile's limits and against a matched C++ file if given |
| `cpl fmt [files]` | canonical formatting (`tools/fmt-lint.md`) |
| `cpl lint [files]` | lints with autofixes |
| `cpl build d` | the C++ for the file's judge, written to `d.cpp` beside the source with its path and size on stdout (`-o out`; `-o -` writes the C++ to stdout); `--checks none\|traps\|all` (what the judge build still traps on; `none` by default, decisions.md 299), `--checked`, `--compiler <toolchain>` (builds with that toolchain through the launcher, as `cpl +<toolchain> build` does; R11.4.2), `--size`, `--full` (the C++ as codegen writes it, not fitted to the judge's size bar), `--judge`, `--copy` (`-c`); the short forms `b -c`, `r` and `t` are `cpl build --copy`, `run` and `test` |
| `cpl submit d` | `build`, then the cases on that build with the judge's flags; `--copy` (`-c`) puts the file on the clipboard |
| `cpl migrate [path]...` | rewrites spellings newer versions removed (each `E0503` with a fix) in every `.cp` file under the paths, shows the diff, and lists what needs a hand edit; `--check` changes nothing. Stdlib codemods join as their diagnostics land; recording pins waits on `cp.toml` pins |
| `cpl judges` | lists judge profiles |
| `cpl vendor d` | copies each std module `d` loads, as this compiler carries it, to `vendor/std/` beside it, one `std.<module> -> <path>` line each (Rbundle.6) |
| `cpl doc` | renders library docs from doc comments |
| `cpl lsp` | the language server |
| `cpl watch d` | rebuild and test on save |
| `cpl report d` | writes a paste-ready bug report (`--last` after an internal compiler error) |
| `cpl setup neovim` | installs the editor support built into `cpl` (`neovim`, `vim`, `emacs`) where the editor loads it at startup, with the absolute path of the `cpl` it ran as in the editor's settings; `vscode` installs the release extension through `code --install-extension`; `jetbrains` unpacks the release plugin into each installed IDE |
| `cpl self <command>` | updates, switches or rolls back the installed toolchain; `cpl +<toolchain> <command>` runs one command with another |

`cpl check` and `cpl run` keep std's declarations between runs in `$XDG_CACHE_HOME/cpl`
(`~/.cache/cpl` when it is unset), one file per compiler build and std, the newest four kept. A
cache never changes an answer: a missing, stale or damaged file is ignored and written again.

Output is plain text for people and `--json` (the same as `--format json`, on every command that has
JSON output) for tools; exit codes are
0 success; 1 the files have errors or a check failed (compile errors, a
failing test case, `fmt --check` or `lint` findings); 2 usage error, as
POSIX tools and getopt use it; 3 the program itself failed (a trap, a failed
`assert`, a nonzero exit), the same code the emitted C++ exits with; 4 the
compiler refused a form it does not build yet, which says nothing about the
program; 6 the built program outgrew a host stack the machine cut short, its
line naming the stack it got against the one it wanted, never a trap; 7 the
binary was built from other sources or another checkout than the one it runs
in, so it ran nothing; 101 an internal error; 141 whoever read the output
closed it (`| head`), the code a shell gives a process SIGPIPE ended
(`cpl_ir::run`'s `EXIT_*`, decision 715). (Rcli.1) An option a command
doesn't have reads the same on every command,
``cpl: `test` has no option `--loud`; `cpl test --help` lists them``, then that command's usage. Everything is deterministic given the seed.

`cpl check --json` prints `{"files": [{"path", "ok", "diagnostics"}], "view": {"panel"}}`,
the view's panel being the text `cpl check` prints; each
diagnostic has `code`, `severity`, `message`, `start`, `end`, `labels`,
`notes`, `help`, `fixes`, `witness` (the values that break the rule, each a
`name` and `value`; empty when there are none) and `page` (its page on the
docs site, `null` for a code with none), positions as 1-based `line` and byte `col` plus
the byte `offset`. (Rcli.2) `cpl fix --json` prints `{"files": [{"path", "ok", "diagnostics",
"applied"}]}`, the same `files` each also with the number of fixes `applied`, its diagnostics those left in the rewritten
file. `cpl judge --json` prints `{"accepted", "reason", "diagnostic"}`, the
last two `null` when the judge accepts. `cpl build --json` prints `{"path", "bytes", "limit", "judge", "checks",
"sizes": [{"part", "name", "bytes"}]}`: the C++ file's `path`, `bytes`, the
`limit` and `judge` it was built for, the `checks` it still traps on (`none`,
`traps` or `all`, as `--checks` names them), and `sizes`:
each piece's `part`, `name` and `bytes`, adding up to `bytes`. `cpl submit
--json` prints `{"ready", "build", "test", "view": {"panel", "status": {"line", "ok", "label"}}}`:
the `build` and `test` reports those two print, `null` for a step that did not run, and the
`view`: one line, its `status` and `panel`, saying whether the file is ready, its size against
the judge's limit and the samples it passed (`ready to send: a.cpp (4.5 KB, 7% of codeforces's
limit), 2/2 samples`), the panel adding under it what stopped it. `cpl report --json` prints `{"path", "bytes", "sections", "comparison",
"issue_url"}`: the report's
`path` and `bytes`, its `sections`, the `comparison` of the interpreter and
C++ runs and the prefilled `issue_url`, `null` when there is none. `cpl fmt
--json` prints `{"files": [{"path", "changed", "ok", "diagnostics",
"error"}]}` in path order: `changed` when formatting changed the file (or
would, under `--check`), `ok` when it is formatted, the lexer `diagnostics`
that stopped formatting and any other `error` (`null` when none).
`cpl setup <vim | emacs | jetbrains> --grammar` prints, and installs nothing, the
highlighting an editor reads without `cpl lsp`: Vim's `syntax/cp.vim` (what `cpl
setup neovim` and `vim` write), Emacs's font-lock rules, syntax table and label-quote rule as
one `read`able plist (what `cp-mode.el` loads), or the JetBrains plugin's lexer, one rule per line tried in order
(tab-separated: the token, its color key, the key's default, its settings name, and the
regex in Java's syntax) (`editors/lexer.tsv`, which `just gen`
writes and the plugin bundles; its build generates the Kotlin lexer and highlighter, `CpLexer.kt` and `CpHighlighting.kt`, from the same rules with `cargo run -p cpl-syntax --example jetbrains`). All are generated from the lexer's keyword and literal
tables, so neither is kept by hand; with the server running, its semantic tokens
take over.

`cpl setup <editor> --json` prints `{"editor", "ok", "message"?, "error"?}`:
`message`, or `error` in its place when the install or `--check` failed;
`editor` is the canonical name (`code` reports `vscode`).
`cpl self list --json` prints `{"toolchains": [{"id", "marks"}]}`, the
marks among `stable`, `edge`, `default` and `rollback`; `cpl self channel
--json` prints `{"default", "toolchain"}`, `toolchain` `null` until it is
installed; every other `cpl self` command prints `{"ok", "message"}` or
`{"ok", "error"}`, as `cpl self rollback --json` prints `{"ok", "message"?,
"error"?}`.
`cpl watch --json` prints `{"path", "ok", "diagnostics", "test",
"skipped", "error"}` for each round, on one line: the errors (or, with none, the
lints) in `cpl check --json`'s diagnostic shape, `test` as `cpl test --json`
prints it or `null` when the cases did not run, why they were `skipped`, and
any `error` that stopped the round (`null` when none).
`cpl --help --json` prints `{"commands": [{"name", "usage", "summary",
"json", "help"}], "version"}`: `version` is the toolchain's, as `cpl
--version` prints it, and `json` is how the command asks for JSON output
(`"--json"` or `"--format json"`; both work) or `null` when it has none.

Keys follow one rule: a key names its quantity with the unit as a suffix
(`time_ms`, `time_ns`, `peak_kb`, `time_limit_ms`; every byte size is in KB, `_kb`); a plural noun is a list
(`files`, `cases`); a count is `<noun>_count` (`case_count`); and one
meaning has one key in every command, so the source is always `path` and a
pass flag always `ok`.
A key marked `?` is in some of a command's outputs only, as its sentence
says; `crates/cpl-cli/tests/json_contract.rs` runs every command below and
checks its keys against these shapes. The other commands with JSON output:
`cpl new --json` and `cpl fetch --json` print `{"path", "created", "tests", "sample_count"}`: the source's `path`, whether it was `created` (false when it
was there already), the `tests` folder and its `sample_count`.
`cpl migrate --json` prints `{"files": [{"path", "changed", "applied",
"diagnostics"}]}`. `cpl lint --json` prints `{"files": [{"path", "ok",
"diagnostics"}]}`, as `cpl check --json` does, the diagnostics its lints.
`cpl lint --list --json` prints `{"lints": [{"code", "name", "dir",
"level", "group", "title", "summary", "rule", "no_fix", "removed",
"family", "practice", "explain", "before", "after", "near_miss"}]}`: every
record in `spec/lints/` and `spec/checker-lints/` in code order, keyed as
its `lint.toml` and files are, `null` for a key the record leaves out (a
checker lint has no `rule`). The site's lint pages read it.
`cpl stress --list --json` prints `{"decorators"}`: the decorators that
give a file a judge for `cpl stress`, each with its `@`, in one order.
The editor's Stress lens and the site's Stress button read the same list.
`cpl run --format json` prints `{"stdout", "stderr", "time_ms", "step_count", "truncated",
"values": [{"line", "name", "value"}], "error"?, "view": {"panel", "lines"?: [{"line", "kind", "label", "hover"?}],
"diagnostic"?: {"line", "col"?, "code"?, "message", "help"?, "source"?}}}`: what the program printed (lossy
UTF-8; the text output passes the bytes through), how long and how many engine steps it ran, whether
output was cut at a limit, the top-level `values` it ended with, the trap or limit as a diagnostic when
it stopped on one, and the `view`: each line's values as a `live` line labelled with the sample
(`--sample NAME`, else the input file's name: `i1: n = 2  m = 5`), and a trap as an `error` line and the
`diagnostic`; with `--trace` it prints the trace instead (`tools/trace/trace-schema.json`). Release 1
(plan/next/design/cli.md 10) has no `values` or `view.lines` yet; they come with trace.

The view. Every report an editor shows (`--format json`) carries a `view`
object the editor draws as is, built in Rust in one place
(`cpl-cli`): `{"panel", "status"?: {"line", "ok", "label", "detail"?},
"lines"?: [{"line", "kind", "label", "hover"?}], "diagnostic"?: {"line",
"col"?, "code"?, "message", "help"?, "source"?}, "tests"?: [{"name",
"outcome", "time_ms", "message"?, "expected"?, "output"}]}`. `panel` is the output
panel's text as the command's text output lays it out; `status` the verdict
badge (`2 of 3 samples passed`, its `detail` the hover); each of `lines` a
mark at the end of a source line, `kind` one of `error`, `differs`,
`agrees`, `input`, `live`, strongest first, with its full `label` and a
Markdown `hover`; `diagnostic` the one problem for the editor's problem
list, `source` naming who reported it (`cpl (i1)`). Lines and columns are
0-based. An editor only clips a label to its width; showing several
reports, it keeps the strongest mark on each line and draws a status only
on a line with no mark. `tests` lists the cases a test tree shows, in the
order they ran: each `outcome` `passed`, `failed` (a wrong answer) or
`errored`, its one-line `message` when it did not pass, and the `expected`
answer a wrong `output` is compared with.
`cpl run --samples --format json` prints `{"samples": [{"name", "verdict",
"time_ms", "output", "expected", "why"}], "passed_count", "case_count",
"view": {"panel", "status"?: {"line", "ok", "label", "detail"?}, "lines"?:
[{"line", "kind", "label", "hover"?}], "diagnostic"?: {"line", "col", "code"?,
"message", "help"?, "source"?}}}`: the file on each sample (`i1` beside it
with `o1` as its answer, its `.tests/` cases, its `.samples/`), or once on no
input when it has none; `verdict` is `ok`, `WA`, `RE` or `null` when the
sample has no answer, and `why` the first difference or the runtime error.
Its `view` shows the summary as `status`, the values of the sample
`--values-of` names (default the first) as `live` lines, and the first runtime
error as an `error` line and the `diagnostic`, its `source` naming the sample.
`cpl run --samples --list --format json` prints `{"samples": [{"name",
"input", "expected"?}]}`: the same samples in the same order, each with its
input file and its answer file when it has one, without running them; an
editor lists and picks samples from it.
`cpl vendor --json` prints `{"vendored": [{"module", "path"}]}`, one
row per std module it copied.
`cpl judges --json` prints `{"judges": [{"name", "title", "chosen",
"command", "os", "stack", "thread_stack_kb", "time_limit_ms", "memory_limit_kb",
"source_limit_kb", "evidence"}]}`, `chosen` on the profile the file builds for.
`cpl explain --json` prints `[{"code", "title", "summary", "explanation",
"trigger", "fix", "mode", "lint_name", "input"?, "rule"?}]`, one entry
per code: the lint's `rule` when `mode` is `lint`, else the `input` its
`trigger` runs on;
`cpl explain d --json` prints `[{"site", "lowering", "detail"}]`, one entry
per choice it explains.
`cpl doc --format json` prints `{"modules": [{"name", "path", "doc", "prose",
"start", "items", "examples", "links"}]}`: a module's `prose` is its doc without
its `start:` and `example:` lines, `start` the entry points its `start:`
line names, in order, and a std module's `path` is `std/<module>.cp`. An item is `{"kind", "name",
"signature", "getter", "arguments", "bounds", "gives", "doc", "summary", "prose", "facts", "short", "params", "see", "card", "line", "definition", "examples", "members", "aliases", "links",
"public", "prelude", "free_form", "indexed"}`: `kind` one of `builtin`, `domain`, `type`, `struct`, `enum`, `trait`, `impl`, `const`,
`let`, `fn`, `field`, `variant`; `signature` its declaration's first line as written, decorators left out and spaces squeezed, the same head hover shows;
`getter` is true for an `@get` function (read without parentheses, as in `self.len` or `Mod.zero`), false otherwise.
`line` the one-based source line for readers; `definition` the declared name's start as
`{"line", "character"}` in zero-based LSP UTF-16 coordinates, or `null` for an unnamed
`impl` or a builtin. Match the module and both coordinates within the same build.
`arguments` the declared parameters in order (including `self`), each
`{"name", "label", "mode", "variadic", "type", "default"}`. `name` is the binding or pattern,
`label` an outer label or a named-only parameter's name, otherwise `null`; `mode` is `mut`,
`var` or the empty string; `variadic` marks `..`. `type` and `default` are the written
type and expression or `null`. `bounds` lists a function's written constraints as
`{"subject", "traits"}` in order of first appearance, grouping inline and `where` bounds
on the same written type. For `G: Next<V, W> + Clone` the subject is `"G"` and the traits
are `["Next<V, W>", "Clone"]`. Defaults and const parameter types are not bounds.
Non-functions have `bounds: []`. `gives` is the written return including `lends` or `yields`,
or a field's written type, otherwise `null`. `facts` `{"cost", "traps",
"empty", "ties", "order"}`, each a string or `null`; `short` its `short:` line or `null`; `params` `[{"name", "text"}]`, its `param name:` lines in order; `see` `[{"name", "why"}]`, its `see:` entries, `why` a string or `null`; `card` what a hover card shows of it, the `Card` of `crates/cpl-api/schema.json`, or `null` for an item with no doc and no parameters; `members` its fields, variants and methods as
items; `aliases` the names `spec/lib/inventory.md` gives it elsewhere (empty outside std); `prelude`
whether programs have the name without a `use` (builtins, core exports,
prelude imports and the free-form methods of traits in scope);
`free_form` whether a trait method has `@free_form` and can be called by name;
`summary` its doc's first sentence; `indexed`
whether std's index lists it (a `builtin`, `struct`, `enum`, `trait` or `fn`). An example's `setup`,
`expr` and `value` split its code `setup; expr == value`, `value` `null` when it has no `==`. An example is `{"code", "text", "line", "block",
"stdin", "expect", "setup", "expr", "value"}` and a link `{"text", "path", "module", "anchor"}`. The module `builtin` lists the
names in scope with no declaration.
`cpl test --format json` prints `{"passed_count", "case_count", "cases": [{"name",
"verdict", "time_ms", "peak_kb", "output", "expected", "why", "explained", "outcome",
"message"}], "view": {"panel", "status": {"line", "ok", "label"}, "tests"}}`: each case's
`outcome` as a test tree shows it (`passed`, `failed` for a wrong answer, `errored`
otherwise) and its `message` when it did not pass (`WA: first difference at line 1,
token 1: expected `7`, got `6``); the view's panel is the text `cpl test` prints, its
status `2/3 passed` and its `tests` the cases.
`cpl test --list --json` prints `{"cases": [{"name", "input"}]}`: the
cases in the order `cpl test` runs them, each `input` its `.in` file; the
editors' test trees list them so. Two case names that differ only in letter
case (`Hand`, `hand`) are an error for `cpl test` and `--list`: macOS and
Windows keep one file for both.
`cpl test --format teamcity` prints TeamCity service messages (`##teamcity[...]`),
as IntelliJ's test tree and CI servers read them: per case `testStarted` (its
`locationHint` the absolute `file://` URL of `NAME.in`), `testStdOut`, `testFailed`
when it fails (a wrong answer with a known answer as a `comparisonFailure` with
`expected` and `actual`) and `testFinished`; a folder wraps each problem in a suite.
`cpl stress --format json` prints `{"status", "build"?, "case_count", "saved_count"?,
"tried"?, "counterexample"?, "view": {"panel", "status"?: {"line", "ok", "label"},
"lines"?: [{"line", "kind", "label", "hover"?}], "diagnostic"?}}`: the toolchain that built the solution
(`build`, when the CLI built one), how many cases ran (`case_count`), then `saved_count` and
what it `tried` when it found no counterexample, or the `counterexample`; and the `view`:
the text `cpl stress` prints as the panel, a passing run's `stress: 1000 cases passed` as
the status, and on a failure the lines: each `debug(...)` stage's line `agrees` (`fast =
brute = [none, 1]`) but the first that `differs` (`fast [0]  ≠  brute [1]  ← first
difference`), the solution's line of the first divergence `differs` (`tri(k: 1) = 0  ≠
brute 1  ← first wrong call`), and line 0 the `input` (`counterexample: n = 2  a = [7,
7]  (fast 0 ≠ brute 1)`), each hover the case and both sides, and the first divergence as
the `diagnostic` (`{"line", "message", "source"}`, its message the headline `first wrong
call: ...`) for editors that draw no line marks.
`cpl locate --json` prints `{"input", "part", "alt", "output", "alt_output",
"divergence", "view": {"panel", "lines"?: [{"line", "kind", "label"}], "diagnostic"?:
{"line", "message", "source"}}}`, its `view` its text and the first divergence marked as
`cpl stress`'s is.
`cpl bench --format json` prints `{"status", "time_limit_ms",
"memory_limit_kb", "runs": [{"shape", "number_count", "status", "time_ms", "peak_kb",
"error"}]}`.
`cpl profile --format json` prints `{"path", "engine", "time_ns", "failure",
"lines": [{"line", "hit_count", "time_ns", "start_count"}]}`: `hit_count` is the most any
statement on the line ran, `start_count` how often its first statement ran.
`cpl cover --format json` prints `{"path", "input_count", "line_count", "covered_count",
"uncovered", "one_way": [{"line", "always"}]}`: `uncovered` holds the
numbers of the lines no input ran.
`cpl replay --json` prints `{"call": {"name", "ordinal", "entry", "exit",
"args"}, "replayed", "before", "after", "change", "earlier", "fallback",
"trap"}`.
