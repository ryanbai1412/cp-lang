# Which functions go into a program

CP Lang's standard library defines a list once, for any element type.
The code that reads a list needs to know what each element looks like
in memory. *Linking* is where the compiler finds the functions the
program can call and picks the versions it needs.

```text
let xs = [2, 5, 8]
print(xs[1], xs[2])
let rows = [[2, 5], [8, 13]]
print(rows[1][0])
```

Keys start at zero. The first line of output is `5 8`. The second
is `8` because the second row is `[8, 13]` and its first element is 8.
There are four bracket operations, but only two kinds of element read.

## When can two calls share code?

Think of the library's indexing method as `at(list, key)`. Its
definition uses `T` as a placeholder for the element type. Substituting
an actual type for a placeholder is called *specialization*. A particular
version of a function is an *instance*.

The reads of `xs[1]` and `xs[2]` can share the same instance. They
both read integers. The two keys are ordinary input values. By contrast,
`rows[1]` reads an entire `List<Int>`, a list of integers. Its result
can borrow the inner list's storage. The final `[0]` reads an integer
again. Borrowing and check settings also affect which code can be shared.
Counting brackets alone cannot predict the number of emitted functions.

## How does the compiler find everything?

The compiler puts the statements outside functions into an entry point
called `main`. That is where the search starts for this program.

1. Follow the calls from `main` to list construction, indexing and printing.
2. For each call, resolve the implementation and work out its instance.
   An operation such as indexing may have several implementations.
   The receiver type tells the compiler which one applies.
3. Follow the calls made by each newly reached instance. Printing
   integers, for example, reaches formatting and output routines.
4. Stop when every reachable call has a target and no new work remains.
   A recursive call back to the same instance can reuse its entry.

The result includes functions, storage for global values such as `xs`
and a mapping from operations to source locations. That mapping lets
a runtime failure point back to the indexing expression.

## What identifies a version?

CP Lang's compiler is written in Rust. This record identifies one
instance. `Vec`
means a list, and `CTy` is a concrete type such as `Int`.

```rust
pub struct InstKey {
    pub func: FuncKey,
    pub targs: Vec<CTy>,
    pub sets: Vec<CSet>,
    pub checks: cpl_base::build::Checks,
}
```

- `func` identifies the definition or a version prepared for a particular
  calling context, such as one that receives borrowed data.
- `targs` supplies the actual type arguments that replace placeholders.
- `sets` records which functions a function-valued argument might call.
  If a program chooses between two callbacks at runtime, the compiler
  needs code for both possible targets.
- `checks` records the active runtime checks for this instance. A list
  access in a checked local run can stop on a bad key. A contest build
  can omit that check.

## What happens to the function body?

The compiler's intermediate representation (IR) is a small language
of operations such as calls, reads and assignments. `Func<Ty>` describes
a body that can still mention placeholders and unresolved operations.
`Func<CTy>` describes a body with concrete types. The compiler can now
choose where to borrow, copy or release storage and prepare the program
for execution.

An instance key identifies which version a caller needs. Editing the
body can change the code for that key. The compiler also tracks which
inputs each saved answer read so it can redo the affected work. To
investigate a slow edit, count the instances recomputed. To investigate
a large submission, look at the bytes each reachable function contributes.

# Reference

- [Instance key and program](../../../crates/cpl-ir/src/prog.rs) and [function representation](../../../crates/cpl-ir/src/ir.rs) define both sides of linking.
- [Reachable bodies](../../../crates/cpl-link/src/reach.rs) are the inputs the linker requests. [Check reachability](../../../crates/cpl-driver/src/linked/reach.rs) tracks which settings matter.
- [Ownership lowering](../../../crates/cpl-driver/src/linked/lower.rs) and [optimization](../../../crates/cpl-driver/src/linked/opt.rs) operate on concrete instances.
- [Edit tests](../../../crates/cpl-driver/src/tests/early_cutoff.rs) check which answers survive a source change.

[All chapters](../overview.md) · [Next · How a local run works](execution.md)
