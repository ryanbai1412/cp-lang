//! The traits that give `==`, `<`, `+`, `-`, `*`, `/`, `%`, `-a`, `^`, `|`, `&`, `in` and `by` their
//! meaning (R08.1.5), `T.zero` and `T.one`, and the numbers' own impls of them. Core re-exports
//! them, so no module imports them.
//!
//! start: `Eq`, `Ord`, `Add`, `Zero`, `min`
//! example: `3 + 4 == 7 and Int.zero == 0 and 2 < 3`
use std.algebra.{Ordering}

/// `a == b` and `a != b` (R08.1.5). Tuples, records, structs and enums whose fields all have
/// it get it field by field unless they write their own (R08.1.6).
///
/// example: `(1, 2) != (2, 1)`
@operator("==")
pub trait Eq:
    /// Whether both values are equal.
    ///
    /// cost: \(O(1)\) for numbers, linear in the number of field comparisons for records
    /// example: `[1, 2] == [1, 2]`
    fn eq(self, other: Self) -> Bool

/// `a < b`, and from it `>`, `<=` and `>=` (R08.1.5). An impl writes `lt` or `cmp`, and the
/// other follows from it, given that `a == b` exactly when neither is less. Derived like `Eq`,
/// lexicographic in declaration order (R08.1.6).
///
/// example: `(2, 5) < (3, 1)`
@operator("<")
pub trait Ord(Eq):
    /// Whether this value comes strictly before the other.
    ///
    /// cost: \(O(1)\) for numbers, linear in the number of field comparisons for records
    /// example: `3 < 4`
    fn lt(self, other: Self) -> Bool = match self.cmp(other):
        Less => true
        _ => false
    /// Compares both values, returning `Less`, `Equal` or `Greater`.
    ///
    /// cost: \(O(1)\) for numbers, linear in the number of field comparisons for records
    /// example: `3.cmp(3) == Ordering.Equal`
    fn cmp(self, other: Self) -> Ordering =
        if self < other: Ordering.Less elif self == other: Ordering.Equal else: Ordering.Greater

/// `a + b` on a type that is not a number (R08.1.5); `-`, `*`, `/`, `%`, `**` and `-a` likewise.
///
/// example: `[1, 2] + [3] == [1, 2, 3]`
@operator("+")
pub trait Add<Rhs = Self>:
    /// The sum, with the result type of the left operand.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `2 + 3 == 5`
    fn add(self, other: Rhs) -> Self

/// Subtraction with `a - b`.
///
/// example: `7 - 9 == -2`
@operator("-")
pub trait Sub<Rhs = Self>:
    /// Subtracts the right operand from the left.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `4 - 1 == 3`
    fn sub(self, other: Rhs) -> Self

/// Multiplication with `a * b`.
///
/// example: `6 * 7 == 42`
@operator("*")
pub trait Mul<Rhs = Self>:
    /// The product in operand order.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `3 * 0 == 0`
    fn mul(self, other: Rhs) -> Self

/// Division with `a / b`.
///
/// example: `12 / 3 == 4`
@operator("/")
pub trait Div<Rhs = Self>:
    /// The quotient of the left operand by the right.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `7.0 / 2.0 == 3.5`
    fn div(self, other: Rhs) -> Self

/// Remainder with `a % b`.
///
/// example: `17 % 5 == 2`
@operator("%")
pub trait Rem<Rhs = Self>:
    /// The remainder after division by the right operand.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `12 % 3 == 0`
    fn rem(self, other: Rhs) -> Self
/// `a ** e`: `a` to the power `e`, an `Int` unless the impl says otherwise. `a.pow(e)` is not
/// its spelling: the call is told to write `a ** e` (R01.11.1).
///
/// example: `2 ** 10 == 1024`
@operator("**")
pub trait Pow<Rhs = Int>:
    /// Raises the base to the given exponent.
    ///
    /// cost: \(O(\log(e+2))\) multiplications for integer powers
    /// example: `7 ** 0 == 1`
    @aka(pow)
    fn pow(self, e: Rhs) -> Self

/// Unary minus, as in `-x`.
///
/// example: `let x = 4; -x == -4`
@operator("-")
pub trait Neg:
    /// The additive inverse.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `-(-7) == 7`
    fn neg(self) -> Self

