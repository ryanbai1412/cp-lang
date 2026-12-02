---
name: debugging
description: Debug the CP Lang compiler and its tools. Use when a case fails, the checker wrongly accepts or rejects a program, a stage crashes, backends disagree, many status rows regress, or a result looks stale.
---

# Debugging CP Lang

Every signal must be true, complete, fast and pinpointed (plan/next/design/signals.md). Tools
print JSON lines by default: the first line is the identity (`cpl-id/1`), and `--text` shows
the same records for a person. Prefer a filter over reading more output.

## First: is the signal true?

- Run the compiler only through `cargo xtask run ARGS` (it builds first). A bare
  `target/debug/cpl-next` refuses to run when it is older than its sources or from another
  worktree; never work around the refusal.
- Quote numbers only with the identity line of the run that produced them.

## By failure class

**Wrong reject or wrong error.** `cargo xtask run FILE --check --log diag` names the compiler
line that made each diagnostic. Then `--log check@ITEM` for check errors, or
`--log unify=trace@ITEM` for every type pair unified (`ok` false marks the mismatch).

**Wrong instance, missing body, link error.** `--log link@ITEM` prints each instance
(`link.instance`) and per-instance copy (`link.instance.copy`) for fns matching the glob.

**Ownership error.** `--log own` prints each lend error with its body and code.

**What a stage did to a fn.** `cargo xtask dump FILE --item GLOB [--stage S] [--diff]` prints
each matching fn after raw, owned, canonical and optimized IR (`cpl-dump/1`). Labels are the
same at every stage (`push<Int>`, `f#ctx1`); `--diff` keeps only the lines each stage changed
(`+N:`/`-N:`) and drops stages that changed nothing. `--after-all` replaces `optimized` with
the fn after each optimizer pass (`opt.facts`, `opt.localize`, `opt.fold`, `opt.forward`), so
`--after-all --diff` names the pass that made a change. No match: the `cpl-end/1` record's `next`
lists labels that exist. At most `--limit N` records (default 200).

**What a query answered.** `cargo xtask query FILE NAME[@GLOB]` builds FILE, then prints each
answer query NAME holds whose key item matches GLOB (`cpl-query/1`: `key` and `value`, each an
`item` plus fields). An unknown NAME: `next` lists the queries that hold answers. Every key and value
prints by parts (`Show` is required); a big answer prints its counts, so `dump` shows the rest.
`--deps` adds `read`: each query or input that answer read, in order (at most 100).

**Where compile time goes.** `cargo xtask perf FILE [--by key] [--limit N]` builds FILE on one
thread and prints a `cpl-perf/1` record per query, most own time first: `self_us` (less the
queries computed inside), `total_us`, `computes`, `hits`. `--by key` splits each query by key.
The `cpl-end/1` record has `wall_us`; a slow key's tree is `--log 'query=trace@ITEM'`.
`--run [--input F]` instead runs FILE once on the engine and gives a row per fn called (`key` the
fn, `computes` its calls); `--diff REV --run` finds the fn a change made slower.
**Memory and size:** the end record also has `peak_kb` and what the build grew into (`insts`,
`widest`, `fns`, `cpp_bytes`); `--mem` adds `grew_kb` per row, the peak's rise during its own
code, so the stage or query that drove peak memory comes first by that field.

**What the generated code costs.** `cargo xtask code FILE [--item GLOB]` prints a `cpl-code/1`
record per fn of the optimized program, most heap copies first: `copies` (deep copies of a
heap value), `moves`, `drops`, `bounds`, `checks`, `allocs` and `calls` left uninlined. A fn with
a surprising copy is then `xtask dump FILE --item FN --stage optimized`.

**Can the suite be trusted.** `cargo xtask health` reads the last case run: a `cpl-margin/1` per
case past half its time limit (slowest first) and a `cpl-flaky/1` per case whose verdict moved
within one build (`how: audit` a kept verdict rerun disagreed, `how: load` a pass that timed out
under load); it exits 1 on a flaky case. Fix a flaky case's cause; only a `tests/debt.toml` row
stops it counting as a regression.

