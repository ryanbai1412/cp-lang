//! `?T`, the struct `Optional<T>`: a `T` or `None` (R02.4). Core re-exports it and `Some`, so
//! no module imports them.
//!
//! start: `Optional`, `Some`, `Optional.map`
//! example: `let a: ?Int = Some(3); a == Some(3)`

/// `?T`: a `T`, or `None` (R02.4). `val` is read only when `some`.
///
/// example: `let x: ?Int = None; (x ?? 4) == 4`
@role(option)
pub struct Optional<T>:
    pub some: Bool
    val: T

    /// `f` of the value, kept `?`: `None` stays `None` (R02.4.1). A member, so it is found before
    /// `Seq`'s `map` (R08.1.4).
    ///
    /// cost: one call of `f` when present
    /// empty: `let a: ?Int = None; a.map(x => x + 1) == None`
    /// traps: never
    /// example: `Some(3).map(x => x * 2) == Some(6)`
    pub fn map<U>(self, f: T -> U) -> ?U = if some: Some(f(val)) else: None

    /// The value, moved out, with `None` left in its place (R05.2).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var a: ?Int = Some(3); let b = a.take(); a == None and b == Some(3)`
    pub fn take(mut self) -> ?T:
        var out: ?T = None
        swap(mut out, mut self)
        out

/// `Some(v)`: `v`, present (R01.5.6); `Some(p)` matches it (R01.7.1).
///
/// cost: constant time, moving the payload
/// example: `let x: ?Int = Some(7); x! == 7`
@pattern
pub fn Some<T>(var v: T) -> ?T = v

/// Both empty, or both holding equal values; `?T` is not `Ord` (R02.4.5).
impl<T: Eq> Eq for Optional<T>:
    fn eq(a, b) = if not a.some: not b.some elif not b.some: false else: a.val == b.val

impl<T: Clone> Clone for Optional<T>:
    fn clone(a) = if a.some: Optional(true, a.val.clone()) else: None

/// Arithmetic and bitwise operators lift: `?Int + Int` is `?Int`, `None` if either side is. A
/// `T` on the left of a `?T` lifts into one first; ordering does not lift (R02.4.4, R02.4.5).
impl<T: Add> Add for ?T:
    fn add(a, b) = if a.some and b.some: Some(a.val + b.val) else: None
impl<T: Add> Add<T> for ?T:
    fn add(a, b) = if a.some: Some(a.val + b) else: None
impl<T: Sub> Sub for ?T:
    fn sub(a, b) = if a.some and b.some: Some(a.val - b.val) else: None
impl<T: Sub> Sub<T> for ?T:
    fn sub(a, b) = if a.some: Some(a.val - b) else: None
impl<T: Mul> Mul for ?T:
    fn mul(a, b) = if a.some and b.some: Some(a.val * b.val) else: None
impl<T: Mul> Mul<T> for ?T:
    fn mul(a, b) = if a.some: Some(a.val * b) else: None
impl<T: Div> Div for ?T:
    fn div(a, b) = if a.some and b.some: Some(a.val / b.val) else: None
impl<T: Div> Div<T> for ?T:
    fn div(a, b) = if a.some: Some(a.val / b) else: None
impl<T: Rem> Rem for ?T:
    fn rem(a, b) = if a.some and b.some: Some(a.val % b.val) else: None
impl<T: Rem> Rem<T> for ?T:
    fn rem(a, b) = if a.some: Some(a.val % b) else: None
impl<T: BitAnd> BitAnd for ?T:
    fn bitand(a, b) = if a.some and b.some: Some(a.val & b.val) else: None
impl<T: BitAnd> BitAnd<T> for ?T:
    fn bitand(a, b) = if a.some: Some(a.val & b) else: None
impl<T: BitOr> BitOr for ?T:
    fn bitor(a, b) = if a.some and b.some: Some(a.val | b.val) else: None
impl<T: BitOr> BitOr<T> for ?T:
    fn bitor(a, b) = if a.some: Some(a.val | b) else: None
impl<T: BitXor> BitXor for ?T:
    fn bitxor(a, b) = if a.some and b.some: Some(a.val ^ b.val) else: None
impl<T: BitXor> BitXor<T> for ?T:
    fn bitxor(a, b) = if a.some: Some(a.val ^ b) else: None
