# How a local run works

CP Lang uses an engine to run a solution on your machine and in the
browser. Compiler tests also run a reference interpreter. Watching the
two execute the same program helps explain why both exist.

```text
let xs = [2, 5, 8]
let i: Int = read()
print(xs[i])
```

`read()` reads one integer from the input. The list has keys 0, 1 and
2. Give the program `1` and it prints `5`. Give it `3` in a checked run
and it stops on line 3 with `R0101`, “key outside the sequence.” The
input determines which happens, so a successful type check can precede
either outcome.

## The point where the paths split

The compiler translates source into a small language of operations
called its intermediate representation (IR). Linking finds the functions
needed for the actual types in use. Ownership lowering records which
values to borrow, copy and release. The resulting IR is *concrete*.
The interpreter can walk these operations directly. For the engine and
the C++ submitted to a contest judge, the compiler does more work.

```text
concrete IR with ownership decisions
    |-- reference interpreter
    |
    +-- canonical IR
            |
            +-- optimized IR
                    |-- engine code and a session
                    +-- C++ source and an external compiler
```

*Canonicalization* reduces the number of ways the same operation can
appear. Suppose a variable holds one of two functions. A call through
that variable can become a choice between two direct calls. The engine
and C++ emitter can now work with explicit targets.

Optimization can simplify a branch, forward a temporary or prove a
check redundant. It records proofs for the checks it removes. The
verifier checks the result of a pass against the IR contract and checks
the accounting for removed checks. A build can also select a different
checking policy at the outset. That choice has a different meaning from
proving a check unnecessary. In the example, `i` comes from the user.
There is no proof here that it lies between 0 and 2. Removing the check
as redundant would hide the failure on input `3`.

## The reference interpreter

The interpreter evaluates the earlier IR. It can exercise a library
function's ordinary body where a faster path uses an intrinsic, a
built-in operation that implements the same behavior directly. This
makes it useful for comparing the program before and after a
transformation. If the compiler initially gave every executor the wrong operation,
they can all agree. A test with an independently known result is still
essential.

## The engine behind a local run

```rust
// Engine
pub fn new(p: &Program, funcs: &'p [Func<CTy>]) -> Engine<'p>

// Session
fn step(&mut self, steps: u64) -> Ran
```

Read `new` as taking a program and a list of functions with concrete
types. The Rust mark `'p` ties borrowed data to its lifetime. `step`
advances one run by a budget of steps and reports why it stopped.

The engine translates functions to instructions over 64-bit words.
A type's *layout* gives its size and where its parts live. Each function
gets a frame with slots for parameters, locals and temporaries. The
compiler emits instructions and local tables for each function. Assembly
combines those pieces and adjusts references into the combined tables.

A *session* is one execution. Its stack holds the active calls' frames.
Its heap holds allocated data like the list's buffer. It has its own
input, output and position. It can run a bounded amount of work and
pause. The next call to `step` continues where it left off. This is
how the host can check for cancellation or a step limit. Several runs
can share code while each needs fresh state. The API's sliced run path
currently constructs an engine when starting a run.

## Why does a failure name the original line?

A *trap* stops execution and records a runtime error code and the
operation that failed. The program keeps a table mapping operations to
source locations. The run interface can rebuild with extra recording
enabled and replay the consumed input to recover local values. On
input `3`, the example reports the list and `i = 3`. That detail tells
you exactly which key the failed operation attempted to read.

If the interpreter succeeds but the engine traps, compare the operations
before and after optimization, then check the engine's layout and
instructions. If both report the right failure with the wrong location,
start with the mapping back to source.

# Reference

- [Stage order](../../../crates/cpl-driver/src/staged.rs), [canonicalization](../../../crates/cpl-link/src/canon.rs), [optimizer](../../../crates/cpl-opt/src/lib.rs) and [IR verifier](../../../crates/cpl-ir/src/verify.rs) show where meaning must be preserved.
- [Interpreter](../../../crates/cpl-interp/src/session.rs), [engine assembly](../../../crates/cpl-engine/src/compile/assemble.rs) and [execution state](../../../crates/cpl-engine/src/exec/session.rs) implement the [session interface](../../../crates/cpl-ir/src/session.rs).
- [Run API](../../../crates/cpl-api/src/run.rs) handles output and trap replay. [Sliced runs](../../../crates/cpl-driver/src/runs.rs) drive the engine.

[All chapters](../overview.md) · [Next · What the judge receives](submission.md)
