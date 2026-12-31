# How text acquires meaning

The front end of the CP Lang compiler turns source text into a program
whose names and types are known. Consider this complete file.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

`fn` defines a function, `x: Int` names its integer input, and `-> Int`
declares its result. `let` binds a name to a value. Here the second
element is 5 and the program prints 10. To accept the call, the compiler
has to answer three questions. Which declaration is `twice`?
What value does the argument produce? Can the
function accept it?

## Keep the source intact

```rust
// cpl-syntax
pub fn parse(src: &str) -> SyntaxFile
```

This Rust signature says that the parser reads source text and returns
a syntax tree for one file. The lexer breaks text into small units called
tokens, such as the name `twice`, the opening parenthesis and indentation.
The parser splits top-level items and parses them separately. A function,
including its attached documentation, is one example of an *item*.
The driver coordinates the compiler stages. Its request to parse a file
is a *query*, a computation whose result it can reuse. An edit can cause it to
scan the whole file and parse each item again.

The resulting tree preserves the original text, including whitespace,
comments and damaged syntax. Its immutable **green** nodes hold the
structure. A **red** view lets readers navigate that structure at a
particular position in the file. Typed syntax accessors let the checker
ask for a call's arguments without knowing their child numbers.

A missing closing parenthesis can produce both a tree and a diagnostic,
a message pointing at the place where the parser found a problem.
That combination lets hover and completion continue to work elsewhere
in the file.

## Give declarations an identity

Before checking the addition, the compiler records that `twice` takes an
`Int` and returns an `Int`. This declaration is enough information to
check many calls. The body supplies the implementation.

Each module groups names that belong together. An `ItemId` identifies
a source item by file, module, name and an occurrence number that
distinguishes repeated names. A `SourceId` pairs that identity with a
span, a range of bytes inside the item. To show an error, the driver
can add the item's current position. Inserting lines above
the function changes where the message appears.

The items stage collects declarations, imports, visibility, type names,
traits and implementations. A *trait* describes operations a type
supports. An *implementation* supplies those operations for a particular
type or family of types. The driver exposes both narrow item answers and
a `Decls` table covering many names visible together. Depending on the
entire table can cause an unrelated change to repeat work.

## Check the expression from both directions

```text
twice( xs[1] )
  |       |
  |       +-- the list supplies an Int
  +---------- the parameter expects an Int
```

Information flows inward from the parameter and outward from the
argument. This is **bidirectional checking**. An expression like `read()`
can use a known destination type to determine what value to read.

The checker uses a variable for each unknown type. *Unification*
solves those variables by asking which types must agree. A *coercion*
is a permitted conversion between types. A *trait obligation* asks
whether a required operation exists. These have different failure modes.
For example, knowing exactly which type a value has can reveal that it
lacks the required operation. Here the list's element type fills in
the unknown in `List<T>` with `T = Int`. The indexing operation must
exist for that list and an integer key. Its integer result already
matches the parameter, so the call needs no conversion.

Replace the last line with `print(twice(xs))`. The call still parses
and both names still resolve. Checking stops this program with
`E0302`, expected `Int`, found `List<Int>`. The argument supplies the
whole list. Adding the index back selects one element.

For a method call like `xs.get(1)`, `xs` is the *receiver*. The checker
considers operations defined on its type, extra methods available in
the current scope, and the shape of the arguments. It can try an
interpretation in a trial. A discarded trial rewinds its speculative
changes and diagnostics. Accepted name resolutions tell the editor which
declaration a token denotes.

## What checking gives the rest of the compiler

```rust
// Checker
pub fn finish_body(mut self, g: FnId) -> Option<BodyAnswer>
```

`FnId` identifies a function. `Option` allows for declarations without
a body. A body answer contains the typed function, diagnostics, nested closures
and facts that later stages need. A *closure* is a function value that
can carry variables from its surroundings. The answer records information
about possible function values and domains (named sets of keys that
can index a collection). It can also carry the peak
size of an input array. The same size estimate can be compared to two
judges' memory limits without inferring the function twice.

When a name fails to resolve, the checker can keep an error type with its
cause and continue. This helps it avoid blaming every surrounding
expression for the original mistake. If `twice` is misspelled, the most
useful message points at that name. The editor can still know the type
of `xs`.

# Reference

- [Parser](../../../crates/cpl-syntax/src/file.rs) builds the tree. [Driver items](../../../crates/cpl-driver/src/front/items.rs) assign and locate items. [IDs](../../../crates/cpl-base/src/ids.rs) define relative positions.
- [Declaration collection](../../../crates/cpl-items/src/decls/collect.rs) and [signature queries](../../../crates/cpl-driver/src/front/answers.rs) describe the available names.
- [Body query](../../../crates/cpl-driver/src/linked.rs) calls the [checker](../../../crates/cpl-check/src/answers.rs). [BodyAnswer](../../../crates/cpl-check/src/instances.rs) is the result to inspect.
- [Lookup](../../../crates/cpl-check/src/lookup.rs), [unification](../../../crates/cpl-check/src/unify.rs), [conversions](../../../crates/cpl-check/src/coerce.rs) and [trials](../../../crates/cpl-check/src/probe.rs) explain why a candidate wins.
- [Diagnostic sink](../../../crates/cpl-check/src/sink.rs) collects errors. [Resolution records](../../../crates/cpl-check/src/resolved.rs) feed the editor.

[All chapters](../overview.md) · [Next · Where the language meets its library](library.md)
