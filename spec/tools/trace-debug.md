# Traces, the debugger and runtime errors

Status: draft for 0.3.0. Sources: `plan/50-debugging.md`, decisions 41,
43.

- **Traps** (checked builds) print the rule, the place and local values
  in source terms (positions in the file's base, ranges by name), plus
  the call trace. A place's line is a line of the program's own file.
  The locals are the innermost call of the file's, or its top-level
  bindings, each as a trace shows it, from a second run recorded with
  events on the same input (decision 219):
  `note: locals: xs = 1 2 3, i = 5`, on one line (a table's rows joined
  by ` / `). Generated C++ keeps no frames and
  shows none. Output written so far is flushed first (Rtrace.1).
- **`cpl run d input --trace`** writes one HTML file: every top-level
  statement and part call with its inputs and result, each read token
  with the value it became and the line that consumed it, and
  collapsible loops. A filter keeps a long run small: `--trace SPEC`
  records only the named fns, `--watch var` only the steps where `var`
  changes, `--depth n` only calls up to that depth, `--from n` and
  `--last n` a window, and `--test spec` some multitest cases. A trace
  follows the program's own file: entering and leaving each fn it
  declares, and each write it makes to one of its globals (Rtrace.2).
- **Values in a trace** are shown as `write` writes them, through std's
  `@role(trace)` fns (§11.6). A `Bool` or a `?T`, which are not `Show`
  (see R10.3), still show: `true` or `false`, and `none` or the value held;
  a `HashMap` or `HashSet`, not `Show` since its order is undefined
  (R10.3.8), shows as a `Map` or `Set` writes, in its table's order
  (Rtrace.7).
- **A range in a trace** shows by its ends, `lo..=last`, with ` by step`
  when its step is not 1, and an empty range shows nothing, so `let r =
  0..` shows `0..=9223372036854775806` instead of every value. A struct or
  tuple holding a range shows it the same way, and `write` and `print`
  still write every value (R10.3.1). One std fn, `traced`, sets `Fmt.ends`
  for this on every runner (Rtrace.8).
- **A value that holds a fn** shows nothing in a trace, its event
  only naming it: showing a map view `a.map(f)` would call `f`, and a
  trace never changes what a run does or prints (Rtrace.9).
- **Replay one call**: `cpl replay d --trace d.trace.html --step n` runs
  the call open at step `n` of a recorded run again with the fn as the
  file has it now, on the same arguments, globals and input, and prints
  what it returns and writes before and after the edit; a step with no
  call open is an error (decision 273) (Rtrace.3).
- **`debug(x)`** prints with a source location in checked builds and
  returns `x`. **`debug(a, b, c)`** prints its values on one line,
  `[line N] a, b, c = 1, 2, 3`, and returns nothing. Each lends its
  values, so none moves, and `label:` replaces the location and source
  text. A Boolean logs as `true` or `false` and keeps its Boolean type.
  The logging is removed from submissions: where asserts are off
  (`cpl build`'s default `--checks none`, `--release`), `debug(x)`
  lowers to `x`. A multi-value call still evaluates its values in order
  and skips formatting and logging. Lists and arrays use brackets, maps
  use braces, and optional values show `Some(value)` or `None`. A segment
  tree shows its size, fold when available and up to 16 logical leaves
  for dense storage. Sparse trees show the starting position in place
  of the leaves. Program structs and records derive `Inspect` when their
  non-cache fields implement it. They show field names in declaration
  order. An explicit implementation takes precedence. Other values with
  `Show` use their normal formatting by default (Rtrace.4).
- **The debugger** (the editors' debugger over `cpl dap`) runs on the
  interpreter: breakpoints, conditional breakpoints, step into
  generators and closures, watch expressions in the language, and
  reverse step over the recorded run (Rtrace.5).
- Interpreter and C++ agree on every program, including on input they
  reject; the differential tests the deleted `check.sh` ran checked it (Rtrace.6);
  **missing**: no step in `plan/next/migration.md` brings them back yet.
