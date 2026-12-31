# 1. Lexical structure and grammar

Status: draft for 0.3.0. Sources: decisions 10 (archived chapter
`design/spec/10-syntax.md`), 20, 22, 70, 93, 98, 111, 124-137, 140.
Where those disagree, the later decision wins and this chapter states the
result.

## The model in one paragraph

Source is ASCII outside strings and comments, with `//` comments and
`///` Markdown doc comments. Blocks are indentation after a `:`, as in
Python, and a short body may follow the `:` on the same line. Each idea
has one spelling: rejected spellings (`++`, `#` comments, `enumerate`)
are errors that name the accepted form. The later decision wins where
older sources disagree, and this chapter states the result.

## 1.1 Source text

A source file is UTF-8. Bytes outside ASCII may appear only inside string
literals and comments; anywhere else they are a lex error. `Char` and
`Str` values are ASCII (decision 1.6), so a non-ASCII byte inside a
`Char` or `Str` literal is an error too; only comments may carry other
text. (R01.1.1)

- `//` starts a comment that runs to the end of the line. There are no
  block comments. `#` is not a comment; the lexer says so and offers the
  fix. (R01.1.2)
- `///` starts a doc comment attached to the next item. Doc comments are
  Markdown; the first sentence is the summary shown by hover and
  `cpl doc`. Labelled lines after the prose (`cost:`, `traps:`,
  `example:`, `empty:`, `ties:`, `order:`) state the facts every public
  library function documents (`std/README.md`). (R01.1.3, permits)
- A source line may end in `\n` or `\r\n` on every platform. The `\r` is
  part of the line end, never of a token, comment or string, so a file
  saved on Windows means the same program; `cpl fmt` keeps the file's line
  ending. A `\r` that does not start a `\r\n` is an error, in a string or
  comment too; a string writes the escape `\r`. (R01.1.4)

## 1.2 Layout

Blocks are indentation-based and opened by a line ending in `:`.

<!-- given: struct P: x: Int, y: Int -->
```cp
fn dist(a: P, b: P) -> Int:
    abs(a.x - b.x) + abs(a.y - b.y)
```

- Indentation is spaces only; a tab in leading whitespace is an error.
  The width is free but must be consistent inside one block, and a
  dedent must land exactly on an enclosing level. (R01.2.1)
- A logical line ends at a newline outside brackets. Inside `( )`,
  `[ ]` and `{ }` newlines and indentation are ignored, with one
  exception: a line that ends in `=>` (a block lambda) or in `:` (a
  bracketed `match`, `if` or `else` block) resumes layout until the
  matching dedent (decision 98). A `.` that ends a line takes no member
  name from the next line, inside brackets too: `g(xs.` then a newline
  is a member still being typed (decision 797); a chain wraps with the
  `.` leading the next line. (R01.2.2)
- A one-line body follows `:` or `=` on the same line. A deeper line
  after a one-line body is "unexpected indent", unless it is a
  continuation line (below), which extends that body. (R01.2.3)
- **Continuation.** A line indented deeper than the previous logical
  line, where that line does not end in `:`, continues it when its first
  token is `.`, `??`, `and`, `or` or a binary operator, or `elif`/`else`
  while the line holds an inline `if` no `else` has closed; blank and
  comment-only lines between are skipped, as they are for blocks. This is how
  method chains and fallbacks wrap without brackets: (R01.2.4)

  <!-- given:
    let xs = [3, 1, 2]
    fn p(x: Int) -> Bool = x > 1
    fn f(x: Int) -> Int = 2 * x -->
  ```cp
  let best = xs.filter(p)
      .map(f)
      .max() ?? 0
  ```

- `;` separates simple statements on one line
  (`if c: a.push(x); continue`). It never ends a line or follows a block
  header. `{ ... }` is an inline expression block whose statements are
  separated by `;` and whose value is its last expression. (R01.2.5)
- Trailing commas are allowed in every comma-separated list. (R01.2.6)

## 1.3 Names

Identifiers are `[A-Za-z_][A-Za-z0-9_]*`. Case is part of the grammar:

- Types, domains, traits, type parameters and enum variants are
  `PascalCase`: `Some(x)`, `None`, `Ev.Add(v)`, `Dir.L` (decision 157).
  `true` and `false` are lowercase literals. (R01.3.1)
- Values, functions, fields and modules are `snake_case` or lower camel;
  a `let` or `var` binding with an uppercase first letter is an error
  ("values are lowercase; `N` would read as a type"). A `const` may be
  named like a variant, `const P = 1e9 + 7`, or lowercase like the operation
  values `inf` and `add`; a lowercase name in a pattern still binds (R02.7.1),
  so compare a lowercase `const` with a guard (decision 369). (R01.3.2)
