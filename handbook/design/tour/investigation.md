# How to investigate a change

Suppose the example prints the wrong answer. You could start by reading
the Rust compiler from the parser onward. A faster approach is to look
at the answer the compiler gave at a few boundaries and find the first
one that disagrees with your expectation.

## Inspect a real function

Save the [opening example](../overview.md) as `tour.cp` in the checkout.
Run these commands from the repository root. `cargo xtask` is the
developer tool that builds and runs the compiler from this checkout.

```sh
cargo xtask run tour.cp --check
cargo xtask run tour.cp
cargo xtask query tour.cp body@program.twice --deps
cargo xtask dump tour.cp --item twice --stage optimized
```

The first command should succeed and the second should print `10`.
The query asks what the checker learned about `twice`. Look for one
parameter, an `Int` result, no diagnostics and a list of the queries it
read. `program.twice` identifies the item in the program module.

The dump asks what the compiler actually prepared to execute. Inside
the optimized record, the addition looks like this.

```text
fn twice(x: Int) -> Int:
    return Add(x, x)
```

If the function is right here, check the value passed into it and how
the result is printed. If the call is already wrong here, compare the
earlier forms. If the IR is right and only one executor fails, inspect
that executor's representation of the operation.

Try changing the body to `x + x + 1`. The output should become `11`,
while the parameter and result types stay fixed. Each command starts
its own process. Use the edit tests when you want to observe reuse
within a single workspace.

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

Use the example from the library chapter to predict both lines of
output. Then look up `run-nth-is-positional.cp` in the status ledger.
The header states the intended behavior. The ledger records what the
runner observed. Comparing a fresh run with the ledger catches
regressions while known failures can remain visible.

## Three useful tests for a design change

**Does the source mean the right thing?** Pair a positive program with
a closely related invalid one. A first-position read and a key that
doesn't belong to a view exercise different rules.

**Do the executors agree?** Start with an independently expected answer.
Compare the reference interpreter, engine and compiled C++. For a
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
