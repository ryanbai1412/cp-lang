//! The oracle's own meaning of each scalar operation, written from the spec (R01.5.2, R02.2,
//! R03.4, R09.3) and never from the shared op table, so the engine, the C++ and this oracle
//! agreeing is evidence about the spec, not one table read three times. Every integer result
//! is computed exactly, in 256 bits, then held to its type: `Int` traps outside
//! `-(2^63-1)..=2^63-1`, `I128` outside 128 bits, and `U64` and the wrapping ops keep it mod
//! 2^64. `F64` is IEEE through Rust's `f64` and its fns are the C library's: the one source
//! this shares with the engine and the C++.
use crate::V;
use cpl_next_ir::ir::{FloatFn, Intr, Rounding};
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
}

type R = Result<V, Trap>;

/// A signed 256-bit integer: sign and magnitude, little-endian words, zero never negative.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Z {
    neg: bool,
    mag: [u64; 4],
}

fn z(x: i128) -> Z {
    let m = x.unsigned_abs();
    Z {
        neg: x < 0,
        mag: [m as u64, (m >> 64) as u64, 0, 0],
    }
}

fn sized(a: [u64; 4], b: [u64; 4]) -> Ordering {
    a.iter().rev().cmp(b.iter().rev())
}

impl Z {
    fn norm(self) -> Z {
        Z {
            neg: self.neg && self.mag != [0; 4],
            ..self
        }
    }
    fn minus(self) -> Z {
        Z {
            neg: !self.neg,
            ..self
        }
        .norm()
    }
    fn plus(self, o: Z) -> Z {
        let (big, small, neg) = match (self.neg == o.neg, sized(self.mag, o.mag)) {
            (true, _) => (self.mag, o.mag, self.neg),
            (false, Ordering::Less) => (o.mag, self.mag, o.neg),
            (false, _) => (self.mag, o.mag, self.neg),
        };
        let (mut mag, mut carry) = ([0u64; 4], 0i128);
        for i in 0..4 {
            let s = if self.neg == o.neg { 1 } else { -1 };
            let t = i128::from(big[i]) + s * i128::from(small[i]) + carry;
            mag[i] = t as u64;
            carry = t >> 64;
        }
        Z { neg, mag }.norm()
    }
    fn times(self, o: Z) -> Z {
        let mut mag = [0u64; 4];
        for i in 0..4 {
            let mut carry = 0u128;
            for j in 0..4 - i {
                let t =
                    u128::from(self.mag[i]) * u128::from(o.mag[j]) + u128::from(mag[i + j]) + carry;
                mag[i + j] = t as u64;
                carry = t >> 64;
            }
        }
        Z {
            neg: self.neg != o.neg,
            mag,
        }
        .norm()
    }
    /// Its value, when it is one of 128 bits.
    fn wide(self) -> Option<i128> {
        let m = u128::from(self.mag[0]) | u128::from(self.mag[1]) << 64;
        match (self.mag[2] | self.mag[3], self.neg) {
            (0, false) if m < 1 << 127 => Some(m as i128),
            (0, true) if m <= 1 << 127 => Some(0i128.wrapping_sub(m as i128)),
            _ => None,
        }
    }
    /// Its value mod 2^64.
    fn low(self) -> u64 {
        if self.neg {
            0u64.wrapping_sub(self.mag[0])
        } else {
            self.mag[0]
        }
    }
}

const INT: i128 = i64::MAX as i128;

fn int(x: Z) -> R {
    match x.wide() {
        Some(v) if (-INT..=INT).contains(&v) => Ok(V::Int(v as i64)),
        _ => Err(Trap::Overflow),
    }
}

