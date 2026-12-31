# How CP Lang works

CP Lang lets a contestant write a solution, understand it while editing,
run it locally and produce a single C++ file for a judge. This tour follows
one program through all four activities. You can read it without knowing
Rust or having built a compiler.

Save this as `tour.cp` and run `cpl run tour.cp`. It prints `10`.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

What does `xs[1]` mean? Which code checks that 1 is a valid key? Why
can you hover over `twice` before the program runs? Why does the judge
receive a runtime and dozens of functions for four lines of source?

## The path through the compiler

```text
editor / playground / CLI
            |
     cpl-api workspace     one revision of the files
            |
     syntax and items      text, names, declarations
            |
       type checking       what each expression means
            |
     generic lowering      explicit operations in evaluation order
            |
     ownership check       which reads, writes and moves are legal
            |
           link            concrete functions this program needs
            |
     ownership lowering    where to borrow, copy and release
            |
            +-----------------------> reference interpreter
            |
     canonicalize and optimize
            |
            +-------> engine -------> local and playground runs
            |
            +-------> C++ ----------> judge compiler
```

Read the diagram as dependencies. The compiler starts with a question
and works back to the information it needs. The formatter can answer
from tokens. A hover asks for meaning at one position. A full check
includes ownership. Running the program also needs concrete functions
and storage layouts.

For the example, the checker discovers that `xs` is a `List<Int>`.
The standard library supplies the indexing operation, which reads `5`.
The body of `twice` becomes an integer addition. Printing draws in
formatting, string storage and output code. The local engine executes
that work. The judge file contains the code to do it on another machine.

## Two ways to read the code

**Follow a value** when a program behaves incorrectly. Where does the
element stop being a list access and become an integer? What happens if
the element is itself a list and the caller wants to mutate it?

**Follow a dependency** when an edit is slow or a result is stale. If you
change `x + x` to `x + x + 1`, the result becomes 11. The signature stays
`Int -> Int`. The caller can reuse its type check even though the next
run needs the new implementation.

Rust calls a unit of compilation a *crate*. The stage crates
implement the operations in the diagram. `cpl-driver` connects them
through a database of saved answers. `cpl-api` gives tools a common way
to ask questions. Each chapter ends with the files worth opening.

## Read in order

1. [What happens when you edit](tour/workspace.md) explains snapshots, query keys and reuse.
2. [How text acquires meaning](tour/checking.md) follows `twice` through parsing, declarations, inference and diagnostics.
3. [Where the language meets its library](tour/library.md) opens `xs[1]` and `print` and explains domains, keys and views.
4. [How ownership becomes executable](tour/ownership.md) follows a borrowed element through lowering and specialization.
5. [How a program runs or becomes C++](tour/execution.md) compares the interpreter, engine and judge output.
6. [How tools share the compiler](tour/tools.md) traces a hover, a command and a playground run.
7. [How to investigate a change](tour/investigation.md) uses the example to read a query, inspect generated operations and choose tests.

# Reference

## Crate map

Read the arrows in the opening diagram as the order of work. To understand
who can call whom in Rust, start with the driver. It depends on the
individual stages and supplies the inputs they ask for. For example,
the checker can ask what a declaration means without depending on the
driver or the database implementation.

| When you see | Think |
| --- | --- |
| `cpl-cli`, `cpl-lsp`, `cpl-wasm` | Hosts and protocols |
| `cpl-api`, `cpl-ide`, `cpl-fmt` | Tool-facing operations, editor analysis and formatting |
| `cpl-driver`, `cpl-db` | Which questions to ask and how to reuse answers |
| `cpl-syntax`, `cpl-items`, `cpl-check` | What was written, what is declared and what it means |
| `cpl-base`, `cpl-ty`, `cpl-diag` | Shared identities, types and diagnostics |
| `cpl-std`, `cpl-ops` | Library source and primitive operations |
| `cpl-ir`, `cpl-lower`, `cpl-own`, `cpl-link`, `cpl-opt` | The compiler's internal program and the transformations on it |
| `cpl-interp`, `cpl-engine`, `cpl-cpp` | Reference behavior, local execution and C++ generation |
| `cpl-judge`, `cpl-config` | Judge constraints and project configuration |
| `cpl-cases`, `cpl-cases-bin`, `cpl-corpus`, `xtask` | How contributors exercise the toolchain |

## Where to look up a fact

| Question | Starting point |
| --- | --- |
| What must a program mean? | [Language rules](../../spec/README.md) |
| Why did we choose that behavior? | [Language handbook](../language/overview.md) and [decisions](../../decisions.md) |
| Which crates can depend on which? | [Allowed edges](../../arch.toml) |
| What can a tool ask? | [API exports](../../crates/cpl-api/src/lib.rs) |
| Which behavior do we test? | [Suites](../../tests/suites.toml) and [case outcomes](../../tests/status.tsv) |
| What do we intend to change? | [Architecture plan](../../plan/next/architecture.md) and [component designs](../../plan/next/design/) |

The tour describes the implementation. The plan includes proposed features
and work in progress. The [historical target](architecture.md) records
earlier design choices. The tech-debt domain maintains this tour.
