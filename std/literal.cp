//! The traits a literal is sugar for: `[a, b]` and `[f(x) for x in s]` build through the
//! `@literal("[]")` trait, and `var a: [D]T = x` fills through `@literal("[;]")` (R01.8.8). Core
//! re-exports both, so a program's own type gets the literals by implementing them.
//!
//! start: `ListLiteral`, `Filled`, `ListLiteral.with_room`
//! example: `let xs: List<Int> = [1, 2]; xs.len == 2`

/// What `[a, b]` builds when its type is `Self`: `with_room(2)`, then a `push` of each (R01.8.8).
///
/// example: `let a: List<Int> = [3, 2, 1]; a.first == Some(3)`
@literal("[]")
pub trait ListLiteral<T>:
    /// An empty value with room for `n` elements, before the literal's pushes.
    ///
    /// cost: one reservation for `n` elements
    /// example: `let a: List<Int> = List<Int>.with_room(4); a.len == 0`
    fn with_room(n: Int) -> Self
    /// Append the next element of the literal.
    ///
    /// cost: one insertion, amortized constant time for a list
    /// example: `var a: List<Int> = []; a.push(5); a == [5]`
    @aka(push_back)
    fn push(mut self, var x: T)

/// What `var a: [D]T = x` builds when its type is `Self`: every cell `x` (R01.8.8).
///
/// example: `domain V = 0..3; let a: [V]Int = 7; a.sum() == 21`
@literal("[;]")
pub trait Filled<T>:
    /// Build a value with `x` in every cell.
    ///
    /// cost: one copy per cell for an array
    /// example: `domain V = 0..3; [V].filled(4).sum() == 12`
    fn filled(x: T) -> Self
