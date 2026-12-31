# How ownership becomes executable

Reading `xs[1]` asks the compiler to find an element. If the element
itself contains a list, the compiler must also decide whether the caller
can read it where it lives, must copy it, or can take ownership. A wrong
choice can change a result or turn a constant-time operation into a walk
over the entire list.

## Make the order of work explicit

*Lowering* translates the typed source into a smaller language for the
compiler. This is the intermediate representation, or **IR**. Here is a
conceptual expansion of the last line of the tour.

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

## First decision · Is this legal?

Picture a function that takes a view of a list and then grows the list
before reading the view again. Growing it could replace the buffer that
the view needs. The checker must follow the view from its creation to
its last use. Moving that last use before the mutation can make the
program legal.

Ownership checking runs on generic IR. It gathers facts for an item,
including the closures written inside it. It consults facts about other
functions when their effects matter. A callback that writes a captured
variable matters just as much as an explicit assignment. This stage can
report conflicts while the programmer is editing, before generating a
runnable program.

The implementation also marks borrowed shapes. Look for `Ty::Lent`,
the function's lending summary and the `lent` information on locals.
A container can own its outer storage while an element in it still
refers to another value. This is a particularly important boundary for
generators that yield views.

## Link the functions the program needs

A generic definition describes many possible functions. An *instance*
is one concrete version. `List<Int>.get` and a list access returning a
different element type may need different layouts. CP Lang's linker
starts from an entry point, finds the reachable code and resolves the
concrete versions needed by that build.

```rust
pub struct InstKey {
    pub func: FuncKey,
    pub targs: Vec<CTy>,
    pub sets: Vec<CSet>,
    pub checks: cpl_base::build::Checks,
}
```

Read this key as four questions. Which function? With which concrete
types? Which functions can its function-valued arguments hold? Which
checks run here?

A closure set describes the possible functions a value can call. If a
conditional chooses between two callbacks, the concrete program must be
able to call either. Recursive calls can expose more reachable instances.
Link resolves those dependencies, assigns program slots to functions and
globals, and records which source sites a trap can name.

The same IR vocabulary appears twice. `Func<Ty>` can still refer to
type parameters and trait methods. `Func<CTy>` has concrete types.
Several operations, such as a generic walk over the fields of a type,
must be resolved by then.

## Second decision · How should this run?

With concrete types available, ownership lowering chooses how parameters
are passed and what a frame must release on exit. It can borrow a
read-only buffer, move a value at its last use, or make a copy when the
program needs independent storage. Inspect `views`, `lent` and `drops`
on the concrete function.

A generator adds another path across a call boundary. A normal function
returns once. A generator can hand an item to its caller's loop body many
times. The IR calls that exchange a *region*. A yielded slice, the
loop variable and the callback must agree on the item and who keeps its
storage alive. Verifying only the ordinary return value misses this edge.

# Reference

- [Lowering queries](../../../crates/cpl-driver/src/linked/lowered.rs) call [generic lowering](../../../crates/cpl-lower/src/lib.rs).
- [Places, calls and functions](../../../crates/cpl-ir/src/ir.rs) define the vocabulary. [Instance keys and programs](../../../crates/cpl-ir/src/prog.rs) define the concrete result.
- [Ownership queries](../../../crates/cpl-driver/src/linked/own_check.rs), [lending](../../../crates/cpl-own/src/lend.rs) and [conflict checks](../../../crates/cpl-own/src/check/conflicts.rs) explain legality.
- [Reachability](../../../crates/cpl-link/src/reach.rs) and [instance lowering](../../../crates/cpl-driver/src/linked/lower.rs) connect the two decisions.
- [Ownership rules](../../../spec/core/05-ownership.md) describe the language. [Ownership design](../../../plan/next/design/ownership.md) explains the planned changes to borrowed representations.

[Next · How a program runs or becomes C++](execution.md)
