# Feature: completion

> Status: draft for review (2026-12-03). Part of `../README.md`.

## 1. Contexts

`FileApi::complete(at)` classifies the cursor from the syntax tree, then lists candidates:

| Context (syntax at `at`) | Candidates |
|---|---|
| after `recv.` or `recv.pre` | members by the method-lookup rule (spec R08.1.4): inherent methods and fields, methods of traits in scope that the receiver's type implements, then extension fns whose `self` the receiver fits; a member shadowing an extension fn hides it |
| after `T.` or `T<A>.`, `T` a type's name | `T`'s variants and consts, the fns with no `self` it or a trait it has an impl of declares (`P.origin()`, `Str.default()`), as a written `T.name` finds them; plus its value's members when `T` is also a value (an enum's or domain's range) |
| after `D.` for a named domain | the library's `@member` types (`D.cuts`, `D.subsets`), also in types and dimensions (`[D.cuts]Int`); only expressions also offer the range's members |
| identifier in an expression | locals in scope (innermost first), params, fns and items of the module, imported items, std prelude |
| start of a call argument, including after a line break | values plus unused labels from the callee's signatures, excluding the method receiver and parameters already supplied by position |
| type position (`: T`, `<T>`, `-> T`) | types, traits (in bounds), type params in scope |
| `use` path | modules, then items of the module |
| struct literal field `S { f` | fields of `S` not yet given |
| `match` arm pattern | variants of the scrutinee's enum not yet covered |
| statement start | a bare name plus declaration keywords for a case-sensitive prefix of at least two letters (`str` → `struct`); not inside an expression or on a field line |
| inside a string, comment or number | nothing |

The receiver's type comes from the typed tree; when the receiver is `Error`, the result is
empty (no guess).

## 1a. Member candidates

The checker resolves a member by name (`member_on`: a bound's fn for a type parameter, then
`lookup_member` (fields, own methods, impl fns), then `extension`: a shaped impl, the module's
own fn, `method_for`, a `@coerce`d receiver). Completion never re-implements that order: the
items layer lists every name that could be a member of the receiver's type (its fields and
own methods, the fns of traits it has impls of, every library method name whose `self` it
fits, the module's fns with a `self`), and the checker answers each name through the same
lookup a written `recv.name` takes, keeping only names that resolve, with what they resolve
to. One checker entry, `members_of(recv)`, owns that answer. It runs when the body's facts are
solved, in the body's own context (a type parameter's bounds, the module), and its answer is
recorded in the hole's fact (`Error { wanted: Member { recv, offered } }`, resolution.md §6):
a checker built later outside the body would not know `T`'s bounds.

## 2. Item shape

`Completion` (`core.md` §8): `detail` is the signature or type in one line, or
`use std.module.name` for an unimported item. `insert` replaces the identifier prefix
range. `edits` adds the import or replaces the names in a simple one-line import
from the same module, preserving trailing comments. `docs` is the first doc paragraph,
`head` the declaration head on one line, `gives` the type it gives there (a fn's result, a
field's or local's type), `card` the doc in parts (`features/hover.md`), `alias` the other library's name the typed text
matched (`lower_b` offers `first_ge` with `C++ lower_bound`; names from `spec/lib/inventory.md`,
from the second letter, ranked as a caseless prefix after names that match themselves)
or an operator spelling (`a.in` offers `contains` with `operator in`), `sort` the rank.
`call_empty` (LSP `callEmpty`) is present only for a callable member after a dot, never
for a getter, field or bare name. It says whether any overload accepts zero arguments
besides the receiver. The plain text edit remains the name; a client can add parentheses
without parsing signatures. No snippets in the first release (`lsp.md` §6).
Declaration keywords use `CompletionKind::Keyword` (LSP kind 14). The edit inserts only
the word, not a space or a declaration template.
Argument labels use `CompletionKind::Param`. The colon distinguishes `lift:` from
a value named `lift`. Accepting the label inserts the colon and one trailing space
so parameter help opens at the value.

## 3. Ranking

An exact word operator on the receiver ranks before prefixes. Its method ranks alongside
getters on a bare dot. Symbolic operators stay with the other common methods.

Lexicographic key: prefix match (exact case, then case-insensitive, then subsequence); context
fit (a member whose result fits the expected type of the hole ranks first, from the checker's
expected type at `at`); scope distance (local, module, import, std); kind (fields and inherent
before trait, before extension); then label. Deterministic.

## 4. Broken code

The contexts must work in the recovery states of `recovery.md` §3: `a.` with nothing after,
`a.` before a newline whose next line is valid, `f(x, ` unfinished, a prefix inside an
unclosed bracket. The typed tree keeps the receiver's type even when the member access itself
is `Missing` (`recovery.md` R1).

## 5. Precision

Every label is a name legal at the cursor, and inserting it yields no `E0201` there
(`api.complete-legal`, 100%); locals and params in scope are always offered; an empty prefix
offers identifiers and, at the start of a call argument, legal argument labels.

