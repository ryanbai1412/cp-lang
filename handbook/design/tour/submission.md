# What the judge receives

A contest judge compiles and runs the file a contestant submits. CP Lang
produces a single C++ source file that carries the solution and the
library code needed to run it. The judge only needs its C++ toolchain.

```text
let xs = [2, 5, 8]
print(xs[1])
```

The keys start at zero, so the expected output is `5`. To do that on
another machine, the generated program must construct a list, read its
second element, format an integer and write it to standard output.
This explains why even a two-line solution pulls in support code.

## The request to build a submission

The caller takes a *snapshot*, a view of the source at one revision.
It supplies the file where execution begins and a *judge profile*,
which describes the target compiler, platform and limits.

```rust
// Snapshot
pub fn emit_cpp(
    &self,
    root: &FileId,
    profile: &JudgeProfile,
) -> Answer<Result<CppFile, Vec<Diagnostic>>>
```

Read the Rust return type in two steps. `Answer` allows the request to
be cancelled, for example after a newer edit. A completed `Result` holds
either the generated file or a list of diagnostics explaining why the
build failed.

The compiler checks the source, selects the concrete library functions
it needs and optimizes the resulting operations. The judge build turns
off optional runtime checks. A bad key that triggers a helpful message
in a checked local run is still a programming error on the judge.

## What takes up the bytes?

The header identifies the compiler and includes the original program.
The *runtime* supplies operations like memory management and output.
The emitter adds type definitions, global storage, function declarations,
function bodies and the C++ entry point, `main`. It shortens names
consistently so declarations and calls still agree.

Several versions of the same library function can appear when calls
need different types or ways of passing storage. For a large file,
measure the functions and the runtime separately. Reducing the runtime
alone cannot bring a file under budget if its functions already exceed it.

## How big can the file be?

`CppFile.text` is the source to submit. `fit()` compares its byte count
with the smaller of the judge's limit and CP Lang's 32 KiB ceiling.
One KiB is 1,024 bytes. The generic profile allows 64 KiB, so the
effective limit is 32,768 bytes. A warning starts above half the
effective limit. For example, 20,000 bytes yields `Warn` and 33,000
bytes yields `Over`. A caller can receive the text in both cases and
must inspect the verdict.

## How can a local success still fail?

```text
print([1, 2, 3].windows(2).map(w => w.sum()))
```

`windows(2)` gives two overlapping views, `[1, 2]` and `[2, 3]`.
`map` runs the small function after the opening parenthesis on each
view. Adding each pair produces `3 5`. The local engine runs compiler
instructions directly. Only an external C++ compiler checks whether the
generated definitions and calls actually agree.

In the linked test case, the engine prints `3 5` while the recorded C++
run fails to compile. The producer passes a view that borrows the list.
The function receiving the view expects a structure containing a list
by value. C++ treats the two structures as distinct types. When tracing
this failure, compare what the producer hands over with what the callback
accepts before changing the generated C++.

For a submission test, take the exact text from `emit_cpp`, check
`fit()`, compile it with the target flags and run it against known
inputs and expected output. The developer command `cargo xtask run
FILE --cpp` prints a readable version useful for inspecting functions.
Its byte count does not predict the submission size.

# Reference

- [Submission interface](../../../crates/cpl-api/src/cpp.rs) defines the build, file and size verdict. [Judge profiles](../../../crates/cpl-judge/src/lib.rs) define the target limits.
- [C++ assembly](../../../crates/cpl-cpp/src/assemble.rs) joins the sections. [Runtime selection](../../../crates/cpl-cpp/src/runtime.rs) supplies support code.
- [Window example](../../../spec/conformance/core-07/windows-are-views.cp) supplies the expected answer. Search [recorded outcomes](../../../tests/status.tsv) for `core-07/windows-are-views.cp` to compare the paths.
- [Developer commands](../../../crates/cpl-cases-bin/src/bin/cpl-dev/main.rs) and [case runner](../../../crates/cpl-cases/src/run/judge.rs) describe the other ways to exercise generated code.

[All chapters](../overview.md) · [Next · How tools share the compiler](tools.md)
