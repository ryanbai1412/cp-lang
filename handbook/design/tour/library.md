# Where the language meets its library

Open the definition of `List` to understand `xs[1]`. Much of the
behavior you experience as “the language” is ordinary CP Lang code.
You can follow an index operation all the way down to its storage.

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

This excerpt omits other methods. `T` stands for the element type. The
`@role(list)` annotation identifies which declaration supplies lists to
the compiler. The list holds storage, the first key, the key just past
the end and a capacity. Its length is `hi - lo`.

The indexing trait connects the bracket expression to the implementation.

```text
impl<T> IndexGet<Int, T> for List<T>:
    fn at(self, i: Int) -> lends T uses checks = self.get(i)
```

In the tour, `lo` is 0 and `hi` is 3. Key 1 passes the check and selects
5. `lends` tells callers that the result may borrow from an input. An
integer is cheap to take by value. The same signature also works when
the element owns a large buffer. `uses checks` lets the operation follow
the caller's checking policy.

## A key, a position and a domain

Read this second example from the conformance suite.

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

A run is a view of a consecutive group of equal elements. Both groups
have a first position, `nth(0)`. The second group's first **key** is 2,
because it begins at key 2 in `a`. Using `r[0]` would ask for a key
outside that second view. This distinction lets an algorithm take a
slice, find a result and use its key in the original sequence.

A *domain* names a set of positions. Think of a graph where vertices and
edges both have small integer labels. Separate domains let the compiler
distinguish a vertex key from an edge key. A numeric range such as
`1..=100` instead expresses a constraint on a number. A domain's identity,
its bounds and the representation of a stored element answer different
questions.

## Why printing an integer reaches so much code

`print` has a library declaration too. It accepts a group of values that
know how to format themselves. The library joins their representations
using the requested separator and terminator. It has to support one
integer, multiple values and sequences.

That abstraction is visible in the generated program. Even `print(1)`
reaches formatting and buffer operations. A compiler investigation often
starts by asking which library functions a tiny example makes reachable.

## Where the library ends

`cpl-std` embeds named module texts. The driver installs those texts as
inputs. The items stage discovers roles and implementations. The checker
uses them when it resolves syntax and calls.

Some operations need direct runtime support. An *intrinsic* is an
operation the compiler knows how to execute directly. A library function
with `@fast` can keep a readable body and use an intrinsic in a fast
execution path. The body gives the reference interpreter something to
compare against. Scalar operation and failure rules live in `cpl-ops`.

If a new sequence method gives the wrong answer, start with its library
body. If two methods fail only on one executor, find the smallest shared
operation on that path.

# Reference

- [List storage and indexing](../../../std/list.cp) and [sequences, slices and runs](../../../std/seq.cp) implement the examples.
- [Runnable position test](../../../spec/conformance/core-07/run-nth-is-positional.cp) and [sequence rules](../../../spec/core/07-sequences.md) define the expected behavior.
- [Domains](../../../std/domains.cp) and [index rules](../../../spec/core/04-indices.md) explain key types.
- [Output](../../../std/show.cp), [embedded modules](../../../crates/cpl-std/src/lib.rs) and [scalar operations](../../../crates/cpl-ops/src/lib.rs) show the boundary between CPL and Rust.

[Next · How ownership becomes executable](ownership.md)
