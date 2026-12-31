# How ownership becomes executable

In CP Lang, an owner is responsible for keeping storage alive and
eventually releasing it. A borrower uses that storage for a limited
time. Start with an example where the distinction is easy to miss.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

Reading `xs[1]` asks for the second element, 5. If the element
itself contains a list, the compiler must also decide whether the caller
can read it where it lives, must copy it, or can take ownership. A wrong
choice can change a result or turn a constant-time operation into a walk
over the entire list.

## Make the order of work explicit

*Lowering* translates the typed source into a smaller language for the
compiler. This is the intermediate representation, or **IR**. Here is a
conceptual expansion of the line that prints 10.

```text
element = read the element of xs at key 1
answer  = call twice(element)
call print(answer)
```

Here are two lines from the optimized dump of the example's entry point.

```text
let %4: Int = at<Int>(view g50, 1)
let %5: Int = twice(%4)
```

`g50` is the global slot for `xs` in this build. The numbers can change
as the program changes. `at<Int>` reads the list in place. Temporary
`%4` holds the integer 5 and `%5` holds 10. The addition inside `twice`
never needs to know where that 5 came from.

The real IR has local slots, statements, calls, checks and source sites.
A *place* describes where a value lives, such as a local or a field.
An expression describes a computation. Pulling operations with observable
effects into statements gives each executor the same order to follow.
For example, a check that stops the program must happen before any
output that depends on a successful read.

This Rust definition lists the three ways a call can pass an argument.
`T` identifies the stage's type information. Exactly one alternative
applies to each argument.

```rust
pub enum Arg<T: IrStage> {
    Value(Expr<T>),
    View(Place<T>),
    Lend(Place<T>),
}
```

A value supplies a result. A view lets the callee read a place directly.
A lend here gives it access to write a place. In source code the word
`lends` on a return type has a related use. It says the returned value
may still depend on the caller's storage.

## Can two arguments refer to the same storage?

```text
struct S(left: Int, right: Int)
fn both(mut a: Int, mut b: Int): a += b
var s = S(1, 2)
both(mut s.left, mut s.right)
print(s.left)
```

`S` groups two integers. `var` lets the program change `s`. Each `mut`
gives the function permission to write the named field for the duration
of the call. Here the fields are distinct, so the addition changes
`left` from 1 to 3 and the program prints `3`.

Change the call to `both(mut s.left, mut s.left)`. Both arguments still
have the expected integer type. Ownership checking rejects the call
with `E0601` because it would give out two writable references to the
same field at once. Even though this body only reads `b`, the declared
permission covers writes too.

Picture a function that takes a view of a list and then grows the list
before reading the view again. Growing it could replace the buffer that
the view needs. The checker must follow the view from its creation to
its last use. Moving that last use before the mutation can make the
program legal.

Ownership checking runs on *generic* IR, where a type like `List<T>`
can still stand for lists of many element types. It gathers facts for
one definition, including closures (functions that capture surrounding
variables). It consults facts about other
functions when their effects matter. A callback that writes a captured
variable matters just as much as an explicit assignment. This stage can
report conflicts while the programmer is editing, before generating a
runnable program.

The implementation also marks borrowed shapes. Look for `Ty::Lent`,
the function's lending summary and the `lent` information on locals.
A container can own its outer storage while an element in it still
refers to another value. This is a particularly important boundary for
generators, functions that supply one value at a time to a loop.

## Who releases the storage?

Linking selects concrete versions of the functions the program uses.
Once the compiler knows the actual types, *ownership lowering* makes
the storage decisions explicit. A move transfers responsibility for
the value to a new owner. A copy lets both values be used independently.
A drop releases a value when its owner is finished with it.

In the first example, `at` can borrow the list during the call. The
integer result can outlive the list. Reading a nested list by reference
would instead keep the original storage relevant. A function's `views`,
`lent` and `drops` fields record how its inputs and local values behave
and what the function needs to release before it returns.

A generator adds another path across a call boundary. A normal function
returns once. A generator can hand an item to its caller's loop body many
times. The IR calls that exchange a *region*. A slice is a view of a
range of elements. When a generator yields a slice, its producer and
the callback (the code that handles each item) must agree about the
storage it borrows. A check of the ordinary return value misses this
path. This is one reason to test a loop all the way through generated C++.

# Reference

- [Lowering queries](../../../crates/cpl-driver/src/linked/lowered.rs) call [generic lowering](../../../crates/cpl-lower/src/lib.rs).
- [Places, calls and functions](../../../crates/cpl-ir/src/ir.rs) define the vocabulary. [Instance keys and programs](../../../crates/cpl-ir/src/prog.rs) define the concrete result.
- [Ownership queries](../../../crates/cpl-driver/src/linked/own_check.rs), [lending](../../../crates/cpl-own/src/lend.rs) and [conflict checks](../../../crates/cpl-own/src/check/conflicts.rs) explain legality.
- [Repeated field test](../../../spec/conformance/core-05/same-field-lent-twice.cp) specifies the rejected call. [Instance lowering](../../../crates/cpl-driver/src/linked/lower.rs) applies concrete storage decisions.
- [Ownership rules](../../../spec/core/05-ownership.md) describe the language. [Ownership design](../../../plan/next/design/ownership.md) explains the planned changes to borrowed representations.

[All chapters](../overview.md) · [Next · Which functions go into a program](linking.md)
