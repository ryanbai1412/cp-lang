//! The oracle's own meaning of each scalar operation, written from the spec (R01.5.2, R02.2,
//! R03.4, R09.3) and never from the shared op table, so the engine, the C++ and this oracle
//! agreeing is evidence about the spec, not one table read three times. Every integer result
//! is computed exactly, as a sign and a 128-bit magnitude, then held to its type: `Int` traps
//! outside `-(2^63-1)..=2^63-1`, `I128` outside 128 bits, and `U64` and the wrapping ops keep
//! it mod 2^64. `F64` is IEEE through Rust's `f64` and its fns are the C library's: the one
//! source this shares with the engine and the C++.
use crate::V;
use cpl_ty::intr::{FloatFn, Intr, Rounding};
use std::cmp::Ordering;

/// Why an operation traps, in the spec's words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trap {
    /// The exact result is past its type (R09.3.4).
    Overflow,
    /// A value past `Int` made an `Int`: `Int(u)` of a `U64` or an `I128`.
    PastInt,
    /// `Char(i)` outside `0..=127` (R02.2).
    PastAscii,
    DivisionByZero,
    NegativePower,
    /// A shift by an amount outside `0..bits`.
    ShiftOutside,
    /// An `F64` that is NaN or whose whole value is past `Int`, made an `Int`.
    F64PastInt,
    /// An input token that is no `Int`, or the input's end (R10.2.6).
    BadToken,
    /// An `Int` token whose value is past `Int`, out of the input's contract (R10.2.6).
    TokenPastInt,
    /// A `U64` token past `2^64 - 1`, and an `I128` token past 128 bits, the same way.
    TokenPastU64,
    TokenPastI128,
}

type R = Result<V, Trap>;

/// An exact integer: a sign and a magnitude, zero never negative. Every operand fits; a
/// result whose magnitude is past 2^128 is past every type, so it is `None`.
#[derive(Clone, Copy)]
struct N {
    neg: bool,
    m: u128,
}

fn signed(neg: bool, m: u128) -> N {
    N {
        neg: neg && m != 0,
        m,
    }
}

fn n(x: i128) -> N {
    signed(x < 0, x.unsigned_abs())
}

impl N {
    fn minus(self) -> N {
        signed(!self.neg, self.m)
    }
    fn plus(self, o: N) -> Option<N> {
        match (self.neg == o.neg, self.m >= o.m) {
            (true, _) => (self.m <= u128::MAX - o.m).then(|| signed(self.neg, self.m + o.m)),
            (false, true) => Some(signed(self.neg, self.m - o.m)),
            (false, false) => Some(signed(o.neg, o.m - self.m)),
        }
    }
    fn times(self, o: N) -> Option<N> {
        let fits = o.m == 0 || self.m <= u128::MAX / o.m;
        fits.then(|| signed(self.neg != o.neg, self.m * o.m))
    }
    /// Its value, when it is one of 128 bits.
    fn wide(self) -> Option<i128> {
        match self.neg {
            false if self.m < 1 << 127 => Some(self.m as i128),
            true if self.m <= 1 << 127 => Some(0i128.wrapping_sub(self.m as i128)),
            _ => None,
        }
    }
    /// Its value mod 2^64.
    fn low(self) -> u64 {
        match self.neg {
            true => (self.m as u64).wrapping_neg(),
            false => self.m as u64,
        }
    }
}

const INT: i128 = i64::MAX as i128;

fn int(x: N) -> R {
    match x.wide() {
        Some(v) if (-INT..=INT).contains(&v) => Ok(V::Int(v as i64)),
        _ => Err(Trap::Overflow),
    }
}

fn wide(x: N) -> R {
    x.wide().map(|w| V::I128(Box::new(w))).ok_or(Trap::Overflow)
}

/// `a ** e` mod 2^64, by squaring.
fn power_mod(mut a: u64, mut e: u64) -> u64 {
    let mul = |x: u64, y: u64| (u128::from(x) * u128::from(y)) as u64;
    let mut r = 1u64;
    while e > 0 {
        if e & 1 == 1 {
            r = mul(r, a);
        }
        a = mul(a, a);
        e >>= 1;
    }
    r
}