/// Bitwise exclusive OR.
///
/// example: `(6 ^ 3) == 5`
@operator("^")
pub trait BitXor<Rhs = Self>:
    /// Sets the bits that differ between the operands.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `(7 ^ 7) == 0`
    fn bitxor(self, other: Rhs) -> Self

/// Bitwise inclusive OR.
///
/// example: `(4 | 2) == 6`
@operator("|")
pub trait BitOr<Rhs = Self>:
    /// Sets each bit present in either operand.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `(6 | 3) == 7`
    fn bitor(self, other: Rhs) -> Self

/// Bitwise intersection.
///
/// example: `(6 & 3) == 2`
@operator("&")
pub trait BitAnd<Rhs = Self>:
    /// Keeps only bits present in both operands.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `(5 & 1) == 1`
    fn bitand(self, other: Rhs) -> Self

/// `x in s`: whether `s` holds `x`, sub-linear; `x not in s` is its negation (R12.4.7). A
/// linear search on a list is `s.contains(x)`.
///
/// example: `2 in Set([1, 2])`
@operator("in")
pub trait Contains<T>:
    /// Tests membership of `x` in the receiver.
    ///
    /// cost: \(O(1)\) for a range, \(O(\log n)\) for an ordered set
    /// example: `4 not in (0..4)`
    fn contains(self, x: T) -> Bool

/// `w by k`: every `k`-th value of a walk that is not a range literal, from its first, as a walk
/// of the same type (R01.8.4); `(0..10).rev by 3` is `9, 6, 3, 0`.
///
/// example: `List((0..7) by 2) == [0, 2, 4, 6]`
@operator("by")
pub trait By<Rhs = Int>:
    /// Keeps the first element and then every `k`-th element.
    ///
    /// cost: \(O(1)\) to set a range stride
    /// example: `List((1..6) by 3) == [1, 4]`
    fn by(self, k: Rhs) -> Self

/// `xs!`: a sequence of `?T` with every element present, as a sequence of `T`; traps R0301 at
/// the first `None`. It ends a fill phase: `let depth = depth!` (R02.4.8).
///
/// example: `[Some(2), Some(4)]! == [2, 4]`
@operator("!")
pub trait Unwrap<Out>:
    /// Unwraps each element in walk order.
    ///
    /// cost: \(O(n)\) for a list or array of length \(n\)
    /// example: `[Some(7)]! == [7]`
    fn unwrap(self) -> Out

/// `and` and `or` as values, for a fold or a structure to take: `xs.fold(and)` (R06.4.12).
/// Both operands are evaluated; written `a and b` and `a or b` short-circuit (R03.4).
///
/// cost: \(O(1)\) per pair
/// example: `[true, false].fold(and) == false`
@operator("and")
pub fn logical_and(a: Bool, b: Bool) -> Bool = a and b

/// Boolean disjunction as a value. Both arguments are evaluated before the call.
///
/// cost: \(O(1)\) per pair
/// example: `[false, true].fold(or) == true`
@operator("or")
pub fn logical_or(a: Bool, b: Bool) -> Bool = a or b

/// The numbers' own operators, so `T: Add` holds of them.
/// `T.zero`: the identity of `T`'s `+`, where a sum starts (R08.1.5).
///
/// example: `Int.zero + 4 == 4`
pub trait Zero:
    /// The value that leaves a sum unchanged.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `F64.zero == 0.0`
    @get fn zero() -> Self
impl Zero for Int:
    @get fn zero() -> Int = 0
impl Zero for U64:
    @get fn zero() -> U64 = U64(0)
impl Zero for F64:
    @get fn zero() -> F64 = 0.0
/// `T.one`: the identity of `T`'s `*`, where a product starts.
///
/// example: `Int.one * 9 == 9`
pub trait One:
    /// The value that leaves a product unchanged.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `F64.one == 1.0`
    @get fn one() -> Self
impl One for Int:
    @get fn one() -> Int = 1
impl One for U64:
    @get fn one() -> U64 = U64(1)
impl One for F64:
    @get fn one() -> F64 = 1.0
