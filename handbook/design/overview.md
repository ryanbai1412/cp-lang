# How CP Lang works

CP Lang lets a contestant write a solution, understand it while editing,
run it locally and produce a single C++ file for a judge. This tour follows
one program through all four activities. You can read it without knowing
Rust or having built a compiler.

Read this CP Lang (CPL) program from the last line inward. If you have
the `cpl` command installed, save it as `tour.cp` and run `cpl run tour.cp`.
The [hands-on guide](tour/investigation.md) also runs it from source.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

`let` gives the list a name. Its keys start at zero, so `xs[1]` reads
the second number, 5. The first line defines a function. It takes an
integer named `x`, returns an integer (the `-> Int` part) and gives the
calculation after `=`. Passing 5 to `twice` gives 10. The last line
prints `10`. Statements outside functions run when the program starts.

An editor can tell you that `twice` returns an integer before you run
anything. Calculating 10 requires executing the program. A contest judge
is a separate machine that compiles the submitted C++ and runs it on
hidden inputs. It needs the list and printing code too.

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

The command-line interface (CLI), browser playground and editor all
use the same programming interface (`cpl-api`). A *workspace* remembers
files between questions. The compiler starts with a question and works
back to the information it needs. The formatter can work from tokens,
the individual words and symbols in the source. A hover asks what the
name under the pointer means. A full check
includes ownership. Running the program also needs concrete functions
and storage layouts. A layout tells the machine how many bytes a value
needs and where its parts live.

Read the middle of the diagram as successive decisions. *Lowering*
rewrites convenient syntax into simple operations. Ownership decides
who can change a value while someone else reads it. Linking picks the
versions of library functions needed for the actual types in use.
Canonicalization gives similar operations one common form. Optimization
then reduces the work needed to run them. The reference interpreter
executes an earlier form so we can check the result of those changes.

For the example, the checker discovers that `xs` is a `List<Int>`.
The standard library supplies the indexing operation, which reads `5`.
The body of `twice` becomes an integer addition. Printing draws in
formatting, string storage and output code. The local engine executes
that work. The judge file contains the code to do it on another machine.

## Two ways to read the code

**Follow a value** when a program behaves incorrectly. At the call to
`twice`, expect the integer 5. If you see a different input, look at
list creation and indexing. If you see 5 going in and 10 coming out,
the next place to look is printing.

**Follow a dependency** when an edit is slow or a result is stale. If you
change `x + x` to `x + x + 1`, the result becomes 11. The signature stays
`Int -> Int`. The caller can reuse its type check even though the next
run needs the new implementation.

Most of the compiler is written in Rust. Rust calls a separately
compiled unit a *crate*. The stage crates
implement the operations in the diagram. `cpl-driver` connects them
through a database of saved answers. `cpl-api` gives tools a common way
to ask questions. Each chapter ends with the files worth opening.

## Read in order

Each chapter includes its own example and explains the terms it uses.
For a first read, follow the list below. For a concrete problem, start
with the chapter closest to the symptom. The reference sections point
to the implementation for readers who want to go deeper.

1. [What happens when you edit](tour/workspace.md) explains snapshots, query keys and reuse.
2. [How text acquires meaning](tour/checking.md) follows `twice` through parsing, declarations, inference and diagnostics.
3. [Where the language meets its library](tour/library.md) opens `xs[1]` and `print` and explains domains, keys and views.
4. [How ownership becomes executable](tour/ownership.md) explains safe reads and writes with two calls that differ by one field.
5. [Which functions go into a program](tour/linking.md) shows when two calls can share one implementation.
6. [How a local run works](tour/execution.md) compares the interpreter and engine and follows a runtime failure.
7. [What the judge receives](tour/submission.md) follows a build into C++ and explains what a local run can miss.
8. [How tools share the compiler](tour/tools.md) traces a hover, a command and a playground run.
9. [How to investigate a change](tour/investigation.md) walks through the commands, expected answers and tests.

## How to read the excerpts

The runnable examples use CPL. The shorter Rust excerpts show the
interfaces between parts of the compiler. Read `pub fn` as a function
available to callers. `&self` means it reads the object you called it on.
`&mut self` lets it modify that object. Angle brackets supply a type,
so `Vec<Diagnostic>` means a list of messages about the source. An
`Option<T>` may have no value. A `Result<T, E>` contains either a success
value of type `T` or an error of type `E`.

As a check, imagine replacing `xs[1]` with `xs`. The parser still sees a
call. The checker now finds a list where an integer is required and
reports `E0302`. No execution is needed to find that mistake.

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
