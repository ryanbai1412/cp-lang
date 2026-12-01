# Ownership v2: prior art (stage 4)

From each language's public docs and evolution proposals as I know them; items marked (verify)
need a source check before the design cites them.

| Concern | Rust | Swift | Mojo | Hylo |
|---|---|---|---|---|
| Param modes | `T`, `&T`, `&mut T` are types | `borrowing`, `inout`, `consuming` (SE-0377) | `read` (default), `mut`, `var`/`owned`, `out` | `let`, `inout`, `sink`, `set` |
| Ending a value | move by default for non-`Copy` | `consume x` (SE-0366) | `x^` transfer | implicit last use, `sink` |
| Results | owned, or `&T` with lifetime (elision ties it to `self`) | owned; `_read`/`_modify` coroutine accessors yield places (SE-0474 `yielding borrow/mutate`, verify) | owned, or `ref [origin]` | always owned; places only via `subscript` projections (yield, second class) |
| Iteration | `IntoIterator` for `T`, `&T`, `&mut T`: `for x in v` consumes, `&v` borrows | borrowing iteration for noncopyable is newer (verify) | refs from iterators (verify) | collections project elements (verify) |
| Closures | `Fn`/`FnMut`/`FnOnce` by what the body does; `move` captures | non-escaping by default may capture `inout`; `@escaping` copies | captures by origin (verify) | captures by convention, `sink` closures (verify) |
| Copy | `Copy` (bitwise, implicit) vs `Clone` (explicit) | implicitly copyable unless `~Copyable` (SE-0390/0427) | `ImplicitlyCopyable` vs `Copyable` (verify) | `Copyable`, explicit `.copy()` |
| Operators | `Add::add(self, rhs)` consumes; impls for `&T` avoid it | `static func +(lhs, rhs)` borrow by default | dunder methods with modes | `infix` with conventions |

## What each gets right, and what it costs

- Rust: item mode is part of the item type (`Vec<&T>` vs `Vec<T>`), so generic code is
  mode-polymorphic for free and `collect` never copies. Cost: references and lifetimes are user
  types; contest code fights the checker. Consuming `Add` forces `&a + &b` impl pairs.
- Swift: the three param modes are exactly the three things a body needs; non-escaping closures
  borrowing `inout` state give "captures borrowed per call" without lifetimes. Cost: copies are
  implicit for copyable types (fails our O3).
- Mojo: Python-shaped syntax for the same three modes plus `^` to end a value; origins on `ref`
  results name what a result borrows. Cost: origins are a second type language.
- Hylo: no references at all; second-class projections yield places for the caller's use only.
  Cost: projections can't be stored, so views and adapters are awkward; generators yielding
  lent items need the same machinery.

## Takeaways for the blind design (compared after, not copied)

1. Three param modes are settled practice (read, write, take); names differ only.
2. Lent results must name their source (Rust elision, Mojo origins); "owned unless declared"
   plus a source list is the lightest form that still names it.
3. Mode-polymorphic generics need the mode inside the type argument (Rust); a second-class mark
   on type arguments gives that without user-visible reference types.
4. Closure kind should follow captures (Rust's traits, Swift's escaping), never be one fixed kind.
5. Operators read their operands (Swift); consuming is for named `into`/`drain` operations.