A type's name is a value only called (`T(x)` builds or converts, R02.6.3, R07.8.1) or as a
path's head (`T.new()`), so at a bare name it is offered only where the next token on the line
is `(` (a struct, enum, alias, core type or domain; a trait can't be called) or `.`; before any
other token (`)`, `,`, an operator) none is (`host::after_name`, golden `type-as-value.cp`).
With nothing after it on the line, a type's name is offered too, ranked after every value
that matches as well (decided 2026-12-03): the contestant is usually about to type `(` or `.`,
and hiding `Seg` or `Mat` while they type it costs more than one extra entry. The replay
judges such an offer written as the call that makes it a value.

## 5a. Built so far, and what is not yet

Built (2026-12-03): the member context, both `recv.` and a name `recv` lacks (`recv.pre`), as
`FileApi::complete` and its tests. A generic `self` counts as fitting only when the receiver
meets its bounds (`S: Seq<T>` needs a `Seq` impl), as the call would demand. It answers in
an unfinished call or list, closed or not (`g(p.`, `[p.x, p.]`), after an operator and in a
condition: a `.` ending its line takes no name from the next (decision 797), and the hole sits
right after the `.`. In a name being typed it offers the locals and params the name sees: the
checker records each scope it closes (`TypedFn.scopes`, rolled back with a probe as `resolved`
is), the index adds each item's span so params scope to their fn, and a binder is seen when it
ends before the name and its innermost scope holds the cursor; the latest binder of a name
shadows the others. Top-level values are seen after their binder. A bare name that names
nothing also offers the fns and consts of the module's view (its own, imported and prelude
names), which the index reads once per file (`Index::module`); a local hides a fn of its
name. Where a value is missing (`let a = |`, `a + |`), the parser leaves a `MissingExpr` node
and the checker records the same hole there. Where the syntax is whole but a value may go,
the syntax says so (`cursor::value_may_start`) and the same names are offered: after a token
that wants a value on its right (an operator, `if`, `return`, `=>`, `..`), after the opening
bracket or `,` of arguments, a list, tuple, index or array size (`g(|)`, `[a, |]`, `xs[|`),
after the `:` of a one-line body, and at the start of a statement line that no struct, enum,
trait or impl holds. A name the syntax reads as a value but the checker recorded nothing for,
as in a statement cut off at the end of the file, offers the same (`cursor::bare_name_at`). With
nothing typed every name fits, so a name declared in this file ranks before a library's;
members still rank by kind. A `let` binder is seen after its statement, so `let x = x|`
offers an outer `x`, not itself; a `for` binder after its clause; a lambda's or an arm's
binder inside a `let`'s value right after itself. Open, each closed before completion leaves draft:
- A domain a body declares (`domain V = ..` inside a fn): only the checker's body scope has it.
  Top-level domains (`Decls::top_doms`), structs and enums offer from the module view; a
  variant named bare offers by the one rule the checker resolves it with
  (`views::bare_variant`, R02.7.1). A type position is the syntax's (`cursor::type_at`: a
  written type's first name, or blanks after `x:`, `->`, `<`, `?`, `impl`, `for`, a bound's
  `T:` or `+`, `type X =`, a tuple type's `(` or `,`, a record type's `:`, and after an
array's `]`); an array's size is a value or a domain and offers as a value; it offers the type parameters around it, then the view's types, or in a bound
  its traits. From two typed letters, matching std types or traits outside the view bring a
  `use` edit, as in expressions (`impl Fold` offers `Folds` from `std.algebra`).
  Except for domain members, a qualified type (`m.T`) and `Self` offer nothing yet, and hover on a type name
  waits for `Resolution::Type`. An alias naming a struct is offered as a value too, since a call
  of it builds the struct (`Z(0)` for `type Z = Mod<..>`, `Cell(1, 2)` for a tuple); an alias
  of a range, array or other type stays a type.
  An array's size offers the type parameters around it first, since a domain may be one
  (`[D]Int`). A generic call's type argument in an expression (`Set<|`, `read<In|`,
  `Map<Int, |`), which parses as a comparison until its `>`, offers types when the name before
  `<` names a type or a fn, as no comparison takes either.
- The golden cursor cases (testing.md) for each place above.
- Ranking has prefix match, then a member whose type fits the type its place wants (the
  checker's `TypeFit`; one that clashes is not demoted, as it may start the value, and an
  operator's method like `eq` never leads; a statement's `recv.` wants `()`, as dropping any
  other result is a lint (R06.4.8), and a generator or lender fits no type), then a member the file already names on any
  receiver (the program's own vocabulary), then how a member is written (`Standing`): a variant or const
  a type's name offers (`Dir.Up`), read like a field (a field or getter), called by name, a library method any receiver meeting its bounds has
  (`self: S`, `S: Seq<T>`), then one an `@operator` or `@derive` trait gives most types
  (`eq`, `add`, `clone`); then field before method, then label. Context
  fit needs the hole's expected type; trait vs extension needs `Resolution::Method { via }`
  (resolution.md §6).
- A member name that resolves (`p.norm|`) records no offers, so asking there offers nothing;
  an editor filters the list it got at `p.`. Recording offers at every member is too costly;
  the answer is computing them on demand in the body's context.
- `insert` and `edits` are `(Span, String)` until `TextEdit` lands in cpl-diag (core.md §8).
- The type, `use`, literal-field and pattern contexts.

## 6. Acceptance and budgets

Golden cases `tests/editor/complete/` per context; `corpus.completion-replay`: replaying corpus
solutions, the identifier the author typed next is among the candidates at each `.` and
identifier start in ≥ 98% of sites, median rank ≤ 3. A site is asked where an editor asks:
a member right after its `.`, a bare name at its first keystroke (with nothing typed a bare
name is asked only on demand, from a list cut at 200). Until the target is met the replay
holds floors that only rise (`editor_replay.rs`). Budget: requirement
`editor.complete-latency`; at most 200 items, `truncated` when cut.