fn wide(x: Z) -> R {
    x.wide().map(V::I128).ok_or(Trap::Overflow)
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
fn exact(op: Intr, a: i128, b: i128, bits: i128) -> Option<Result<Z, Trap>> {
    use Intr as I;
    let shift = || {
        (0..bits)
            .contains(&b)
            .then_some(b as u32)
            .ok_or(Trap::ShiftOutside)
    };
    Some(match op {
        I::Add => Ok(z(a).plus(z(b))),
        I::Sub => Ok(z(a).plus(z(b).minus())),
        I::Mul => Ok(z(a).times(z(b))),
        // Euclidean: `0 <= a % b < |b|` and `a == (a / b) * b + a % b` (R01.5.2).
        I::Div | I::Rem if b == 0 => Err(Trap::DivisionByZero),
        I::Div | I::Rem => {
            let (m, n) = (a.unsigned_abs(), b.unsigned_abs());
            let (q, r) = (m / n, m % n);
            let up = a < 0 && r != 0;
            let rem = if up { n - r } else { r };
            let q = Z {
                neg: false,
                mag: [q as u64, (q >> 64) as u64, 0, 0],
            }
            .plus(z(i128::from(up)));
            Ok(match op {
                I::Div => Z {
                    neg: (a < 0) != (b < 0),
                    ..q
                }
                .norm(),
                _ => z(rem as i128),
            })
        }
        I::Pow if b < 0 => Err(Trap::NegativePower),
        I::Pow => Ok(match a {
            0 => z(i128::from(b == 0)),
            1 => z(1),
            -1 => z(if b % 2 == 0 { 1 } else { -1 }),
            // |a| >= 2: past 2^128 no type holds it, so stop there.
            _ => {
                let mut r = z(1);
                for _ in 0..b {
                    r = r.times(z(a));
                    if r.mag[2] | r.mag[3] != 0 {
                        return Some(Err(Trap::Overflow));
                    }
                }
                r
            }
        }),
        I::Shl => shift().map(|s| {
            z(a).times(Z {
                neg: false,
                mag: {
                    let mut m = [0; 4];
                    m[s as usize / 64] = 1 << (s % 64);
                    m
                },
            })
        }),
        // `a >> s` is `a / 2^s`, rounded down.
        I::Shr => shift().map(|s| z(a >> s)),
        I::BitAnd => Ok(z(a & b)),
        I::BitOr => Ok(z(a | b)),
        I::BitXor => Ok(z(a ^ b)),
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
    let (x, w) = (i128::from(a), |x: Z| Ok(V::U64(x.low())));
    Some(match op {
        I::Div | I::Rem if b == 0 => Err(Trap::DivisionByZero),
        I::Div => w(z(x / b)),
        I::Rem => w(z(x % b)),
        I::Pow if b < 0 => Err(Trap::NegativePower),
        I::Pow => w(z(i128::from(power_mod(a, b as u64)))),
        I::Add | I::Sub | I::Mul | I::Shl | I::Shr | I::BitAnd | I::BitOr | I::BitXor => {
            exact(op, x, b, 64)?.and_then(w)
        }
        _ => return None,
    })
}

fn whole(v: &V) -> Option<i128> {
    Some(match *v {
        V::Int(i) => i128::from(i),
        V::I128(w) => w,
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
        (_, [I128(a), Int(b)]) => exact(op, *a, i128::from(*b), 128)?.and_then(wide),
        (_, [I128(a), I128(b)]) => exact(op, *a, *b, 128)?.and_then(wide),
        (_, [U64(a), Int(b)]) => on_words(op, *a, i128::from(*b))?,
        // A power's exponent is an `Int` (std.ops `Pow`).
        (I::Pow, [U64(_), U64(_)]) => return None,
        (_, [U64(a), U64(b)]) => on_words(op, *a, i128::from(*b))?,
        (I::Neg, [Int(a)]) => int(z(i128::from(*a)).minus()),
        (I::Abs, [Int(a)]) => int(z(i128::from(a.unsigned_abs()))),
        (I::Neg, [I128(a)]) => wide(z(*a).minus()),
        (I::Abs, [I128(a)]) => wide(Z {
            neg: false,
            ..z(*a)
        }),
        (I::Neg, [F64(a)]) => Ok(F64(-a)),
        (I::Abs, [F64(a)]) => Ok(F64(a.abs())),
        (I::Not, [Bool(b)]) => Ok(Bool(!b)),
        (I::ToU64, [Int(a)]) => Ok(U64(z(i128::from(*a)).low())),
        (I::FromU64, [U64(u)]) => int(z(i128::from(*u))).map_err(|_| Trap::PastInt),
        (I::ToI128, [Int(a)]) => Ok(I128(i128::from(*a))),
        (I::I128OfU64, [U64(u)]) => Ok(I128(i128::from(*u))),
        (I::FromI128, [I128(a)]) => int(z(*a)).map_err(|_| Trap::PastInt),
        (I::U64OfI128, [I128(a)]) => match (0..=i128::from(u64::MAX)).contains(a) {
            true => Ok(U64(*a as u64)),
            false => Err(Trap::Overflow),
        },
        (I::F64OfI128, [I128(a)]) => Ok(F64(*a as f64)),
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
            match !y.is_nan() && (-INT..=INT).contains(&(y as i128)) {
                true => Ok(Int(y as i64)),
                false => Err(Trap::F64PastInt),
            }
        }
        (I::BitCeil, [Int(a)]) => {
            let mut p = 1i128;
            while p < i128::from(*a) {
                p *= 2;
            }
            int(z(p))
        }
        (I::CharOf, [Int(i)]) => match (0..=127).contains(i) {
            true => Ok(Char(*i as u8)),
            false => Err(Trap::PastAscii),
        },
        (_, [U64(w)]) => Ok(Int(bits(op, *w)?)),
        (_, [Int(i)]) if op != I::BitCeil => Ok(Int(bits(op, z(i128::from(*i)).low())?)),
        (I::CodeOf, [Char(c)]) => Ok(Int(i64::from(*c))),
        _ => return None,
    })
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
    }
}