/// The exact result of a signed operation on values of `bits` bits, before its type holds it.
fn exact(op: Intr, a: i128, b: i128, bits: i128) -> Option<Result<N, Trap>> {
    use Intr as I;
    let shift = (0..bits).contains(&b).then_some(b as u32);
    let past = |x: Option<N>| x.ok_or(Trap::Overflow);
    Some(match op {
        I::Add => past(n(a).plus(n(b))),
        I::Sub => past(n(a).plus(n(b).minus())),
        I::Mul => past(n(a).times(n(b))),
        // Euclidean: `0 <= a % b < |b|` and `a == (a / b) * b + a % b` (R01.5.2).
        I::Div | I::Rem if b == 0 => Err(Trap::DivisionByZero),
        I::DivOrZero | I::RemOrZero if b == 0 => Ok(n(0)),
        I::Div | I::Rem | I::DivOrZero | I::RemOrZero => {
            let (m, d) = (a.unsigned_abs(), b.unsigned_abs());
            let up = a < 0 && m % d != 0;
            Ok(match op {
                I::Div | I::DivOrZero => signed((a < 0) != (b < 0), m / d + u128::from(up)),
                _ => signed(false, if up { d - m % d } else { m % d }),
            })
        }
        I::Pow if b < 0 => Err(Trap::NegativePower),
        I::Pow => {
            // A base of 0, 1 or -1 repeats with period 2 from the first power.
            let k = if a.unsigned_abs() <= 1 {
                b.min(2 - b % 2)
            } else {
                b
            };
            past((0..k).try_fold(n(1), |r, _| r.times(n(a))))
        }
        // `a << s` is `a * 2^s`, overflowing as `*` does (R01.5.10).
        I::Shl => shift
            .ok_or(Trap::ShiftOutside)
            .and_then(|s| past(n(a).times(signed(false, 1 << s)))),
        // `a >> s` is `a / 2^s`, rounded down.
        I::Shr => shift.map(|s| n(a >> s)).ok_or(Trap::ShiftOutside),
        I::BitAnd => Ok(n(a & b)),
        I::BitOr => Ok(n(a | b)),
        I::BitXor => Ok(n(a ^ b)),
        _ => return None,
    })
}

/// A binary operation on two `Int`s, checked or wrapping.
fn on_ints(op: Intr, a: i128, b: i128) -> Option<R> {
    use Intr as I;
    let wrap = |op| exact(op, a, b, 64).map(|r| r.map(|x| V::Int(x.low() as i64)));
    match op {
        I::AddWrap => wrap(I::Add),
        I::SubWrap => wrap(I::Sub),
        I::MulWrap => wrap(I::Mul),
        I::ShlWrap => wrap(I::Shl),
        I::PowWrap if b < 0 => Some(Err(Trap::NegativePower)),
        I::PowWrap => Some(Ok(V::Int(power_mod(a as u64, b as u64) as i64))),
        _ => exact(op, a, b, 64).map(|r| r.and_then(int)),
    }
}

/// A binary operation on `U64`s, mod 2^64; a shift's amount or power's exponent is `b`.
fn on_words(op: Intr, a: u64, b: i128) -> Option<R> {
    use Intr as I;
    let (x, w) = (i128::from(a), |x: N| Ok(V::U64(x.low())));
    Some(match op {
        I::Pow if b < 0 => Err(Trap::NegativePower),
        I::Pow => w(n(i128::from(power_mod(a, b as u64)))),
        _ => exact(op, x, b, 64)?.and_then(w),
    })
}

fn whole(v: &V) -> Option<i128> {
    Some(match *v {
        V::Int(i) => i128::from(i),
        V::I128(ref w) => **w,
        V::U64(u) => i128::from(u),
        V::Bool(b) => i128::from(b),
        V::Char(c) => i128::from(c),
        _ => return None,
    })
}

fn float_fn(f: FloatFn, a: f64, b: f64) -> f64 {
    use FloatFn as F;
    match f {
        F::Sqrt => a.sqrt(),
        F::Sin => a.sin(),
        F::Cos => a.cos(),
        F::Tan => a.tan(),
        F::Asin => a.asin(),
        F::Acos => a.acos(),
        F::Atan2 => a.atan2(b),
        F::Hypot => a.hypot(b),
        F::Exp => a.exp(),
        F::Ln => a.ln(),
    }
}