/// `T.from_int(n)`: the `Int` `n` as a `T`, so a generic body can lift a count or a constant into
/// its number type (decision 687). It is also how an `Int` becomes a struct that implements it
/// where one is wanted, `let x: Mod<7> = 10` (R04.4.28).
///
/// example: `F64.from_int(3) == 3.0`
@role(from_int)
pub trait FromInt:
    /// Converts an integer to the target number type.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `Int.from_int(7) == 7`
    fn from_int(n: Int) -> Self
impl FromInt for Int:
    fn from_int(n: Int) -> Int = n
impl FromInt for U64:
    fn from_int(n: Int) -> U64 = U64(n)
impl FromInt for F64:
    fn from_int(n: Int) -> F64 = F64(n)
/// `T.MIN`, `T.MAX`: the least and greatest values of `T`, so `max` and `min` over it have an
/// identity (R02.2.1, decision 580).
///
/// example: `Int.MIN < Int.MAX`
pub trait Bounded:
    /// The least representable value.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `Bool.MIN == false`
    @get fn MIN() -> Self
    /// The greatest representable value.
    ///
    /// cost: \(O(1)\) for machine numbers
    /// example: `Int.MAX == 9223372036854775807`
    @get fn MAX() -> Self
/// `Int.MIN` is one above `-2^63`, which is `?Int`'s `None` (R02.1).
impl Bounded for Int:
    @get fn MIN() -> Int = -9223372036854775807
    @get fn MAX() -> Int = 9223372036854775807
impl Bounded for Char:
    @get fn MIN() -> Char = Char(0)
    @get fn MAX() -> Char = Char(127)
impl Bounded for Bool:
    @get fn MIN() -> Bool = false
    @get fn MAX() -> Bool = true

/// The largest of two or more values, the first of equal ones (R11.3.3).
/// On `?T`, `None` is the identity on either side (R02.4.6).
///
/// cost: \(O(n)\) comparisons for \(n\) arguments
/// example: `max(2, 7, 4) == 7`
pub fn max<T, Ts: Alike<T>>(a: T, b: T, ..more: Ts) -> T = more.max_with(a, b)

/// The smallest of two or more values, the first of equal ones (R11.3.3).
/// On `?T`, `None` is the identity on either side (R02.4.6).
///
/// cost: \(O(n)\) comparisons for \(n\) arguments
/// example: `min(2, 7, 4) == 2`
pub fn min<T, Ts: Alike<T>>(a: T, b: T, ..more: Ts) -> T = more.min_with(a, b)

/// A tuple whose fields are all `T`: what `max` and `min` take past their first two values,
/// for an `Ord` `T` or a `?T` of one.
///
/// example: `min(5, 4, 3, 2) == 2`
pub trait Alike<T>:
    /// The largest of `a`, `b` and the fields, the first of equal ones.
    ///
    /// cost: \(O(n+1)\) comparisons for \(n\) fields
    /// example: `(2, 7).max_with(3, 5) == 7`
    fn max_with(self, a: T, b: T) -> T
    /// The smallest of `a`, `b` and the fields, the first of equal ones.
    ///
    /// cost: \(O(n+1)\) comparisons for \(n\) fields
    /// example: `(2, 7).min_with(3, 5) == 2`
    fn min_with(self, a: T, b: T) -> T
impl<T: Ord> Alike<T> for ():
    fn max_with(self, var a: T, var b: T) -> T = if b > a: b else: a
    fn min_with(self, var a: T, var b: T) -> T = if b < a: b else: a
/// `None` is the identity on either side (R02.4.6). `?T` is not `Ord` (R02.4.5), so this never
/// meets the impl above (R08.1.2).
impl<T: Ord> Alike<?T> for ():
    fn max_with(self, var a: ?T, var b: ?T) -> ?T:
        if let Some(x) = a:
            if let Some(y) = b:
                return if y > x: Some(y) else: Some(x)
            return Some(x)
        b
    fn min_with(self, var a: ?T, var b: ?T) -> ?T:
        if let Some(x) = a:
            if let Some(y) = b:
                return if y < x: Some(y) else: Some(x)
            return Some(x)
        b
/// `()` has one value, so it equals itself and is never less: a tag nothing carries (R08.1.5).
impl Eq for ():
    fn eq(self, other: ()) -> Bool = true
