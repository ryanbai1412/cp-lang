//! `Raw<T>`: a run of cells with no length or bounds, what `List`, `Str` and `Array` store
//! their values in. Each fn is one machine operation; the checked types build on them.
//!
//! start: `raw_new`, `raw_get`, `raw_set`, `raw_take`
//! example: `use std.raw.{raw_new, raw_get, raw_set}; var r = raw_new(3, 0); raw_set(mut r, 1, 5); raw_get(r, 1) == 5`

/// No cells.
///
/// cost: constant time
/// example: `var r = raw_empty<Int>(); r = raw_new(1, 7); raw_get(r, 0) == 7`
pub fn raw_empty<T>() -> Raw<T> = @intrinsic("raw_empty")
/// `n` cells, each a copy of `fill`.
///
/// cost: one allocation and `n` initialized cells
/// example: `let r = raw_new(2, 4); raw_get(r, 1) == 4`
pub fn raw_new<T>(n: Int, fill: T) -> Raw<T> = @intrinsic("raw_new")
/// The value in cell `i`, unchecked: `i` is below the run's length and the cell is set.
///
/// cost: one cell access
/// example: `let r = raw_new(1, 8); raw_get(r, 0) == 8`
pub fn raw_get<T>(r: Raw<T>, i: Int) -> T = @intrinsic("raw_get")
/// Puts `x` in cell `i`.
///
/// cost: one cell write plus release of the previous value
/// example: `var r = raw_new(2, 0); raw_set(mut r, 0, 7); raw_get(r, 0) == 7`
pub fn raw_set<T>(mut r: Raw<T>, i: Int, x: T) = @intrinsic("raw_set")
/// Moves cell `i` out of `r`, leaving it unset until `raw_set` fills it.
///
/// cost: one move
/// example: `var r = raw_new(1, 3); let x = raw_take(mut r, 0); raw_set(mut r, 0, 4); x + raw_get(r, 0) == 7`
pub fn raw_take<T>(mut r: Raw<T>, i: Int) -> T = @intrinsic("move_out")
/// Storage of `n` unset cells; each is filled by `raw_set` before it is read.
///
/// cost: one allocation for `n` cells
/// example: `var r = raw_cap<Int>(1); raw_set(mut r, 0, 6); raw_get(r, 0) == 6`
pub fn raw_cap<T>(n: Int) -> Raw<T> = @intrinsic("unset_cells")
/// Traps R0101 unless `ok`: a read at a key the sequence doesn't have (R07.2.17).
///
/// cost: constant time
/// example: `let i = 1; check_key(0 <= i and i < 2); [3, 5][i] == 5`
pub fn check_key(ok: Bool) = @intrinsic("key_check")
/// Traps unless `ok`: a range that is not inside the sequence it slices.
///
/// cost: constant time
/// example: `let n = 3; check_range(2 <= n); (0..n).len == 3`
pub fn check_range(ok: Bool) = @intrinsic("range_check")

/// `todo`: a stub's body, of any type, that traps R0402 where it is reached (R01.6.7). Read as
/// a value it is that trap, so its own body is the trap too.
///
/// cost: traps immediately when reached
/// example: `fn score(x: Int) -> Int = if x == 0: 0 else: todo; score(0) == 0`
@role(todo)
pub fn todo() = todo

/// `for f in fields(x)` and `P(e for f in fields(..))`: a walk of a value's fields, unrolled
/// into one copy of its body per field (R08.2.12). Called anywhere else it is the pack of its
/// arguments.
///
/// cost: one unrolled iteration per field
/// example: `var n = 0; for x in fields((2, 3)): n += x; n == 5`
@role(fields)
pub fn fields<Ts>(..xs: Ts) -> lends(xs) Ts = xs
