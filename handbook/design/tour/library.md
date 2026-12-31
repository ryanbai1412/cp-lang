# Where the language meets its library

CP Lang ships a standard library written in CP Lang. To see how the
compiler and library divide the work, start with a list and a read.

```text
let xs = [2, 5, 8]
print(xs[1])
```

The list's keys start at zero. Key 1 selects the second element, so
this prints `5`. The compiler recognizes the brackets and finds the
operation for a list with an integer key. The library defines what that
operation does.

## Open the brackets

The useful parts of the list definition are short enough to read here.

```text
@role(list)
pub struct List<T>:
    var buf: Raw<T>
    var lo: Int
    var hi: Int
    var cap: Int

    pub fn get(self, i: Int) -> lends T uses checks:
        check_key(lo <= i and i < hi)
        buf[i]
```

This excerpt omits other methods. `pub` makes a declaration public.
`struct` groups fields, `var` marks a changeable field and `self` is
the list on which the method runs. `Raw<T>` stores the elements.
`T` stands for the element type, here `Int`. The
`@role(list)` annotation identifies which declaration supplies lists to
the compiler. The list holds storage, the first key, the key just past
the end and a capacity. Its length is `hi - lo`.

A *trait* describes a capability. `IndexGet<Int, T>` asks for a way
to read an element of type `T` using an integer key. This implementation
supplies it for every element type.

```text
impl<T> IndexGet<Int, T> for List<T>:
    fn at(self, i: Int) -> lends T uses checks = self.get(i)
```

Read the calls as `xs[1]` → `at(xs, 1)` → `xs.get(1)`. For this list,
`lo` is 0 and `hi` is 3. Key 1 passes the check and selects
5. `lends` tells callers that the result may borrow from an input. An
integer is cheap to take by value. The same signature also works when
the element owns a large buffer. `uses checks` lets the operation follow
the caller's checking policy. With key checks on, an out-of-bounds
access that reaches `check_key` stops execution at that point. A judge
build switches those checks off. The program still needs a valid key.

## A key, a position and a domain

A view lets you read part of a collection using the original storage.
Try this complete example from the compiler's language tests.

```text
let a = [1, 1, 2, 2, 2]
for r in a.runs():
    print(r.nth(0), r.len, r.keys.first!)
```

It prints two lines.

```text
1 2 0
2 3 2
```

A run is a view of a consecutive group of equal elements. Each line
prints the first value, number of elements and first key. The `!`
extracts a first key that is guaranteed to exist because each group
is nonempty. Both groups
have a first position, `nth(0)`. The second group's first **key** is 2,
because it begins at key 2 in `a`. Using `r[0]` would ask for a key
outside that second view. This distinction lets an algorithm take a
slice, find a result and use its key in the original sequence.

A *domain* names a set of keys. Think of a graph where vertices and
edges both have small integer labels. Separate domains let the compiler
distinguish a vertex key from an edge key. A numeric range such as
`1..=100` instead expresses a constraint on a number. A domain's identity,
its bounds and the representation of a stored element answer different
questions.

## Why printing an integer reaches so much code

`print` has a library declaration too. Its `ShowAll` trait checks that
every argument can be printed. It accepts a group of values that
know how to format themselves. The library joins their representations
using the requested separator and terminator. It has to support one
integer, multiple values and sequences.

That abstraction is visible in the generated program. Even `print(1)`
reaches formatting and buffer operations. A compiler investigation often
starts by asking which library functions a tiny example makes reachable.

## Where the library ends

The Rust library `cpl-std` embeds the standard library's source files
in the compiler. The driver, which coordinates compilation, supplies
them alongside user code. The compiler collects declarations, finds
annotations such as `@role(list)` and records trait implementations.
The type checker uses these records when it resolves syntax and calls.

Some operations need direct runtime support. An *intrinsic* is an
operation the compiler knows how to execute directly. A library function
with `@fast` can keep a readable body and use an intrinsic in a fast
execution path. The reference interpreter can run the original body,
giving tests an independent result to compare with the fast path.
`cpl-ops` defines operations on individual values, such as integer
arithmetic, and when those operations fail.

If a new sequence method gives the wrong answer, start with its library
body. If two methods fail only on one executor, find the smallest shared
operation on that path.

# Reference

- [List storage and indexing](../../../std/list.cp) and [sequences, slices and runs](../../../std/seq.cp) implement the examples.
- [Runnable position test](../../../spec/conformance/core-07/run-nth-is-positional.cp) and [sequence rules](../../../spec/core/07-sequences.md) define the expected behavior.
- [Domains](../../../std/domains.cp) and [index rules](../../../spec/core/04-indices.md) explain key types.
- [Output](../../../std/show.cp), [embedded modules](../../../crates/cpl-std/src/lib.rs) and [scalar operations](../../../crates/cpl-ops/src/lib.rs) show the boundary between CPL and Rust.

[All chapters](../overview.md) · [Next · How ownership becomes executable](ownership.md)
