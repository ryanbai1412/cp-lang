# Type inference from scratch

Ryan (2026-12-01): "we generally should be more aggressive with auto inferring types wherever
possible". This note follows the process: cases first, then requirements, today's rules, prior
art, and only then the proposal. Evidence is grep heuristics over `corpus/` (1,570 `.cp` files,
3,807 `.cpp` files of Ryan's own C++) and probes against today's checker.

## 1. Cases we want to work

Counts are files / hits in the `.cp` corpus, which spells types because the spec makes it.

| # | Case | Today | Corpus |
|---|---|---|---|
| 1 | `var q = []` then `q.push((u, 0))` | works in the checker, spec forbids | 355 / 481 write `var q: List<..> = []` |
| 2 | `var m = Map()`, `Set()`, `Heap()` filled later | works, spec forbids | 380 / 533 write the type |
| 3 | `var best = None` then `best = Some(d)` | E0806 | 75 / 104 write `?T` |
| 4 | `let n = read()` used as an `Int` | works when a later use fixes it | 663 / 933 annotate reads |
| 5 | `let f = p => p + 1`, then `f(2)` | E0806 | 48 / 54 write `(p: T) =>` |
| 6 | `fn lt(p, q) = ...` nested, untyped | unbuilt error | 9 / 17 |
| 7 | recursive lambda with no result type | annotate (R06.2.3) | — |
| 8 | `var s = 0` then `s += m` with `m: Mod<P>` | E0302 | the sum-mod idiom |
| 9 | `var t = 0` then `t += 0.5` | E0302 | Python habit |
| 10 | `fn cost(l: Int, r: Int) = pre[r] - pre[l]` (item result) | infers | 223 / 323 omit `->` |
| 11 | `let x: Int = a0`, scalars already typed | redundant | 140 / 172 |
| 12 | conflicting uses: `q.push(1)` then `q.push("a")` | error at the 2nd only | — |
| 13 | a method on a still-unknown value: `let s = read(); s.len` | E0701 ambiguity | — |
| 14 | one lambda at two types: `id(1); id("a")` | n/a | — |
| 15 | a top-level `var memo = Map()` used only inside fns | — | — |
| 16 | `var dp: [V]Int = 0`, `var a: [I]0..=n = read()` | the annotation is the information | 645 / 1,324 |

Ryan's C++ for comparison: `auto` in 3,234 of 3,807 files; `auto f = [&]` lambdas in 1,343;
`vector<..> x;` declared empty then filled in 1,769.

## 2. Requirements

1. **Item signatures stay the boundary.** A top-level fn's parameter types, struct fields and
   trait methods are written. A body never changes another item's parameter types, so items
   check independently and in parallel, incremental rechecks stay small, and ownership reads
   signatures.
2. **Inside a body, whatever the body determines is inferred**, across statements, nested
   closures and nested fns included.
3. **Predictable:** one sentence to state, no backtracking, no search; linear time.
4. **Errors are local and name both ends:** the line that fixed the type and the line that
   disagrees, with the annotation that would fix it.
5. **Annotations stay legal everywhere**, and keep their extra meaning where they have one:
   range contracts (`1..=2e5` validates a read and picks a width) and array dimensions.
6. **Readable without annotations:** the editor shows inferred types inline (LSP inlay hints).

## 3. Today

- **Spec (R02.10.1, decision 131):** siblings in one expression unify; inference never looks
  at later statements.
- **Checker:** already unifies across statements for generic calls (`[]`, `Map()`, `read()`):
  cases 1, 2 and 4 work against the spec. `None` is special-cased and fails at once. A
  lambda's parameters must be known where it is made. Item params are written (R06.1.2,
  R02.10.4); `= expr` item results infer, block items without `->` return `()`.

## 4. Prior art

- **Rust:** whole-body unification, signatures written; a method call on a still-unknown type
  is "type annotations needed". `Vec::new()` then `push` just works.
- **Swift, Kotlin, C++ `auto`:** per statement; `var a = []` is an error.
- **TypeScript:** evolving `let x = []` types, flow-based. **mypy:** partial types for
  `x = []` then `x.append(1)` in one scope.
- **OCaml, Haskell:** whole-program HM with let-polymorphism; signatures optional. The cost is
  error locality and generic local functions nobody asked for.

## 5. Proposal

**The rule:** inside a fn, a value's type comes from everything the fn does with it. Only a
method or field use needs the type already known from the code above it. Item signatures are
written.

1. **Body-wide unification** (replaces 131). Every open part of a type is a variable solved
   by every use in the fn, nested closures and nested fns included. `None`, `[]`, `Map()` and
   `read()` are ordinary open types. Cases 1–4 work.
2. **Unannotated lambda and nested-fn parameters** take fresh variables. Their body is
   checked at the first call or pass in the same fn, once the parameters are fixed. A fn that
   ends with them unfixed is E0806 at the lambda. A local fn has one type (no
   let-polymorphism); case 14 is an error saying "write a generic `fn`". Cases 5–7 work,
   recursion included, since the result is a variable too.
3. **Integer literals take the numeric type their uses fix**: `Int`, `I128`, `U64`, a range,
   `Mod<P>` or `F64`, and `Int` when nothing does. A literal is not a conversion, so R02.11.1
   still holds for values. Cases 8 and 9 work.
4. **Member uses need a known type.** `x.len`, `x.f`, `x[i]` on a type the code above hasn't
   fixed is E0806, with the annotation as the fix (case 13). This is Rust's rule, and it is
   what keeps checking linear with no backtracking.
5. **Top-level variables are typed by the file body only.** A use inside a fn never fixes a
   global's type, since fns check separately; case 15 is E0806 at the declaration.
6. **Defaults at the end of a fn:** a literal nothing fixes is `Int`, as today; an element type
   nothing fixes and nothing observes (a list only ever empty) is `Int`.
7. **Conflicts name both lines:** "`q` is `List<Int>` from line 2 (`q.push(1)`); here it gets
   `Str`" (case 12).
8. **Item results unchanged:** `= expr` items infer their result, block items write `->` or
   return `()` (case 10). The driver checks an inferring item before its callers; a cycle asks
   for `->`.
9. **Kept annotations:** range contracts, array dimensions and fills (case 16) still say
   something the code doesn't.

## 6. Edge cases

- **Order:** unification is order-free, but a member use reads the type known by the code
  above it. So moving a `push` below a `q[0].x` turns that line into an E0806 with a fix.
- **Branches:** `if c: best = Some(1)` fixes `best` for the whole fn.
- **Closures:** a typed closure's body is checked where written, so it can fix a captured
  `var`. An untyped one is checked at its first call, and uses of its captures between the
  two may need the type sooner.
- **Multitest:** the case body is a fn; same rules.
- **Generators and `yields`:** item types come from the generator's signature; unchanged.
- **Ranges:** `let` keeps its computed range and an unannotated `var` widens to `Int`
  (R02.10.2). A literal fixed to a range type by its uses gets that range's checks.
- **Speed:** union-find over one body; a deferred lambda body is checked once.

## 7. Decisions

- **Ryan:**
  - 1–2: body-wide inference and untyped local-fn params, monomorphic;
  - 3: literals that become `F64` and `Mod` by use.
- **Mine:** 4–9 follow from requirements 1–5.