- So a pattern needs no lookup to read: a capitalized name is a variant
  or constant, a lowercase name binds. `match h: Big => ...` tests the
  variant; `match h: big => ...` binds `big`. (R01.3.3)
- In an expression, `Name<` opens type arguments when `Name` is
  capitalized and what follows parses as type arguments closed by `>`,
  and `name<` (lowercase) when the closing `>` (or a split `>>`) is
  immediately followed by `(` or by the end of the expression (`)`, `]`,
  `}`, `,`, or the line's end), as in `s.parse<Mod<P>>()` and
  `let g = id<Int>`, and no argument is a bare lowercase name.
  So `a < b` and `a < b > c` are comparisons, and there is one spelling,
  with no `::`. A lowercase generic function takes its type arguments from
  the expected type, or explicitly as `read<[n]Int>()`. (R01.3.4)
- `_` is the discard name in patterns and parameters. (R01.3.5)

### Reserved words

The 33 keywords are:

```text
let var const fn struct enum domain type use pub if elif else for while
in match return break continue and or not assert mut self unchecked
true false trait impl lends yield
```

`todo` is a primary expression and `context`, `marker`, `uses` and `lend` are
contextual words (R11.1.2, R09.1.3): each is a keyword only where the
grammar expects it and an ordinary name elsewhere.

`Some` and `None` are not reserved: they are the variants of `?T`, in
the prelude like any other name, so a user enum may also have a `None`
variant (`Side.None`). (R01.3.6, permits)

Contextual words are keywords only in the position shown and ordinary
names elsewhere:

| Word | Position |
|---|---|
| `is` | `x is pat` in value position (decision 111) |
| `with` | `with ctx(...):` blocks and `@with` (chapter 9); record update `x with f: v` |
| `yields` | `-> yields T` on a generator fn (chapter 6) |
| `move` | before a lambda or a nested `fn`: it takes what it captures (see R05.10.15) |
| `from` | `yield from e` in a generator body (R06.3.6) |
| `repeat` | `repeat k:` at the start of a statement, `k` evaluated once; a block run `k` times, the same as `for _ in 0..k:`, with `break`, `continue` and `return` acting as there; write it when the index is unused |
| `law` | inside a `trait` or `impl` body (chapter 8) |
| `where` | trait bounds after a signature (chapter 8) |
| `without` | row types `..R without (u, v)` (chapter 8) |
| `mod`, `extern` | inline modules and judge-provided fns (chapter 11) |
| `by` | range steps `0..n by 2` |
| `of` | constrained strings `Str of "01?"` (chapter 2) |
| `Self` | inside `trait` and `impl` bodies |

`unchecked:` opens a block whose arithmetic and indexing checks are off
in every build (chapter 9); it is a statement, never an expression. (R01.3.7)

## 1.4 Literals

- **Integers**: decimal with `_` separators, `0x...`, `0b...`.
  Scientific literals that denote an exact integer are `Int`:
  `2e5`, `1e9 + 7`, `4e18`. A literal's type is the singleton range
  `v..=v`, which widens as arithmetic proceeds (chapter 3). (R01.4.1)
- **Floats** are the other literals with a `.` or an exponent: `0.5`,
  `2.0`, `1.5e-9`. A literal with an exponent is an `Int` whenever its
  value is an exact integer, whatever its mantissa: `1.5e5` is `150000`,
  `2.5e-1` is a float. Without an exponent, a `.` makes a float.
  `.5` and `5.` are errors. Where an `F64` is expected (an annotation,
  argument, return, `min=`, or the other operand of an `F64` operator), an
  integer literal in any spelling is that `F64`: `var r: F64 = 1e18`,
  `r min= 0`, `x * 2`. This is the literal's type, as with a domain or range
  type, not a conversion, so a non-literal `Int` still needs `F64(n)`
  (R08.5.2). A literal F64 can't hold exactly, such as `9007199254740993`,
  is E0302 naming `F64(...)`. (R01.4.2)
- **Chars**: `'c'`, exactly one ASCII character or one escape
  (`\n \t \r \0 \\ \' \xHH`, `HH <= 7F`). `'ab'` is an error that
  suggests `"ab"`. (R01.4.3)
- **Strings**: `"..."` with the same escapes plus `\"`. Every string
  literal interpolates: `"Case #{t}: {ans}"`; `{{` and `}}` are literal
  braces; `r"..."` is raw (no escapes, no interpolation). Format specs
  follow a colon inside the braces: `"{x:.9}"`, `"{v: }"` (chapter 10). (R01.4.4)
- `true`, `false`, `None`.
- **Lists** `[a, b, c]`, **maps** `[k: v, k2: v2]` (`[:]` is empty),
  **tuples** `(a, b)`, **records** `(lo: 1, hi: n)`. (R01.4.5)
- **Literal-union types** use literals as types: `'+' | '-'`,
  `"add" | "del"` (decision 135).

`++` is a lex error ("CP Lang concatenates with `+`"). (R01.4.6)

## 1.5 Operators and precedence

Tightest first:

1. postfix: `.f`, `.0`, calls `f(...)`, indexing `a[i]`, `!` (unwrap or
   trap), `?` (propagate `None`), `is pattern` (so `a + b is P` is
   `a + (b is P)`; parenthesize the left side)
2. `**` (right-associative; the right operand may start with unary `-`)
   On `Int`, `x ** k` is the exact power: a negative `k` traps (R0001), and a
   result past 64 bits traps like `*` (R0202). On `Mod<P>`, `x ** k` is the modular power. With literal operands it folds
   at compile time, so `read<1..=2 ** 29>()` has a static bound. (R01.5.8)
3. unary `-`, `+` (numeric only), `~`
4. `*`, `/`, `%`
5. `+`, `-`
6. `<<`, `>>`
   `x << k` is `x * 2 ** k`, with `*`'s overflow rule: on `Int` and `I128` a result
   that doesn't fit traps (R0202), a negative `x` included, so `-1 << 3 == -8`;
   `wrapping_shl` and `U64` wrap. `x >> k` is `x / 2 ** k` rounded down. `k` must be
   in `0..64` (`0..128` on `I128`), else the shift traps (decision 21.6). (R01.5.10)
7. `&`
8. `^` (xor only; power is `**`)
9. `|`
10. ranges `..`, `..=` (and the one-sided forms)
11. comparisons `< <= > >= == != in`, chainable in one direction only
12. `not`
13. `and` (lazy right side)
14. `or` (lazy right side)
15. `??` (right-associative, lazy right side)
16. lambdas `=>`, inline `if ... else ...`

So `-x ** 2` is `-(x ** 2)`, `not a == b` is `not (a == b)`, and
`s & (s << 1) == 0` is `(s & (s << 1)) == 0`. (R01.5.1)

- On `Bool`, `!=` is exclusive or; `^`, `&` and `|` are integer
  operators only, and on `Bool` the error names `!=`, `and` or `or`.
  (R01.5.9)

- `/` and `%` are Euclidean: `%` is never negative and
  `a == (a / b) * b + a % b`, so `7 / -2 == -3` and `7 % -2 == 1`. For a
  positive divisor `/` is floor division (decision 347). (R01.5.2)
- Chained comparisons keep Python's meaning, each operand evaluated
  once, but only when every link points the same way: `0 <= i < j <= n`
  is legal; `a < b > c` and any chain containing `==`, `!=`, `in` or
  `not in` is an error
  suggesting `and` (decision 130). (R01.5.3)
- Operands and arguments evaluate left to right. Assignment evaluates
  the right side first, then the place (chapter 5). (R01.5.4)
- `and`, `or`, `+`, `*`, `min`, `max`, `gcd`, `^`, `&`, `|` are also
  operation values (`xs.fold(or)`, `SegTree(max, a)`; `lib/ops-ranges.md`).
  `add` is the prelude name of `+` as a value: the same value, so `act: +`
  and `act: add` are one argument. (R01.5.5)
- `??` written next to `+ - * / %` without parentheses is an error:
  `a ?? 0 + 1` must be written `(a ?? 0) + 1` or `a ?? (0 + 1)`, since
  either reading is a common slip. (R01.5.6)
- `and` and `or` short-circuit: they evaluate their right side only when the left side does
  not decide the result, like `??`: `j < m and a[j] > 0` never reads
  `a[j]` when `j == m`. As a value (R01.5.5) each is std's eager fn of two
  `Bool`s, `logical_and` or `logical_or` (`@operator("and")`, R06.4.12), so
  `xs.fold(and)` evaluates every element; only the written `a and b`
  short-circuits. (R01.5.7, permits)

## 1.6 Statements

- `let p = e` binds immutably; `var p = e` mutably; `const N = e` is a
  compile-time constant. `let p: T = e` annotates. Several names may
  share a type: `let n, m: 1..=2e5 = read()`; `var a, b: Int = 0` fills
  each with the value. An array annotated with a single element value
  fills every slot with it, also when its size is computed at run time:
  `var c: [n + 1]Int = 0`. The initializer runs once per name, left to right,
  so the `read()` above reads two tokens. (R01.6.1)
- `let p = e else: block` binds or runs the block, which must leave
  (`return`, `break`, `continue` or a trap); a block that can fall
  through is E0112. `p` is any pattern, refutable or not: on a `?T` a
  bare name binds the payload, so `let y = x else:` and
  `let Some(y) = x else:` are the same. The bindings are in scope after
  the statement, unwrapped, at top level as in a `fn` or loop body, and
  not inside the block (E0201). Without `else`, `p` must always match:
  `let (1, b) = p` and `for (a, 2) in xs` are E0106. There is no
  `guard let` (E0503, decision 658). (R01.6.2)
- `var` inside a pattern makes that one binding mutable:
  `for (var left, v) in items:`. (R01.6.3)
- Assignment `place = e`, destructuring `(a, b) = (b, a)` (its places may be elements of one
  array: `(p[l], p[r]) = (p[r], p[l])` swaps, since the right side is
  built first), compound
  assignment `x op= e` for every binary operator and for `min=` /
  `max=`. `p op= e` evaluates the place `p`, keys included, once, on an
  array and on a type with a `set` method alike: `have[a[i]] += 1`.
  Compound assignment is a statement, except that `min=` and
  `max=` used as a condition are `true` when the target strictly
  improved, including from `None` (decision 129). A `None` target takes
  the value, so `var best: ?Int = None` then `best min= c` is a running
  minimum with no sentinel:
  `if dist[v] min= dist[u] + w: parent[v] = u`. (R01.6.4)
- `return e` exists for early exits; a block's value is its last
  expression. At top level `return` ends the program (or the test case
  under `@!multitest`). (R01.6.5)
- `assert cond` and `assert cond, "message {x}"`: checked builds only,
  unless opted in for release (chapter 9). (R01.6.6)
- `todo` is an expression of any type that traps when run; library
  stubs use it as a body. (R01.6.7)
- Working out a `const` takes at most 10000000 steps, each fn entered
  and each jump back to a loop's start being one, the same on every
  machine; past that it is E0211, and `let` computes the value at run
  time instead. (R01.6.8)

## 1.7 Control flow

<!-- given:
  domain V = 0..4
  domain Row = 0..3
  domain Col = 0..3
  let (c, d) = (true, false)
  let (a, b, e) = (1, 2, 3)
  let (i, k) = (1, 1)
  let m = HashMap<Int, Int>()
  var q = [1, 2].to_list()
  var h = Heap<(Int, V)>()
  fn ok(i: V, j: V) -> Bool = i < j
  let g = [Row, Col].filled('.')
  enum Ev:
      Add(l: V, r: V)
      Ask(i: V)
  let op: Ev = Ask(V.first!)
  var st = [V].filled(0)
  enum Dir = L | R | U | D
  let dir = Dir.L -->
```cp
if c: a elif d: b else: e         // inline form is an expression
(if c: a else: b) >> i            // it binds loosest: `else:` takes the rest unless parenthesized
if let v = m.get(k), v > 0: todo  // header binders, comma conditions
while let x = q.pop(): todo
while let (d, u) = h.pop(): todo  // any pattern binds, tuples included
for v in V: todo
for i in V, j in V.after(i) if ok(i, j): todo  // clauses nest; `if` filters each element as it comes, after earlier bodies ran
'outer: for r in Row:
    for c in Col:
        if g[r, c] == '#': break 'outer
else:
    print("none")  // loop else: runs when no break
match op:
    Add(l, r) => st[l] += 1
    Ask(i) =>
        print(st[i])
match dir: L => -1, R => 1, U => 0, D => 0  // one-line match
```

- `if let` / `while let` bind in headers; `x is pat` (with `and cond`) is
  the value-position form. `if x is p:` in a header gets a lint with a
  fix to the `let` form (decision 111). An `else:` runs when any binder
  fails to match or any comma condition is false. Each binder repeats `let`:
  `if let a = x, let b = y:`. With an `else:`, the inline `if let` is an
  expression like the inline `if`: `if let k = m.get(x): k else: 0`. A
  binder's pattern is against the optional's value, `_` included: `if let _
  = x:` runs only when `x` is present (decision 739). (R01.7.1)
- `for` and `while` (there is no `loop`: `while true:` with a `break` is
  the loop that exits in the middle) take an `else:` that runs when the loop ended
  without `break`; a labelled break from an inner loop skips the inner
  `else` (decision 125). Labels are `'name:` before the loop. (R01.7.2)
- `match` is exhaustive over enums, literal unions, `Bool` and `?T`.
  Arms may have guards `pat if cond =>`; a guarded arm never counts
  toward exhaustiveness. An arm after an unguarded arm that matches every
  value (`_`, a lowercase binding) never runs and is an error, so a
  miscased variant (`less =>` for `Less`) cannot swallow the arms after it.
  There are no custom patterns:
  a view is a method returning an enum (decision 132). An arm names a
  variant bare (`Enter(v, p) =>`) since the matched enum is known, std
  enums included; `()` is the arm that does nothing. (R01.7.3)
- Loops over library generators support `break`, `continue`, `return`,
  labels and `else` exactly like built-in loops (decision 126). (R01.7.4)
- `@!multitest` on its own line is the multitest divider: code above it
  runs once, code below runs per test case (decision 20; chapter 10). (R01.7.5)
- `return`, `break` and `continue` leave from a statement, or from an arm
  of the `if`, `match` or block that is a statement's whole value: of a
  `let`, an assignment, a `return` or an expression statement, at any depth
  inside the arm (`let v = if xs.len == 0: return 0 else: xs[0]`). Inside
  an argument, an operand or a condition the expression around it is half
  worked out, so a leave there is E0410: give the `if` its own `let`. A
  lambda's or `fn`'s body is a whole value of its own. (R01.7.6)

## 1.8 Expressions

- **Lambdas** `x => e`, `(a, b) => e`, `(d: Int, l: Low) => e`, `_ => e`,
  `(mut d, e) => d.unite(e.0, e.1)` (a `mut` parameter, as in `fn`),
  and block lambdas: a line ending in `=>` opens an indented body whose
  value is its last expression. A lambda body may be an assignment,
  and then returns nothing. A `let`-bound lambda may call itself
  (decision 127). Given one tuple argument, `(a, b) => e` takes its
  fields: `xs.adjacent.count((x, y) => x == y)`. (R01.8.1)
- **Comprehensions** `[f(x) for x in xs if p(x)]` build a `List`, or an
  array when the expected type is `[D]T`. Several `for` clauses nest like
  a loop header's (`[(i, j) for i in V, j in V.after(i)]`), and the
  element may be an `if` expression (`[if c: x else: y for i in 0..k]`).
  Its `if` takes what an `if` header takes, `let` binders and commas
  included: `[y for x in xs if let y = x, y > 1]`.
  **Tables** `[D] i => e` build
  `[D]T` eagerly; `[(A, B)] (a, b) => e` and `[A, B]` are the same 2-D
  table. (R01.8.2)
- **Record update** `e with f: v, g: w` and `(..e, f: v)` copy `e` with
  some fields replaced (decision 134, row types in chapter 8). (R01.8.3)
- **Ranges** `a..b`, `a..=b`, `a..`, `..b`, `..=b`, `..` (the full range
  wherever a range is taken), steps `a..b by k`. On any other walk, `w by k`
  calls `w`'s `@operator("by")` trait fn, so `V by 2` and `(0..10).rev by 3`
  step a domain and a reversed walk. A stepped range is a value like any range: it walks
  both ways (`(1..=n by 2).rev` starts from the last value it reaches) and
  its `len`, `first` and `last` are \(O(1)\). An open range's end is an
  `Int` or a domain value: `lo..` runs to `Int.MAX`, excluded as in
  `lo..hi`, or the end of `lo`'s domain, and its `len` traps only when it
  passes `Int.MAX`; `..hi` starts at the domain's first value, or at the
  receiver's first position where positions are wanted (`xs[..k]`), so `1.0..`
  or `..'z'` is E0302, and so is `for i in ..n` over plain `Int`, which has
  no first value: write `0..n`. Where a value query wants `Bounds<K>`
  (`SortedBag`, `SortedSet` and `SortedMap` `.range`, `count_in`), a literal
  builds that instead: its ends are `K`s of any `Ord` type, each one left out
  stays open with nothing filled in, so `b.range(..5)` is every key below 5,
  negatives included, and the ends are lent, not copied (decision 812). A range of `I128` or of `U64` values has both ends
  written; its end is held wider than its values, so `U64(0)..=U64(-1)`
  ends one past `U64`'s greatest value and its `len` traps only when it
  passes `Int.MAX`. (R01.8.4)
- **Indexing** `a[i]`, `g[r, c]` (never `g[r][c]`); `a[i]` on `[I, J]T`
  is the row place. A table whose cells are arrays takes the cell's index
  in the same brackets: `dp[r, c, k]` on `[R, C][K]T`. `a[l..r]` is a slice view keeping the source keys.
  A slice is contiguous, so its range takes no step: `a[l..r by k]` is
  E0309, with the walk `a[i] for i in l..r by k` as the fix. (R01.8.5)
- **Optional chaining**: `x?.f`, `f(x?)` propagate `None`; `x ?? y`
  falls back lazily; `x!` unwraps or traps with the source location. (R01.8.6)
- Members without parentheses are \(O(1)\) (`xs.len`, `t.parent[v]`);
  anything that does work has parentheses (`g.transpose()`), decision 140. (R01.8.7)
- A list literal and a comprehension are sugar for the trait std marks
  `@literal("[]")` (`ListLiteral<T>`): `[a, b]` is its first fn,
  `with_room(2)`, then its second, `push`, of each element in order. The
  value is of the type expected when that type implements the trait, and
  else a `List`, so a program's own type gets the literal by implementing
  it. `var a: [D]T = x` is the first fn of the `@literal("[;]")` trait
  (`Filled<T>`), `Array`'s impl filling every cell with `x`. (R01.8.8)

## 1.9 Items

<!-- given:
  let n = 5
  const P = 998244353
  struct Mat: v: Int
  struct MatMul
  impl Op<Mat> for MatMul:
      fn op(self, a: Mat, b: Mat) -> Mat = Mat(v: a.v * b.v) -->
```cp
use std.segtree.{SegTree}  // imports; prelude is implicit
pub fn f<D, T: Ord, K>(xs: [D]T, by: T -> K = x => x) -> ?D = todo
domain V = 1..=n                 // a fresh index type
struct Edge: u: V, v: V, w: Int  // one-line struct
struct Tally:
    var top = 0  // var fields may change
    var total: Int = 0
    name: Str = ""  // a fixed field
    fn add(mut self, x: Int):
        self.top max= x
        self.total += x
enum Dir = L | R | U | D
enum Ev:
    Add(v: V)
    Ask(l: V, r: V)
trait Unit<T>(Op<T>):
    @get fn id(self) -> T
    law left_id(x: T) = self.op(self.id, x) == x
impl Unit<Mat> for MatMul:
    @get fn id(self) -> Mat = Mat(v: 1)
type Grid = [V, V]Char
@memo(array) fn ways(i: V.cuts) -> Mod<P>: todo
mod geometry:  // inline module
    fn area() -> Int = 0
extern fn ask(i: Int) -> Int  // provided by the judge
```

Decorators are `@name` or `@name(args)` on the next item; the set is
closed and listed in §6.4, plus `@!multitest` as the one file directive. Types, domains and structs may be declared inside a
function body and use its runtime domains (decision 136); the per-test
region below `@!multitest` is such a body. (R01.9.1)

## 1.10 Grammar

EBNF over the token stream. `NL` ends a logical line; `INDENT` and
`DEDENT` come from layout. `block := ':' (simple_stmts NL | NL INDENT
stmt+ DEDENT)`. On one line, `if c: s1 else: s2` (and `elif`) with simple
statements is an `if_stmt`: the `NL` before `else` is optional when the
whole statement fits on one line. A further condition is `elif c:`; `else if` is E0503, whose fix writes `elif`. (R01.10.4) In a type position, `[D]` is followed by
a type, so `[V]-1e9..=1e9` is a range type whose ends may be signed.

```ebnf
file        := (directive | item)*
directive   := '@!' NAME call_args? NL
item        := decorator* (fn_decl | struct_decl | enum_decl | trait_decl
             | impl_decl | type_decl | domain_decl | mod_decl | extern_decl
             | use_decl) | stmt
decorator   := '@' path call_args? NL?
use_decl    := 'pub'? 'use' path ('.' '{' NAME (',' NAME)* ','? '}')? NL

fn_decl     := 'pub'? 'fn' fn_name generics? '(' params? ')' ret? where?
               (block | '=' expr NL)
fn_name     := NAME | '(' param ')' BINOP '(' param ')'     // operator fns
ret         := '->' 'yields'? ('lends' lend_src? 'mut'?)? type   // fn types too; `yields lends mut` is rejected (R05.9.2)
lend_src    := '(' NAME (',' NAME)* ')'
params      := param (',' param)* (';' param (',' param)*)? ','?
param       := ('mut' | 'var')? (WORD NAME | pattern | 'self') (':' type)? ('=' expr)?
               // `while ok: K -> Bool`: the caller writes `while:`, the body `ok`;
               // the outer label may be a reserved word; `mut` and `var`: R05.2.3
             | '..' NAME ':' TYPE_NAME                      // variadic tuple
generics    := '<' gparam (',' gparam)* ','? '>'
gparam      := 'domain'? TYPE_NAME (':' bound)? ('=' type)?
             | 'const' NAME ':' type
bound       := type ('+' type)*
where       := 'where' TYPE_NAME ':' bound (',' TYPE_NAME ':' bound)*

struct_decl := 'pub'? 'struct' TYPE_NAME generics? (':' fields NL
             | ':' NL INDENT (field NL | fn_decl | const_member | domain_decl
               | law)+ DEDENT | NL)  // bodyless: opaque; members: R04, R08.3, R12
fields      := field (',' field)*
field       := 'pub'? 'var'? NAME ':' type ('=' expr)?   // `pub`: R11.1.4
enum_decl   := 'pub'? 'enum' TYPE_NAME generics? ('=' NAME ('|' NAME)* NL
             | ':' NL INDENT (variant NL | fn_decl)+ DEDENT)
variant     := decorator* NAME ('(' fields ')')?
trait_decl  := 'pub'? 'trait' TYPE_NAME generics? ('(' bound ')')? ':'
               NL INDENT trait_item+ DEDENT
trait_item  := 'type' TYPE_NAME (':' bound)? NL | field NL | fn_sig NL
             | fn_decl | law
law         := 'law' NAME '(' params? ')' '=' expr NL
impl_decl   := 'impl' generics? bound ('for' type)? where? (':' NL INDENT
               (fn_decl | 'type' TYPE_NAME '=' type NL | law | const_member
               | 'let' NAME '=' expr NL)+ DEDENT | NL)
const_member := 'pub'? 'const' NAME (':' type)? '=' expr NL   // R12, 12:238
type_decl   := 'pub'? 'type' TYPE_NAME generics? '=' type NL
domain_decl := 'domain' TYPE_NAME '=' expr NL
             | 'let' '(' 'domain' TYPE_NAME (',' pattern)* ')' '=' expr NL
mod_decl    := 'pub'? 'mod' NAME ':' NL INDENT item+ DEDENT
extern_decl := 'extern' 'fn' NAME '(' params? ')' ret? NL

stmt        := simple_stmts NL | compound
simple_stmts:= simple (';' simple)*
simple      := let | assign | expr | 'return' expr? | 'break' LABEL?
             | 'continue' LABEL? | 'assert' expr (',' expr)?
             | 'lend' 'mut'? place               // a `lends` body's place (R05.6.3)
             | 'yield' 'from'? expr?             // `yield from e` delegates (R06.3.6)
let         := ('let' | 'var' | 'const') pattern (',' NAME)* (':' type)?
               '=' expr ('else' block)?
assign      := place ('=' | ASSIGN_OP | NAME '=') expr     // `x min= y`, `x f= y`
compound    := if_stmt | for_stmt | while_stmt | match_stmt | with_stmt
             | unchecked | repeat_stmt | decorator* fn_decl
if_stmt     := 'if' cond block ('elif' cond block)* ('else' block)?
cond        := 'let' pattern '=' expr (',' cond)* | expr (',' cond)*
             | place ('min=' | 'max=') expr      // true when improved (R01.6.4)
             | NAME ':' bound                    // `if M: Selective<T>:` (R08, decision 602)
for_stmt    := (LABEL ':')? 'for' clause (',' clause)* block ('else' block)?
clause      := pattern 'in' expr ('if' cond)?   // `, p in e` after a filter is the next clause (decision 659)
while_stmt  := (LABEL ':')? 'while' cond block ('else' block)?
match_stmt  := 'match' expr ':' (arm (',' arm)* NL | NL INDENT (arm NL)+ DEDENT)
arm         := pattern ('if' expr)? '=>' (expr | assign | NL INDENT stmt+ DEDENT)
with_stmt   := 'with' call (',' call)* block
unchecked   := 'unchecked' block
repeat_stmt := 'repeat' expr block                  // `repeat k:` runs the block k times

pattern     := '_' | 'var'? NAME | literal | range_pat
             | '(' pattern (',' pattern)* ','? ')'
             | '(' NAME ':' pattern? (',' NAME ':' pattern?)* (',' '..')? ')'   // `(w:)` binds w
             | path ('(' pattern (',' pattern)* ')')?       // variants, V(j)
             | pattern '|' pattern
range_pat   := literal ('..' | '..=') literal
type        := '?' 'mut'? type | '[' dims ']' type | '(' type (',' type)* ','? ')'
             | '(' ('domain' TYPE_NAME ',')? NAME ':' type (',' NAME ':' type)* (',' '..' TYPE_NAME
               ('without' '(' NAME (',' NAME)* ')')?)? ')'     // records, rows
             | path generic_args? | range_type | lit_type ('|' lit_type)*
             | '(' (type (',' type)*)? ')' ret                // fn types
             | type 'of' STRING
dims        := type (',' type)* | '(' type (',' type)* ')' | expr
range_type  := expr? ('..' | '..=') expr?
lit_type    := INT | STRING | CHAR                 // `Bool` and `?T` are already types

expr        := lambda | if_expr | match_expr | binary
lambda      := lparams '=>' (expr | assign | NL INDENT stmt+ DEDENT)   // the last stmt may be the value
lparams     := NAME | '_' | '(' (param (',' param)*)? ')' ('->' type)?
if_expr     := 'if' cond ':' value ('elif' cond ':' value)* 'else' ':' value
value       := expr | NL INDENT stmt+ DEDENT   // as an arm's body (4.5)
match_expr  := 'match' expr ':' NL INDENT (pattern ('if' expr)? '=>' expr NL)+ DEDENT
               // a match used as a value: every arm gives one, of one type (R01.10.3)
binary      := the operators of 1.5 over unary; `not` is the prefix
               operator at level 12, so `not a == b` is `not (a == b)`
unary       := ('-' | '+' | '~') unary | power
power       := postfix ('**' unary)?
postfix     := primary ('.' NAME | '.' INT | call_args | '[' args ']'
             | '!' | '?' | 'is' pattern | 'with' NAME ':' expr (',' NAME ':' expr)*)*
generic_args := '<' targ (',' targ)* '>'
targ        := type | expr        // a static Int: `Mod<1e9 + 7>`, `Mod<P>` with `const P`
call_args   := '(' (arg (',' arg)* ','?)? ')'
arg         := expr | NAME ':' expr | 'mut' place
             | expr 'for' clause (',' clause)*      // generator: `sum(f(x) for x in xs)`
primary     := literal | NAME | path generic_args? | '(' expr ')' | tuple
             | record | list | map | comprehension | table | '{' block_expr '}'
             | 'todo' | BINOP                                 // `+` as an op value
record      := '(' rfield (',' rfield)* ','? ')'
rfield      := NAME ':' expr? | '..' expr ('without' '(' NAME (',' NAME)* ')')?
             // `(x: 1, y:)`, `(..a, to: u)`, `(to: e.v, ..e without (u, v))` (R12.11.4)
```

Call arguments: positional first, named after in any order, each
parameter at most once; parameters after `;` are named-only. A generator
argument (`expr for clause`) is a lazy sequence, the free fold form of
decision 53: `sum(f(x) for x in xs)`, `count(c == x for c in cs)`,
`max(g[.., c].count('#') for c in Col)!`; each is the method fold of the
same sequence. A generator argument is keyed by what its `for`s bind (`v`,
or over several `for`s or a pattern the tuple of the names bound, in
order), so `max(f(v) for v in V)` answers an entry (R07.9.8) and
`max(g[i, j] for i in R, j in C)!.key` is an `(R, C)` (decision 749). A generator is only ever a call
argument: `(f(x) for x in xs).max()` is E0103, with `max(f(x) for x in xs)`
as the fix. A trait's method with `self` marked `@free_form` has the plain
spelling too: `f(x, ..)` is `x.f(..)`, found by method lookup on `x`
(R08.1.4), so a type's own override is the call and a generator `x` is the
sequence. The name `f` is in scope wherever the trait is, by `use` or the
prelude (R11.2.3), at the trait's level: a trait the module declares gives
a name no import hides, an imported trait an imported name, a prelude trait
a prelude name. A `use m.{f}` slice names it as one of `m`'s names when a
`pub` trait of `m` declares the method, an imported name like any other,
so code that imports a fold by name keeps it after the fold moves into its
trait. At that level a fn of the name the module declares wins,
while an explicit import of the name, or another trait's `@free_form`
method of it, makes `f` ambiguous (E0701). `@free_form` on
anything else is E0505. A `mut`
parameter is marked `mut` at the call too (`link(mut d, a, b)`), except
for the receiver of a method call. (R01.10.1)

A program the grammar does not derive is a syntax error, E0103: `var x: Int`
with no `= expr`, a `lends` result type with no `->` before it, and `enum Dir: N, E`
(write `enum Dir = N | E`, or one variant per line). (R01.10.2)

## 1.11 Rejected spellings

Each of these gets an error with a machine-applicable fix: (R01.11.1)

| Written | Write instead | Decision |
|---|---|---|
| `#` comment | `//` | 10.1 |
| `xs ++ ys` | `xs + ys` | 98 |
| `for x in xs where p` | `for x in xs if p` | 70, 93 |
| `x.pow(k)`, `x ^ k` meaning power | `x ** k` | 70 |
| `xs.len()` on a getter | `xs.len` | 93 |
| `if x is p:` header | `if let p = x:` | 111 |
| `{k: v}` map literal | `[k: v]` | 135 |
| `[x; n]` | `[x] * n` or a typed `[n]T` | 135 |
| `(let a = ...; e)` | a block lambda or `{ let a = ...; e }` | 135 |
| `fn f() -> T =` then an indented block | `fn f() -> T:` | 136 |
| `--- multitest ---` | `@!multitest` | 93 |
| `loop:` | `while true:` | 4.1 |
| `defer` and other v2.1 words | as the error says | 19 |