impl Ord for ():
    fn lt(self, other: ()) -> Bool = false
impl Zero for I128:
    @get fn zero() -> I128 = I128(0)
impl One for I128:
    @get fn one() -> I128 = I128(1)
impl FromInt for I128:
    fn from_int(n: Int) -> I128 = I128(n)

impl Add for Int:
    fn add(self, other: Int) -> Int = self + other
impl Sub for Int:
    fn sub(self, other: Int) -> Int = self - other
impl Mul for Int:
    fn mul(self, other: Int) -> Int = self * other
impl Div for Int:
    fn div(self, other: Int) -> Int = self / other
impl Rem for Int:
    fn rem(self, other: Int) -> Int = self % other
impl Pow for Int:
    fn pow(self, e: Int) -> Int = self ** e
impl Neg for Int:
    fn neg(self) -> Int = -self
impl Add for U64:
    fn add(self, other: U64) -> U64 = self + other
impl Sub for U64:
    fn sub(self, other: U64) -> U64 = self - other
impl Mul for U64:
    fn mul(self, other: U64) -> U64 = self * other
impl Div for U64:
    fn div(self, other: U64) -> U64 = self / other
impl Rem for U64:
    fn rem(self, other: U64) -> U64 = self % other
impl Pow for U64:
    fn pow(self, e: Int) -> U64 = self ** e
impl Add for I128:
    fn add(self, other: I128) -> I128 = self + other
impl Sub for I128:
    fn sub(self, other: I128) -> I128 = self - other
impl Mul for I128:
    fn mul(self, other: I128) -> I128 = self * other
impl Div for I128:
    fn div(self, other: I128) -> I128 = self / other
impl Rem for I128:
    fn rem(self, other: I128) -> I128 = self % other
impl Pow for I128:
    fn pow(self, e: Int) -> I128 = self ** e
impl Neg for I128:
    fn neg(self) -> I128 = -self
impl Add for F64:
    fn add(self, other: F64) -> F64 = self + other
impl Sub for F64:
    fn sub(self, other: F64) -> F64 = self - other
impl Mul for F64:
    fn mul(self, other: F64) -> F64 = self * other
impl Div for F64:
    fn div(self, other: F64) -> F64 = self / other
impl Neg for F64:
    fn neg(self) -> F64 = -self
impl BitXor for Int:
    fn bitxor(self, other: Int) -> Int = self ^ other
impl BitOr for Int:
    fn bitor(self, other: Int) -> Int = self | other
impl BitAnd for Int:
    fn bitand(self, other: Int) -> Int = self & other
impl BitXor for U64:
    fn bitxor(self, other: U64) -> U64 = self ^ other
impl BitOr for U64:
    fn bitor(self, other: U64) -> U64 = self | other
impl BitAnd for U64:
    fn bitand(self, other: U64) -> U64 = self & other

/// Positions of one domain compare in its walk order (R04.2).
impl<D: Domain> Eq for D:
    fn eq(a, b) = a.ord == b.ord
impl<D: Domain + Eq> Ord for D:
    fn lt(a, b) = a.ord < b.ord

/// Numbers, characters (by code) and booleans (`false < true`) compare as the machine does.
impl Eq for Int:
    fn eq(a, b) = a == b
impl Ord for Int:
    fn lt(a, b) = a < b
impl Eq for Char:
    fn eq(a, b) = a == b
impl Ord for Char:
    fn lt(a, b) = a < b
impl Eq for U64:
    fn eq(a, b) = a == b
impl Ord for U64:
    fn lt(a, b) = a < b
impl Eq for I128:
    fn eq(a, b) = a == b
impl Ord for I128:
    fn lt(a, b) = a < b
/// `==` on `F64` is exact; `close(a, b, eps:)` is the tolerant compare (R02.1).
impl Eq for F64:
    fn eq(a, b) = a == b
impl Ord for F64:
    fn lt(a, b) = a < b
impl Eq for Bool:
    fn eq(a, b) = a == b
impl Ord for Bool:
    fn lt(a, b) = not a and b

/// A range type's ends are its first and last positions (R02.2.1).
impl Bounded for _..=_:
    @get fn MIN() -> Self = Self.nth(0)
    @get fn MAX() -> Self = Self.nth(Self.count - 1)
