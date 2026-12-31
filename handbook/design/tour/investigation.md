# How to investigate a change

When a CP Lang program gives a surprising answer, trace one value.
This exercise follows a list element through type checking, the
operations prepared for execution and the output. Each step gives you
a prediction to compare with the compiler's answer.

## Start from a checkout

Use a Linux shell at the top of the CP Lang repository, the directory
containing `Cargo.toml` and `handbook/`. You need Rust and its build
tool Cargo. With [mise](https://mise.jdx.dev/) installed, run
`mise trust` and `mise install` in a trusted checkout to get the pinned
tools. Allow time for the first build. The optional C++ check below
also needs `g++`.

Save the following as `tour.cp` in that directory. It needs no input.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

The list starts at key 0. Key 1 selects 5. The function takes an
integer, adds it to itself and returns the integer 10. The expected
output is therefore `10`.

## Inspect a real function

Run these commands from that same directory. `cargo xtask` is the
developer tool that builds and runs the compiler from this checkout.

```sh
cargo xtask run tour.cp --check
cargo xtask run tour.cp
cargo xtask query tour.cp body@program.twice --deps
cargo xtask dump tour.cp --item twice --stage optimized
```

The first command should exit successfully and the second should print
`10`. The last two print one JSON record per line. The first record
identifies the build and the last summarizes it. Look between them.

The third command inspects a *query*, a question the compiler answered
and saved. `body` asks what the checker learned about one function.
`program.twice` identifies the definition in the program module.
Inside the `value` field, look for the following fields.

```json
{"ret":"Int","params":1,"locals":1,"msgs":"[]","lambdas":0}
```

The return type and parameter count match the declaration. The
parameter occupies one local slot. The empty message list means there
are no diagnostics for this body. It defines no nested anonymous
functions (`lambdas`). `--deps` adds a `read` list. An `item` entry
names the source definition and `decl_read` entries show that checking
used declaration information.

The fourth command shows the intermediate representation (IR), the
compiler's internal instructions. Read the lines in the `ir` field
of the optimized record.

```text
fn twice(x: Int) -> Int:
    return Add(x, x)
```

`Add(x, x)` accounts for the doubling. To inspect the value passed to
it, replace `--item twice` with `--item main`. Look for `at<Int>`
reading key 1, followed by `twice` consuming the result. Numbers such
as `%4` name temporary values. Their numbering can change between builds.

If the addition is wrong, compare the same function at `--stage raw`
(first translation), `owned` (concrete types and storage decisions),
`canonical` (simplified operation forms) and `optimized`. The first
wrong version narrows the search to a specific transformation.

For `twice`, the raw form contains `if kept(Overflow)`. The two
branches use `Add`, which checks for integer overflow, and `AddWrap`,
which wraps around when the result exceeds the integer range. In the
checked build, the owned and canonical forms keep `Add` and store its
result in a temporary. The optimized form returns that result directly.
The shorter version still performs the checked addition.

Try changing the body to `x + x + 1`. The output should become `11`,
while the parameter and result types stay fixed. Each command starts
its own process. Use the edit tests when you want to observe reuse
within a single workspace, the compiler state held between editor
requests. Restore the original before the next step.

## Check the generated operations in C++

```sh
cargo xtask run tour.cp --cpp > tour.cpp
g++ -std=c++17 -O2 -pthread tour.cpp -o tour-local
./tour-local
```

Expect `10` again. This exercises the developer version of the C++
on Linux. If only this run fails, inspect how the C++ emitter translated
the operation. For contest size and compatibility, also check the exact
submission text returned by `Snapshot::emit_cpp`, which applies the
judge settings and adds a header.

## What the tests actually establish

A *conformance case* is a small program with an expectation in its
header. For a working program, it can specify output. For a rejection,
it can specify a diagnostic code and the line that should receive it.
A rule number tells you what promise the case exercises.

A case can have several recorded outcomes. A successful check and a
successful engine run can sit beside a C++ compilation failure. Read
all the rows for the case before deciding that it works.

```sh
cargo xtask run spec/conformance/core-07/run-nth-is-positional.cp
```

This case groups `[1, 1, 2, 2, 2]` into consecutive runs of equal
values. It prints the first value, length and original starting key
of each group. Positions within each group restart at zero. Keys keep
their original numbering. Expect these two lines.

```text
1 2 0
2 3 2
```

Search `tests/status.tsv` for `core-07/run-nth-is-positional.cp`.
This table is the status ledger. Each row names a case, an action
such as `check` or `run`, the implementation, the outcome and any
detail. A `pass` on a rejection test means the expected error appeared.
The header states the intended behavior. The ledger records what the
runner observed. Comparing a fresh run with the ledger catches
regressions while known failures can remain visible.

## Three useful tests for a design change

**Does the source mean the right thing?** Pair a positive program with
a closely related invalid one. For instance, `twice(xs[1])` should
work and `twice(xs)` should report `E0302` because the argument is a
whole list.

**Do the executors agree?** Start with an independently expected answer.
Compare the reference interpreter (which walks earlier instructions),
the engine (which runs optimized code locally) and compiled C++. For a
submission issue, check the exact file from the judge API. The readable
developer dump serves a different purpose.

**Does editing give the same answer as starting fresh?** Compare a
workspace that saw the original source and the edit with one that saw
only the final source. Check both results and recomputation counts.
A missing dependency can make an incorrect compiler appear very fast.

# Reference

## Finding the next file

| Symptom | First place to look |
| --- | --- |
| Syntax damage or lost comments | [Lossless parser](../../../crates/cpl-syntax/src/file.rs) and [formatter](../../../crates/cpl-fmt/src/lib.rs) |
| Unexpected overload or type error | [Member dispatch](../../../crates/cpl-check/src/member.rs) and [trait selection](../../../crates/cpl-items/src/decls/impls.rs) |
| Mutation through a live view | [Ownership checks](../../../crates/cpl-own/src/check/) |
| Too many specialized functions | [Reachability](../../../crates/cpl-driver/src/linked/reach.rs) and [instance key](../../../crates/cpl-ir/src/prog.rs) |
| Wrong answer only with optimization | [Pass runner](../../../crates/cpl-opt/src/lib.rs) and [proofs](../../../crates/cpl-opt/src/facts.rs) |
| Slow edit or stale result | [Edit gates](../../../crates/cpl-driver/src/tests/early_cutoff.rs) and [workspace tests](../../../crates/cpl-api/src/workspace/tests.rs) |
| A passing check with a failed submission | [Case judge](../../../crates/cpl-cases/src/run/judge.rs) and [submission API](../../../crates/cpl-api/src/cpp.rs) |

## Finding the evidence

- [Example case](../../../spec/conformance/core-07/run-nth-is-positional.cp), [outcomes](../../../tests/status.tsv) and [comparison policy](../../../crates/cpl-cases/src/status.rs) connect intent to observations.
- [Corpus ports](../../../crates/cpl-cases-bin/tests/corpus_ports.rs) check real solutions. The [porting guide](../../process/porting.md) distinguishes a working-language port from an ideal version.
- [Architecture rules](../../../arch.toml), [existing allowances](../../../arch-allow.toml) and [check registry](../../../plan/next/checks.toml) describe the boundaries under enforcement and those still planned.

[Back to the overview](../overview.md)
