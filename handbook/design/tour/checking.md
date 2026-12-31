# How text acquires meaning

The parser can recognize `twice(xs[1])` as a call even while you are
typing it. The compiler then has to answer three questions. Which
declaration is `twice`? What value does the argument produce? Can the
function accept it?

## Keep the source intact

```rust
// cpl-syntax
pub fn parse(src: &str) -> SyntaxFile
```

The lexer breaks text into tokens, including layout such as indentation.
The parser splits top-level items and parses them separately. A function,
including its attached documentation, is one example of an *item*.
The driver's parse query operates on the file. An edit can cause it to
scan the whole file and parse each item again.

The resulting tree preserves the original text, including whitespace,
comments and damaged syntax. Its immutable **green** nodes hold the
structure. A **red** view lets readers navigate that structure at a
particular position in the file. Typed syntax accessors let the checker
ask for a call's arguments without knowing their child numbers.

A missing closing parenthesis can produce both a tree and a diagnostic.
That combination lets hover and completion continue to work elsewhere
in the file.

## Give declarations an identity

Before checking the addition, the compiler records that `twice` takes an
`Int` and returns an `Int`. This declaration is enough information to
check many calls. The body supplies the implementation.

An `ItemId` identifies a source item by file, module, name and an
occurrence number that distinguishes repeated names. A `SourceId`
pairs that identity with a span relative to the item. To show an error,
the driver can add the item's current position. Inserting lines above
the function changes where the message appears.

The items stage collects declarations, imports, visibility, type names,
traits and implementations. A *trait* describes operations a type
supports. An *implementation* supplies those operations for a particular
type or family of types. The driver exposes both narrow item answers and
a scope-wide `Decls` table during the migration to finer queries.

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

The checker temporarily gives unknown types variables. *Unification*
solves those variables by asking which types must agree. A *coercion*
is a permitted conversion between types. A *trait obligation* asks
whether a required operation exists. These have different failure modes.
For example, knowing exactly which type a value has can reveal that it
lacks the required operation.

For a method call, the checker considers the receiver, the available
members and extensions, and the shape of the arguments. It can try an
interpretation in a trial. A discarded trial rewinds its speculative
changes and diagnostics. Accepted name resolutions tell the editor which
declaration a token denotes.

## What checking gives the rest of the compiler

```rust
// Checker
pub fn finish_body(mut self, g: FnId) -> Option<BodyAnswer>
```

A body answer contains the typed function, diagnostics, nested closures
and facts that later stages need. A *closure* is a function value that
can carry variables from its surroundings. The answer records information
about possible function values and domains. It can also carry the peak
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

[Next · Where the language meets its library](library.md)
