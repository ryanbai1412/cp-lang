//! `Clone`: the explicit deep copy (R05.2.2), and the impls of the types that copy by value.
//! Core re-exports it, so no module imports it.
//!
//! start: `Clone`, `Clone.clone`, `Copy`
//! example: `let xs = [1, 2]; var ys = xs.clone(); ys.push(3); xs.len == 2`

/// `x.clone()`: the explicit deep copy, O(size) (R05.2.2). Tuples, records and structs whose
/// fields all have it get it field by field unless they write their own (R08.1.6).
///
/// example: `fn duplicate<T: Clone>(x: T) -> T = x.clone(); duplicate([2, 4]) == [2, 4]`
@derive
@role(clone)
pub trait Clone:
    /// A deep copy of `self`: changing one never changes the other.
    ///
    /// cost: linear in the size of the copied value
    /// example: `let a = [1, 2]; var b = a.clone(); b[0] = 3; a[0] == 1`
    fn clone(self) -> Self

/// `T: Copy`: a value of `T` copies where it is used and never moves, so a generic body may
/// use it again after binding or reading it. It holds for exactly the plain types (R1),
/// decided by shape; no impl of it is written (R05.2.4).
///
/// example: `fn twice<T: Copy>(x: T) -> (T, T) = (x, x); twice(3) == (3, 3)`
@role(plain)
pub trait Copy

impl Clone for Int:
    fn clone(a) = a
impl Clone for Char:
    fn clone(a) = a
impl Clone for U64:
    fn clone(a) = a
impl Clone for I128:
    fn clone(a) = a
impl Clone for F64:
    fn clone(a) = a
impl Clone for Bool:
    fn clone(a) = a
impl<D: Domain> Clone for D:
    fn clone(a) = a
impl Clone for ():
    fn clone(a) = a