/// The bits of a word, from the lowest: how many are set, and where the lowest and highest are.
fn bits(op: Intr, w: u64) -> Option<i64> {
    let set: Vec<i64> = (0..64).filter(|i| w >> i & 1 == 1).collect();
    let width = set.last().map_or(0, |h| h + 1);
    Some(match op {
        Intr::Popcount => set.len() as i64,
        Intr::Ctz => set.first().copied().unwrap_or(64),
        Intr::Clz => 64 - width,
        Intr::BitWidth => width,
        _ => return None,
    })
}

/// What `op` gives on `xs`, or `None` for operands of kinds it does not take.
pub fn scalar(op: Intr, xs: &[V]) -> Option<R> {
    use Intr as I;
    use V::*;
    let ordered = |o: Option<Ordering>| {
        Some(Bool(match op {
            I::Eq => o == Some(Ordering::Equal),
            I::Ne => o != Some(Ordering::Equal),
            I::Lt => o == Some(Ordering::Less),
            I::Le => matches!(o, Some(Ordering::Less | Ordering::Equal)),
            I::Gt => o == Some(Ordering::Greater),
            I::Ge => matches!(o, Some(Ordering::Greater | Ordering::Equal)),
            _ => return None,
        }))
    };
    let compares = matches!(op, I::Eq | I::Ne | I::Lt | I::Le | I::Gt | I::Ge | I::Below);
    Some(match (op, xs) {
        (I::Below, [a, b]) => Ok(Bool((0..whole(b)?).contains(&whole(a)?))),
        (_, [F64(a), F64(b)]) if compares => Ok(ordered(a.partial_cmp(b))?),
        (_, [a, b]) if compares => Ok(ordered(Some(whole(a)?.cmp(&whole(b)?)))?),
        (I::Add, [F64(a), F64(b)]) => Ok(F64(a + b)),
        (I::Sub, [F64(a), F64(b)]) => Ok(F64(a - b)),
        (I::Mul, [F64(a), F64(b)]) => Ok(F64(a * b)),
        (I::Div, [F64(a), F64(b)]) => Ok(F64(a / b)),
        (I::Float(f), [F64(a), F64(b)]) => Ok(F64(float_fn(f, *a, *b))),
        (_, [Int(a), Int(b)]) => on_ints(op, i128::from(*a), i128::from(*b))?,
        (_, [I128(a), Int(b)]) => exact(op, **a, i128::from(*b), 128)?.and_then(wide),
        (_, [I128(a), I128(b)]) => exact(op, **a, **b, 128)?.and_then(wide),
        (_, [U64(a), Int(b)]) => on_words(op, *a, i128::from(*b))?,
        // A power's exponent is an `Int` (std.ops `Pow`).
        (I::Pow, [U64(_), U64(_)]) => return None,
        (_, [U64(a), U64(b)]) => on_words(op, *a, i128::from(*b))?,
        (I::Neg, [Int(a)]) => int(n(i128::from(*a)).minus()),
        (I::Abs, [Int(a)]) => int(n(i128::from(a.unsigned_abs()))),
        (I::Neg, [I128(a)]) => wide(n(**a).minus()),
        (I::Abs, [I128(a)]) => wide(signed(false, a.unsigned_abs())),
        (I::Neg, [F64(a)]) => Ok(F64(-a)),
        (I::Abs, [F64(a)]) => Ok(F64(a.abs())),
        (I::Not, [Bool(b)]) => Ok(Bool(!b)),
        (I::ToU64, [Int(a)]) => Ok(U64(n(i128::from(*a)).low())),
        (I::FromU64, [U64(u)]) => int(n(i128::from(*u))).map_err(|_| Trap::PastInt),
        (I::ToI128, [Int(a)]) => Ok(I128(Box::new(i128::from(*a)))),
        (I::I128OfU64, [U64(u)]) => Ok(I128(Box::new(i128::from(*u)))),
        (I::FromI128, [I128(a)]) => int(n(**a)).map_err(|_| Trap::PastInt),
        (I::U64OfI128, [I128(a)]) => u64::try_from(**a).map(U64).map_err(|_| Trap::Overflow),
        (I::F64OfI128, [I128(a)]) => Ok(F64(**a as f64)),
        (I::ToF64, [Int(a)]) => Ok(F64(*a as f64)),
        (I::F64Bits, [F64(a)]) => Ok(U64(a.to_bits())),
        (I::Float(f), [F64(a)]) => Ok(F64(float_fn(f, *a, 0.0))),
        (I::ToInt(r), [F64(a)]) => {
            let y = match r {
                Rounding::Floor => a.floor(),
                Rounding::Ceil => a.ceil(),
                Rounding::Round => a.round(),
                Rounding::Trunc => a.trunc(),
            };
            // A whole `F64` converts exactly; past 2^127 it saturates, still past `Int`.
            let whole = !y.is_nan() && (-INT..=INT).contains(&(y as i128));
            whole.then_some(Int(y as i64)).ok_or(Trap::F64PastInt)
        }
        (I::BitCeil, [Int(a)]) => {
            let p = (0..64).map(|k| 1i128 << k).find(|p| *p >= i128::from(*a));
            p.map_or(Err(Trap::Overflow), |p| int(n(p)))
        }
        (I::CharOf, [Int(i)]) => match (0..=127).contains(i) {
            true => Ok(Char(*i as u8)),
            false => Err(Trap::PastAscii),
        },
        (_, [U64(w)]) => Ok(Int(bits(op, *w)?)),
        (_, [Int(i)]) if op != I::BitCeil => Ok(Int(bits(op, n(i128::from(*i)).low())?)),
        (I::CodeOf, [Char(c)]) => Ok(Int(i64::from(*c))),
        _ => return None,
    })
}