**Do the backends agree.** `cargo xtask fuzz [--seed S] [--count N] [--for SECS] [--cxx]` writes the program of
each seed (valid by construction: it checks, never traps, reads no input) and runs it on the
reference interpreter, the engine and, with `--cxx`, the C++. A `cpl-fuzz/1` per finding names
`kind` (`rejected`, `trap`, `refused`, `crash`, `timeout`, `no-cxx`, `mismatch`), the backend it happened `on` and the
kept program under `target/fuzz/`; its `next` reduces it (or replays the seed, for a timeout).
With `--for SECS` no seed starts after SECS; a short run's `cpl-end/1` says how many of the
`asked` seeds ran, and its `next` checks the rest.
`cargo xtask reduce FILE --has TEXT [--exit N] [--on interp|engine|cpp]` deletes lines and
blocks, unwraps blocks and shrinks `(a op b)` to an operand while the run still says TEXT (use a
diagnostic code, not a line number), and writes the result to `target/reduce/`. For a backend
disagreement, `--differ engine|cpp` keeps programs that run cleanly on both and print differently.
To keep one wrong decision rather than its code, `--origin oblige.rs:42` keeps programs whose
check reports a diagnostic that compiler line made (the `origin` in `why`'s rerun).
`cargo xtask bisect FILE --good REV [--bad REV]` with the same finding flags names the first
commit whose build shows it (`cpl-bisect/1`); run it in the background, it builds per try.
When the engine or C++ is wrong and the interpreter right, `cargo xtask bisect FILE --opt --differ
engine` names the optimizer transform (`fn:pass`) that breaks it, from `cpl-next --opt-limit N`. Make the reduced program a case before
fixing it.

**Is the loop still fast.** `cargo xtask cases --focused` runs the ~300 cases `tests/focused.txt`
pins, front end only, and fails past check bench.focused-front's budget (60 s cold, 10 s kept);
`cargo xtask health` then names the slowest. Replace a pinned id only when its case is deleted.

**Are the errors good.** A passing error case's check row in `tests/status.tsv` pins the
diagnostic it got (`CODE: message = help: ...`); a run prints `said: KEY: OLD -> NEW` per changed
message, so review the wording change in the diff. `cargo xtask diags` gives a
`cpl-diag-code/1` per registered code (cases, median message length, help lines), codes no case
pins first: write a case for one before changing its message.

**Which compiler line made them.** Each run writes `origins.tsv` beside its `status.tsv`: per
check row, the compiler line behind its first diagnostic. `cargo xtask cases --diff` samples
show it as `origin`, and a cause can claim on it (`Seen.origin`), so a cause for "every row
`own/check.rs` rejects" is one predicate.

**Which queries ran.** `--log query=trace` prints every computed query as a nested scope, and
each answer read from the memo table as the same event with `hit=true`, so a scope lists all
it read. A key names its item by path and its other parts as fields,
so `--log query=trace@std.list.*` selects one module's queries.

**Which impl a type took.** `--log 'impls=trace@*Ord'` prints each impl search (`impls.asked`, item
the trait) and, nested, every candidate impl with `why`: `chosen`, `head`, `bounds` or `outranked`.

**Which overload a call took.** `--log 'decls=trace@NAME'` prints a `decls.overload` event per
call of fn NAME with more than one form and, nested, a `decls.form` per form with `why`: `chosen`,
`later` (an earlier form fit), `required`, `label` or `count`.

**Which use decided a local's type.** `--log 'check=debug@FN'` prints a `check.local` event for
each local of FN (`main` for the top level) bound with an open type (`var q = []`): its final `ty`
and `by`, the statement whose check solved it.

**Which fns a run called.** `--log run=trace@NAME` prints a `run.call` event (`depth`) for
each call of fn NAME on the engine, each nested in the call that made it. Fns are named as
`dump` labels them (`push<Int>`, `f#ctx0`), so `@push*` matches every instance; `run=trace` alone
traces every call, std's included (cap it with `--log-limit`). Inlined fns no longer appear.

**Where a run trapped.** `--log run=debug` (or `run=debug@FN`, FN the fn it trapped in) prints
one `run.trap` event: `code`, `line`, `msg`, and `stack`, the calls it left innermost first as
`LABEL:LINE`, with `depth` their count. Std frames are kept, unlike the stderr call stack.

**Which optimizer pass changed a fn.** `--log opt@NAME` prints one `opt.pass` event per pass per
instance (`changed`, or `proved` for facts); `cargo xtask dump FILE --item NAME --diff` then shows how.

**Why one case fails.** `cargo xtask why CASE` (a case id or a part only one id holds) prints
`cpl-why/1`: the case's expectation, each listed and last-run row with its `cause` and `fix`,
and a `rerun` of the case alone (`ms`, `exit`, each diagnostic's `code`, `line` and the
compiler `origin` that made it, `output_ok` for a case that expects output), then `next`
commands; a rerun diagnostic the expectation doesn't name adds the `reduce` and `bisect` for it. A listed row passes but the rerun fails, or the reverse: the row is stale or flaky.
`last_run` is the identity of the run its last-run rows came from; `last_run_stale` true means
that run was built from other sources than the checkout's, so rerun before trusting them.

**Many rows regressed.** `cargo xtask cases --diff` groups the rows the last run got worse by
cause, largest group first (`cpl-triage/1`: `cause`, `fix`, `rows`, `changes`, 3 `sample`
rows); `--all` groups every failing row of `tests/status.tsv`. Rows no cause claims group by
verdict and `code` with `cause` null. The first record is the run's `cpl-id/1`; a
`cpl-stale/1` record after it (`was`, `now`, `next`) says the run is from another build. Read the biggest group's `fix` before single cases;
rerun a suspicious row alone before calling it flaky. When you fix a failure class no cause
names, add one to `crates/cpl-cases/src/triage.rs` with a fixture row it claims and one it
leaves (`cargo xtask cases --causes` lists them).

## Topics and filters

`cargo xtask signals [KIND]` lists, as JSON lines, every command, topic, event kind (with the
line that emits it), query, IR stage, `cpl-next` flag and output schema.

`--log TOPIC[=LEVEL][@ITEM],...`, repeatable. Topics: query, parse, decls, unify, impls, check,
own, lower, link, opt, emit, run, diag, or `all`. Levels: info, debug (default), trace. `ITEM`
is a glob (`*`) over item names. An unknown topic or level exits listing both.

**Exit codes** are one table for every command: 0 nothing found, 1 a finding (rejected,
mismatch, failed check), 2 usage, 3 the program trapped, 4 a form the compiler refuses, 6 a host
stack cut short, 7 a stale or mismatched binary (it ran nothing: rebuild with `cargo xtask run`),
101 internal. `xtask run|dump|query|why` exit with their child's code.
At most `--log-limit N` events print (default 10000). The last line is a `cpl-end/1` record
with `records` and `dropped`; when `dropped` is above 0, narrow by `@ITEM` before raising the limit.

## Rules while debugging

- Never add `eprintln!` to a stage crate (clippy rejects it). Add an `ev!` event for the
  general decision, and keep it after the fix:
  `cpl_next_base::ev!(log, Own, Debug, "lend.born", var = x, srcs = n);`
  The kind is a stable dotted id; values go in typed fields, never prose.
- A new decision point that needs a topic gets one in `cpl-next-base/src/log.rs`.
- Every fixed bug lands with the case or test that would have caught it.
