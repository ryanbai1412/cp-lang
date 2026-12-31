# How a program runs or becomes C++

The tour program prints `10` in the local engine and in the compiled
judge file. Those executions share the meaning of the program and use
different machinery to carry it out. A third executor, the reference
interpreter, helps identify where the two diverge.

## The point where the paths split

After link and ownership lowering, the driver has a concrete program.
The interpreter can walk the operations directly. For the engine and
C++, the compiler first changes the shape of the program.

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
appear. For example, a call through a function value becomes calls to
the concrete members of its set, with a choice where needed. The engine
and C++ emitter can now work with explicit targets.

Optimization can simplify a branch, forward a temporary or prove a
check redundant. It records proofs for the checks it removes. The
verifier checks the result of a pass against the IR contract and checks
the accounting for removed checks. A build can also select a different
checking policy at the outset. That choice has a different meaning from
proving a check unnecessary.

## The reference interpreter

The interpreter evaluates the earlier IR. It can exercise a library
function's ordinary body where a faster path uses an intrinsic. This
makes it useful for comparing the program before and after a
transformation. If the front end gave every executor the wrong operation,
they can all agree. A test with an independently known result is still
essential.

## The engine behind a local run

```rust
// Engine
pub fn new(p: &Program, funcs: &'p [Func<CTy>]) -> Engine<'p>

// Session
fn step(&mut self, steps: u64) -> Ran
```

The engine translates functions to instructions over words of memory.
A type's *layout* gives its size and where its parts live. Each function
gets a frame with slots for parameters, locals and temporaries. The
compiler emits instructions and local tables for each function. Assembly
combines those pieces and adjusts references into the combined tables.

A *session* is one execution with its own stack, heap, input, output and
position. It can advance a bounded amount of work and pause. This is
how the host can check for cancellation or a step limit. Several runs
can share code while each needs fresh state. The API's sliced run path
currently constructs an engine when starting a run.

On failure, a trap carries a runtime code and a site. The program's
origin table helps recover the source location. The API can rebuild with
events and replay the input to explain which locals were live. If a
trap message looks wrong, compare the original trap with the replay.

## The C++ that leaves the machine

```rust
// Snapshot
pub fn emit_cpp(
    &self,
    root: &FileId,
    profile: &JudgeProfile,
) -> Answer<Result<CppFile, Vec<Diagnostic>>>
```

A judge profile carries constraints including memory and source size.
The API requests a judge build with checks off by default. The emitter
builds sections for types, globals, prototypes, functions and the entry
point. It selects the runtime pieces those sections use and gives the
whole file a consistent compact spelling. The header includes the
compiler version and the original program.

`CppFile` gives the host both the text and a size verdict. Separate
questions remain. Does it fit the target? Will the target compiler
accept it? Does the executable produce the expected output under the
judge's limits? A successful local run answers only the local part.

# Reference

- [Stage order](../../../crates/cpl-driver/src/staged.rs), [canonicalization](../../../crates/cpl-link/src/canon.rs), [optimizer](../../../crates/cpl-opt/src/lib.rs) and [IR verifier](../../../crates/cpl-ir/src/verify.rs) show where meaning must be preserved.
- [Interpreter](../../../crates/cpl-interp/src/session.rs), [engine assembly](../../../crates/cpl-engine/src/compile/assemble.rs) and [execution state](../../../crates/cpl-engine/src/exec/session.rs) implement the [session interface](../../../crates/cpl-ir/src/session.rs).
- [Run API](../../../crates/cpl-api/src/run.rs) handles output and trap replay. [Sliced runs](../../../crates/cpl-driver/src/runs.rs) drive the engine.
- [Submission API](../../../crates/cpl-api/src/cpp.rs), [judge profiles](../../../crates/cpl-judge/src/lib.rs) and [C++ assembly](../../../crates/cpl-cpp/src/assemble.rs) produce the file.

[Next · How tools share the compiler](tools.md)