/// The `Int` an input token spells, `None` past the input's end (R10.2.6): an optional `+` or
/// `-`, then decimal digits, leading zeros allowed.
pub fn read_int(t: Option<&str>) -> R {
    let t = t.unwrap_or("");
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Trap::BadToken);
    }
    // Without leading zeros, 20 digits are past `Int` whatever the rest are.
    let d = digits.trim_start_matches('0');
    let m: u128 = d.get(..20).unwrap_or(d).parse().unwrap_or(0);
    int(signed(t.starts_with('-'), m)).map_err(|_| Trap::TokenPastInt)
}

/// The `U64` an input token spells (R10.2.6): an optional `+`, then decimal digits.
pub fn read_u64(t: Option<&str>) -> R {
    let t = t.unwrap_or("");
    let digits = t.strip_prefix('+').unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Trap::BadToken);
    }
    // Without leading zeros, 21 digits are past `U64` whatever they are.
    let d = digits.trim_start_matches('0');
    let m: u128 = d.get(..21).unwrap_or(d).parse().unwrap_or(0);
    u64::try_from(m).map(V::U64).map_err(|_| Trap::TokenPastU64)
}

/// The `I128` an input token spells (R10.2.6): as an `Int` token, `-2^127` the least.
pub fn read_i128(t: Option<&str>) -> R {
    let t = t.unwrap_or("");
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Trap::BadToken);
    }
    // Without leading zeros, 40 digits are past `I128` whatever they are, and 39 can be.
    let d = digits.trim_start_matches('0');
    let m: u128 = match d.is_empty() {
        true => 0,
        false => d.get(..40).unwrap_or(d).parse().unwrap_or(u128::MAX),
    };
    let (neg, least) = (t.starts_with('-'), 1u128 << 127);
    if m > least || (m == least && !neg) {
        return Err(Trap::TokenPastI128);
    }
    let v = m as i128;
    Ok(V::I128(Box::new(if neg { v.wrapping_neg() } else { v })))
}

/// A read of an input token's value.
pub type Reader = fn(Option<&str>) -> R;

/// The read of an input token's value `op` is, if it is one.
pub fn reader(op: Intr) -> Option<Reader> {
    const READS: [(Intr, Reader); 3] = [
        (Intr::ReadInt, read_int),
        (Intr::ReadU64, read_u64),
        (Intr::ReadI128, read_i128),
    ];
    READS.iter().find(|r| r.0 == op).map(|r| r.1)
}

/// The run's fault for a trap: the one place the model names the shared vocabulary.
pub fn fault(t: Trap) -> crate::Fault {
    use crate::Fault as F;
    match t {
        Trap::Overflow => F::Overflow,
        Trap::PastInt => F::U64PastInt,
        Trap::PastAscii => F::CharPastAscii,
        Trap::DivisionByZero => F::DivisionByZero,
        Trap::NegativePower => F::NegativePower,
        Trap::ShiftOutside => F::ShiftOutside,
        Trap::F64PastInt => F::F64PastInt,
        Trap::BadToken => F::BadIntToken,
        Trap::TokenPastInt => F::IntPastInt,
        Trap::TokenPastU64 => F::IntPastU64,
        Trap::TokenPastI128 => F::IntPastI128,
    }
}
