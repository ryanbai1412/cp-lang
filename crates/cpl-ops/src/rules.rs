//! The operations an engine and the C++ runtime both run, row by row. A row's guards (a
//! condition and the fault or value it returns) are written once, in Rust that the C++ emitter prints
//! as C++. Its kernel, what it computes once the guards pass, is written once per language,
//! side by side, and `cpp::tests::runtime_agrees_with_ops` runs the two against each other.
use super::{cpp_trap, value, Fault};
use std::fmt::Write;

/// `Int`'s largest value, as a `U64`.
pub const INT_LAST: u64 = i64::MAX as u64;
/// The largest `x` whose `bit_ceil` is an `Int`: `2^62`.
pub const BIT_CEIL_LAST: i64 = 1 << 62;
/// `2^63`: a whole `F64` is an `Int` exactly when it is strictly between `-INT_SPAN` and this.
pub const INT_SPAN: f64 = 9223372036854775808.0;
/// `Int`'s and `U64`'s largest values, as `I128`s.
pub const WIDE_INT_LAST: i128 = i64::MAX as i128;
pub const WIDE_U64_LAST: i128 = u64::MAX as i128;
type Unit = ();
/// An input token, as text.
type Tok<'a> = &'a str;
/// The input's bytes not read yet, as far as they have come in.
type Bytes<'a> = &'a [u8];

macro_rules! kernels {
    ($( $name:ident($($p:ident: $t:ident),*) -> $r:ident $body:block $cpp:expr )*) => {
        mod kernel {
            use super::*;
            $( #[inline(always)] pub(super) fn $name($($p: $t),*) -> Result<$r, Fault> $body )*
        }
        // The C++ body uses its parameter names directly. Match the entire
        // signature so a row cannot rename or reorder them by accident.
        macro_rules! cpp_kernel {
            $( ($name($($p: $t),*) -> $r) => { $cpp }; )*
        }
    };
}

// Most guards report a fault. With div checks off, a zero divisor
// returns a value instead, before either backend enters the same kernel.
macro_rules! guard {
    (rust, 0) => {
        Ok(0)
    };
    (rust, $fault:ident) => {
        Err(Fault::$fault)
    };
    (cpp, 0) => {
        "return 0"
    };
    (cpp, $fault:ident) => {
        cpp_trap(Fault::$fault)
    };
}

macro_rules! rows {
    ($( $(#[$m:meta])* $name:ident($($p:ident: $t:ident),*) -> $r:ident
        [$($c:expr => $f:tt),*] $k:ident; )*) => {
        $(
            $(#[$m])*
            #[inline(always)]
            pub fn $name($($p: $t),*) -> Result<$r, Fault> {
                $( if $c { return guard!(rust, $f); } )*
                kernel::$k($($p),*)
            }
        )*
        fn rows_cpp(s: &mut Vec<(String, String)>) {
            $( {
                let mut body = String::new();
                $( let _ = write!(body, "if ({}) {}; ", stringify!($c), guard!(cpp, $f)); )*
                let _ = body.write_str(cpp_kernel!($k($($p: $t),*) -> $r).as_ref());
                cpp_fn(s, stringify!($name), &[$((stringify!($p), stringify!($t))),*], stringify!($r), &body);
            } )*
        }
    };
}

kernels! {
    add(a: i64, b: i64) -> i64 { value(a.checked_add(b)) }
        "int64_t r; if (__builtin_add_overflow(a, b, &r) || r == INT64_MIN) cpl_int_overflow(a, \"+\", b); return r;"
    sub(a: i64, b: i64) -> i64 { value(a.checked_sub(b)) }
        "int64_t r; if (__builtin_sub_overflow(a, b, &r) || r == INT64_MIN) cpl_int_overflow(a, \"-\", b); return r;"
    mul(a: i64, b: i64) -> i64 { value(a.checked_mul(b)) }
        "return cpl_mul_checked(a, b, a, \"*\", b);"
    neg(a: i64) -> i64 { value(a.checked_neg()) }
        "if (a == INT64_MIN) cpl_overflow(); return -a;"
    abs(a: i64) -> i64 { value(a.checked_abs()) }
        "if (a == INT64_MIN) cpl_overflow(); return a < 0 ? -a : a;"
    div(a: i64, b: i64) -> i64 { value(a.checked_div_euclid(b)) }
        "if (a == INT64_MIN && b == -1) cpl_overflow(); int64_t q = a / b, r = a % b; if (r < 0) q += b > 0 ? -1 : 1; return q;"
    rem(a: i64, b: i64) -> i64 { value(a.checked_rem_euclid(b)) }
        "if (a == INT64_MIN && b == -1) cpl_overflow(); int64_t r = a % b; if (r < 0) r += b > 0 ? b : -b; return r;"
    pow(a: i64, b: i64) -> i64 {
        // Past `u32` only 0, 1 and -1 have a power that is a value.
        value(match u32::try_from(b) {
            Ok(e) => a.checked_pow(e),
            Err(_) => match a {
                0 | 1 => Some(a),
                -1 => Some(if b % 2 == 0 { 1 } else { -1 }),
                _ => None,
            },
        })
    }
        r#"int64_t r = 1, base = a;
        for (int64_t n = b; n > 0; n >>= 1) {
            if (n & 1) r = cpl_mul_checked(r, base, a, "**", b);
            if (n > 1) base = cpl_mul_checked(base, base, a, "**", b);
        }
        return r;"#
    // `a << b` is `a * 2^b` (R01.5.2): it overflows when shifting back loses a bit.
    shl(a: i64, b: i64) -> i64 { let r = ((a as u64) << b) as i64; value(Some(r).filter(|r| r >> b == a)) }
        "int64_t r = (int64_t)((uint64_t)a << b); if ((r >> b) != a || r == INT64_MIN) cpl_overflow(); return r;"
    shr(a: i64, b: i64) -> i64 { Ok(a >> b) } "return a >> b;"
    band(a: i64, b: i64) -> i64 { value(Some(a & b)) }
        "int64_t r = a & b; if (r == INT64_MIN) cpl_overflow(); return r;"
    bxor(a: i64, b: i64) -> i64 { value(Some(a ^ b)) }
        "int64_t r = a ^ b; if (r == INT64_MIN) cpl_overflow(); return r;"
    udiv(a: u64, b: u64) -> u64 { Ok(a / b) } "return a / b;"
    urem(a: u64, b: u64) -> u64 { Ok(a % b) } "return a % b;"
    upow(a: u64, b: i64) -> u64 {
        let (mut r, mut x, mut e) = (1u64, a, b as u64);
        while e > 0 {
            if e & 1 == 1 {
                r = r.wrapping_mul(x);
            }
            x = x.wrapping_mul(x);
            e >>= 1;
        }
        Ok(r)
    }
        "uint64_t r = 1; for (; b > 0; b >>= 1) { if (b & 1) r *= a; a *= a; } return r;"
    ushl(a: u64, b: i64) -> u64 { Ok(a << b) } "return a << b;"
    ushr(a: u64, b: i64) -> u64 { Ok(a >> b) } "return a >> b;"
    add_wrap(a: i64, b: i64) -> i64 { Ok(a.wrapping_add(b)) } "return (int64_t)((uint64_t)a + (uint64_t)b);"
    sub_wrap(a: i64, b: i64) -> i64 { Ok(a.wrapping_sub(b)) } "return (int64_t)((uint64_t)a - (uint64_t)b);"
    mul_wrap(a: i64, b: i64) -> i64 { Ok(a.wrapping_mul(b)) } "return (int64_t)((uint64_t)a * (uint64_t)b);"
    pow_wrap(a: i64, b: i64) -> i64 { upow(a as u64, b).map(|w| w as i64) }
        "return (int64_t)cpl_upow((uint64_t)a, b);"
    shl_wrap(a: i64, b: i64) -> i64 { Ok(((a as u64) << b) as i64) } "return (int64_t)((uint64_t)a << b);"
    popcount(u: u64) -> i64 { Ok(i64::from(u.count_ones())) } "return __builtin_popcountll(u);"
    ctz(u: u64) -> i64 { Ok(i64::from(u.trailing_zeros())) } "return u ? __builtin_ctzll(u) : 64;"
    clz(u: u64) -> i64 { Ok(i64::from(u.leading_zeros())) } "return u ? __builtin_clzll(u) : 64;"
    bit_width(u: u64) -> i64 { clz(u).map(|z| 64 - z) } "return 64 - cpl_clz(u);"
    bit_ceil(a: i64) -> i64 { Ok(if a <= 1 { 1 } else { 1 << (64 - ((a - 1) as u64).leading_zeros()) }) }
        "return a <= 1 ? 1 : (int64_t)1 << (64 - __builtin_clzll((uint64_t)(a - 1)));"
    cell(i: i64, len: i64) -> usize { debug_assert!(i < len); Ok(i as usize) } "return (size_t)i;"
    int_of(u: u64) -> i64 { Ok(u as i64) } "return (int64_t)u;"
    char_of(x: i64) -> u8 { Ok(x as u8) } "return (uint8_t)x;"
    size(n: i64, cell: i64, memory: i64) -> usize { let _ = (cell, memory); Ok(n as usize) } "return (size_t)n;"
    pass(ok: bool) -> Unit { let _ = ok; Ok(()) } "return {};"
    // The `F64` fns are the C library's in both languages: Rust's `f64` methods call it too.
    sqrt(a: f64) -> f64 { Ok(a.sqrt()) } "return __builtin_sqrt(a);"
    sin(a: f64) -> f64 { Ok(a.sin()) } "return __builtin_sin(a);"
    cos(a: f64) -> f64 { Ok(a.cos()) } "return __builtin_cos(a);"
    tan(a: f64) -> f64 { Ok(a.tan()) } "return __builtin_tan(a);"
    asin(a: f64) -> f64 { Ok(a.asin()) } "return __builtin_asin(a);"
    acos(a: f64) -> f64 { Ok(a.acos()) } "return __builtin_acos(a);"
    atan2(a: f64, b: f64) -> f64 { Ok(a.atan2(b)) } "return __builtin_atan2(a, b);"
    hypot(a: f64, b: f64) -> f64 { Ok(a.hypot(b)) } "return __builtin_hypot(a, b);"
    exp(a: f64) -> f64 { Ok(a.exp()) } "return __builtin_exp(a);"
    ln(a: f64) -> f64 { Ok(a.ln()) } "return __builtin_log(a);"
    floor(a: f64) -> f64 { Ok(a.floor()) } "return __builtin_floor(a);"
    ceil(a: f64) -> f64 { Ok(a.ceil()) } "return __builtin_ceil(a);"
    round(a: f64) -> f64 { Ok(a.round()) } "return __builtin_round(a);"
    trunc(a: f64) -> f64 { Ok(a.trunc()) } "return __builtin_trunc(a);"
    whole(y: f64) -> i64 { Ok(y as i64) } "return (int64_t)y;"
    wadd(a: i128, b: i128) -> i128 { a.checked_add(b).ok_or(Fault::Overflow) }
        "__int128 r; if (__builtin_add_overflow(a, b, &r)) cpl_overflow(); return r;"
    wsub(a: i128, b: i128) -> i128 { a.checked_sub(b).ok_or(Fault::Overflow) }
        "__int128 r; if (__builtin_sub_overflow(a, b, &r)) cpl_overflow(); return r;"
    wmul(a: i128, b: i128) -> i128 { a.checked_mul(b).ok_or(Fault::Overflow) }
        "__int128 r; if (__builtin_mul_overflow(a, b, &r)) cpl_overflow(); return r;"
    wpow(a: i128, b: i128) -> i128 {
        // Past `u32` only 0, 1 and -1 have a power that is a value.
        match u32::try_from(b) {
            Ok(e) => a.checked_pow(e),
            Err(_) => match a {
                0 | 1 => Some(a),
                -1 => Some(if b % 2 == 0 { 1 } else { -1 }),
                _ => None,
            },
        }
        .ok_or(Fault::Overflow)
    }
        "__int128 r = 1; for (; b > 0; b >>= 1) { if (b & 1) r = cpl_wmul(r, a); if (b > 1) a = cpl_wmul(a, a); } return r;"
    wneg(a: i128) -> i128 { a.checked_neg().ok_or(Fault::Overflow) }
        "if (a == I128_MIN) cpl_overflow(); return -a;"
    wabs(a: i128) -> i128 { a.checked_abs().ok_or(Fault::Overflow) }
        "if (a == I128_MIN) cpl_overflow(); return a < 0 ? -a : a;"
    wdiv(a: i128, b: i128) -> i128 { a.checked_div_euclid(b).ok_or(Fault::Overflow) }
        "if (a == I128_MIN && b == -1) cpl_overflow(); __int128 q = a / b, r = a % b; if (r < 0) q += b > 0 ? -1 : 1; return q;"
    // `MIN % -1` is 0 (R01.5.2), though C++'s `%` of it is undefined.
    // For a negative remainder, subtract a negative divisor directly:
    // the corrected remainder fits even when negating the divisor would overflow.
    wrem(a: i128, b: i128) -> i128 { Ok(if b == -1 { 0 } else { a.rem_euclid(b) }) }
        "if (b == -1) return 0; __int128 r = a % b; if (r < 0) return b > 0 ? r + b : r - b; return r;"
    wshl(a: i128, b: i64) -> i128 { let r = ((a as u128) << b) as i128; Some(r).filter(|r| r >> b == a).ok_or(Fault::Overflow) }
        "__int128 r = (__int128)((unsigned __int128)a << b); if ((r >> b) != a) cpl_overflow(); return r;"
    wshr(a: i128, b: i64) -> i128 { Ok(a >> b) } "return a >> b;"
    wband(a: i128, b: i128) -> i128 { Ok(a & b) } "return a & b;"
    wbor(a: i128, b: i128) -> i128 { Ok(a | b) } "return a | b;"
    wbxor(a: i128, b: i128) -> i128 { Ok(a ^ b) } "return a ^ b;"
    wide_of(a: i64) -> i128 { Ok(i128::from(a)) } "return (__int128)a;"
    wide_of_u64(u: u64) -> i128 { Ok(i128::from(u)) } "return (__int128)u;"
    int_of_wide(a: i128) -> i64 { Ok(a as i64) } "return (int64_t)a;"
    u64_of_wide(a: i128) -> u64 { Ok(a as u64) } "return (uint64_t)a;"
    int_token(t: Tok) -> i64 {
        let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
        match t.parse::<i64>().ok().filter(|v| *v != i64::MIN) {
            Some(i) => Ok(i),
            None if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => Err(Fault::IntPastInt),
            None => Err(Fault::BadIntToken),
        }
    }
        format!("size_t i = !t.empty() && (t[0] == '-' || t[0] == '+'); \
         if (i == t.size()) cpl_bad_integer(); \
         uint64_t v = 0; bool past = false; \
         for (; i < t.size(); i++) {{ \
         if (t[i] < '0' || t[i] > '9') cpl_bad_integer(); \
         uint64_t d = (uint64_t)(t[i] - '0'); \
         if (past) continue; \
         if (v > (INT_LAST - d) / 10) past = true; else v = v * 10 + d; }} \
         if (past) cpl_trap({:?}, (\"`\" + t + \"` does not fit in an `Int`\").c_str()); \
         return t[0] == '-' ? -(int64_t)v : (int64_t)v;", Fault::IntPastInt.code())
    u64_token(t: Tok) -> u64 {
        let digits = t.strip_prefix('+').unwrap_or(t);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Fault::BadIntToken);
        }
        digits.parse::<u64>().map_err(|_| Fault::IntPastU64)
    }
        format!("size_t i = !t.empty() && t[0] == '+'; \
         if (i == t.size()) cpl_bad_integer(); \
         uint64_t v = 0; bool past = false; \
         for (; i < t.size(); i++) {{ \
         if (t[i] < '0' || t[i] > '9') cpl_bad_integer(); \
         uint64_t d = (uint64_t)(t[i] - '0'); \
         if (past) continue; \
         if (v > (UINT64_MAX - d) / 10) past = true; else v = v * 10 + d; }} \
         if (past) cpl_trap({:?}, (\"`\" + t + \"` does not fit in a `U64`\").c_str()); \
         return v;", Fault::IntPastU64.code())
    i128_token(t: Tok) -> i128 {
        let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Fault::BadIntToken);
        }
        t.parse::<i128>().map_err(|_| Fault::IntPastI128)
    }
        format!("size_t i = !t.empty() && (t[0] == '-' || t[0] == '+'); \
         bool neg = !t.empty() && t[0] == '-'; \
         if (i == t.size()) cpl_bad_integer(); \
         const __int128 least = ((__int128)1 << 126) * -2; \
         __int128 v = 0; bool past = false; \
         for (; i < t.size(); i++) {{ \
         if (t[i] < '0' || t[i] > '9') cpl_bad_integer(); \
         int d = t[i] - '0'; \
         if (past) continue; \
         if (v < (least + d) / 10) past = true; else v = v * 10 - d; }} \
         if (!neg && v == least) past = true; \
         if (past) cpl_trap({:?}, (\"`\" + t + \"` does not fit in an `I128`\").c_str()); \
         return neg ? v : -v;", Fault::IntPastI128.code())
    stack_words(at: u64, cost: u64, room: u64) -> u64 { let _ = room; Ok(at + cost) }
        "(void)room; return at + cost;"
    f64_bits(x: f64) -> u64 { Ok(x.to_bits()) }
        "uint64_t b; memcpy(&b, &x, 8); return b;"
    space(c: i64) -> bool { Ok(c == 32 || (9..=13).contains(&c)) }
        "return c == 32 || (c >= 9 && c <= 13);"
    skip_space(b: Bytes, i: usize) -> usize {
        Ok(i + b[i..].iter().take_while(|c| space(i64::from(**c)) == Ok(true)).count())
    }
        "while (i < b.size() && cpl_space((unsigned char)b[i])) i++; return i;"
    skip_word(b: Bytes, i: usize) -> usize {
        Ok(i + b[i..].iter().take_while(|c| space(i64::from(**c)) == Ok(false)).count())
    }
        "while (i < b.size() && !cpl_space((unsigned char)b[i])) i++; return i;"
    skip_blank(b: Bytes, i: usize) -> usize {
        Ok(i + b[i..].iter().take_while(|c| matches!(c, b' ' | b'\t' | b'\r')).count())
    }
        "while (i < b.size() && (b[i] == ' ' || b[i] == '\\t' || b[i] == '\\r')) i++; return i;"
    after_token(b: Bytes, e: usize, k: usize) -> usize {
        Ok(match b.get(k) {
            None => k,
            Some(b'\n') => k + 1,
            Some(_) => e,
        })
    }
        "return k == b.size() ? k : b[k] == '\\n' ? k + 1 : e;"
    out_len(n: i64, len: usize) -> usize { Ok(usize::try_from(n).unwrap_or(0).min(len)) }
        "return n < 0 ? 0 : (uint64_t)n < len ? (size_t)n : len;"
}

rows! {
    add(a: i64, b: i64) -> i64 [] add;
    sub(a: i64, b: i64) -> i64 [] sub;
    mul(a: i64, b: i64) -> i64 [] mul;
    /// `-a` on an `Int`.
    neg(a: i64) -> i64 [] neg;
    /// `abs` of an `Int`.
    abs(a: i64) -> i64 [] abs;
    div(a: i64, b: i64) -> i64 [b == 0 => DivisionByZero] div;
    rem(a: i64, b: i64) -> i64 [b == 0 => DivisionByZero] rem;
    div_or_zero(a: i64, b: i64) -> i64 [b == 0 => 0] div;
    rem_or_zero(a: i64, b: i64) -> i64 [b == 0 => 0] rem;
    pow(a: i64, b: i64) -> i64 [b < 0 => NegativePower] pow;
    shl(a: i64, b: i64) -> i64 [(b >> 6) != 0 => ShiftOutside] shl;
    shr(a: i64, b: i64) -> i64 [(b >> 6) != 0 => ShiftOutside] shr;
    band(a: i64, b: i64) -> i64 [] band;
    bxor(a: i64, b: i64) -> i64 [] bxor;
    udiv(a: u64, b: u64) -> u64 [b == 0 => DivisionByZero] udiv;
    urem(a: u64, b: u64) -> u64 [b == 0 => DivisionByZero] urem;
    udiv_or_zero(a: u64, b: u64) -> u64 [b == 0 => 0] udiv;
    urem_or_zero(a: u64, b: u64) -> u64 [b == 0 => 0] urem;
    // A power's exponent is an `Int` on every type (std.ops `Pow`).
    upow(a: u64, b: i64) -> u64 [b < 0 => NegativePower] upow;
    // A shift's amount is an `Int`, in 0..64 exactly when its bits past the sixth are zero,
    // and an ASCII code is one in 0..128.
    ushl(a: u64, b: i64) -> u64 [(b >> 6) != 0 => ShiftOutside] ushl;
    ushr(a: u64, b: i64) -> u64 [(b >> 6) != 0 => ShiftOutside] ushr;
    // `Int` arithmetic where overflow checks are off: it wraps to 64 bits (R09.4.2).
    add_wrap(a: i64, b: i64) -> i64 [] add_wrap;
    sub_wrap(a: i64, b: i64) -> i64 [] sub_wrap;
    mul_wrap(a: i64, b: i64) -> i64 [] mul_wrap;
    pow_wrap(a: i64, b: i64) -> i64 [b < 0 => NegativePower] pow_wrap;
    shl_wrap(a: i64, b: i64) -> i64 [(b >> 6) != 0 => ShiftOutside] shl_wrap;
    popcount(u: u64) -> i64 [] popcount;
    ctz(u: u64) -> i64 [] ctz;
    clz(u: u64) -> i64 [] clz;
    bit_width(u: u64) -> i64 [] bit_width;
    /// The smallest power of two at least `a`, 1 for `a <= 1`.
    bit_ceil(a: i64) -> i64 [a > BIT_CEIL_LAST => Overflow] bit_ceil;
    /// A `U64` as an `Int`.
    int_of_u64(u: u64) -> i64 [u > INT_LAST => U64PastInt] int_of;
    /// The character with code `x`, an ASCII one.
    char_of(x: i64) -> u8 [(x >> 7) != 0 => CharPastAscii] char_of;
    /// The number of cells `raw_new(n, _)` makes, each of `cell` bytes, under `memory` bytes.
    storage_size(n: i64, cell: i64, memory: i64) -> usize [n < 0 => NegativeSize, n > memory / cell => PastMemoryLimit] size;
    /// Cell `i` of storage with `len` cells, for a read and for a write.
    read_cell(i: i64, len: i64) -> usize [(i < 0) | (i >= len) => ReadOutside] cell;
    write_cell(i: i64, len: i64) -> usize [(i < 0) | (i >= len) => WriteOutside] cell;
    // The checks std makes (`key_check`, `range_check`, `token_check`, `input_check`): each passes when its operand is true.
    check_key(ok: bool) -> Unit [!ok => KeyOutside] pass;
    check_range(ok: bool) -> Unit [!ok => RangeCut] pass;
    check_variant(ok: bool) -> Unit [!ok => NoVariant] pass;
    check_token(ok: bool) -> Unit [!ok => NoToken] pass;
    check_input(ok: bool) -> Unit [!ok => InputOutside] pass;
    sqrt(a: f64) -> f64 [] sqrt;
    sin(a: f64) -> f64 [] sin;
    cos(a: f64) -> f64 [] cos;
    tan(a: f64) -> f64 [] tan;
    asin(a: f64) -> f64 [] asin;
    acos(a: f64) -> f64 [] acos;
    atan2(a: f64, b: f64) -> f64 [] atan2;
    hypot(a: f64, b: f64) -> f64 [] hypot;
    exp(a: f64) -> f64 [] exp;
    ln(a: f64) -> f64 [] ln;
    /// `floor`, `ceil`, `round` (halves away from zero) and `trunc`, still an `F64`.
    floor(a: f64) -> f64 [] floor;
    ceil(a: f64) -> f64 [] ceil;
    round(a: f64) -> f64 [] round;
    trunc(a: f64) -> f64 [] trunc;
    /// A whole `F64` as an `Int`; NaN and anything past `Int` trap.
    int_of_f64(y: f64) -> i64 [!(y > -INT_SPAN && y < INT_SPAN) => F64PastInt] whole;
    // `I128` arithmetic: it traps where its value is past 128 bits (R02.1); a shift's amount
    // is an `Int` in 0..128.
    wadd(a: i128, b: i128) -> i128 [] wadd;
    wsub(a: i128, b: i128) -> i128 [] wsub;
    wmul(a: i128, b: i128) -> i128 [] wmul;
    wpow(a: i128, b: i128) -> i128 [b < 0 => NegativePower] wpow;
    wneg(a: i128) -> i128 [] wneg;
    wabs(a: i128) -> i128 [] wabs;
    wdiv(a: i128, b: i128) -> i128 [b == 0 => DivisionByZero] wdiv;
    wrem(a: i128, b: i128) -> i128 [b == 0 => DivisionByZero] wrem;
    wdiv_or_zero(a: i128, b: i128) -> i128 [b == 0 => 0] wdiv;
    wrem_or_zero(a: i128, b: i128) -> i128 [b == 0 => 0] wrem;
    wshl(a: i128, b: i64) -> i128 [(b >> 7) != 0 => ShiftOutside] wshl;
    wshr(a: i128, b: i64) -> i128 [(b >> 7) != 0 => ShiftOutside] wshr;
    wband(a: i128, b: i128) -> i128 [] wband;
    wbor(a: i128, b: i128) -> i128 [] wbor;
    wbxor(a: i128, b: i128) -> i128 [] wbxor;
    /// An `Int` or a `U64` as an `I128`.
    i128_of(a: i64) -> i128 [] wide_of;
    i128_of_u64(u: u64) -> i128 [] wide_of_u64;
    /// An `I128` as an `Int`, and as a `U64`.
    int_of_i128(a: i128) -> i64 [a > WIDE_INT_LAST => U64PastInt, a < -WIDE_INT_LAST => U64PastInt] int_of_wide;
    u64_of_i128(a: i128) -> u64 [a < 0 => Overflow, a > WIDE_U64_LAST => Overflow] u64_of_wide;
    /// The `Int` an input token spells: past `Int` is out of the contract (R10.2.6), not a bad token.
    int_token(t: Tok) -> i64 [] int_token;
    /// The `U64` and the `I128` an input token spells, the same way (R10.2.6).
    u64_token(t: Tok) -> u64 [] u64_token;
    i128_token(t: Tok) -> i128 [] i128_token;
    /// The stack's words once a call taking `cost` enters at `at`, of the `room` a run has
    /// (`Limits::stack_words`): past it the stack runs out (R0601).
    stack_enter(at: u64, cost: u64, room: u64) -> u64 [at + cost > room => StackExhausted] stack_words;
    /// The bits of an `F64`.
    f64_bits(x: f64) -> u64 [] f64_bits;
    /// Whether byte `c` (or `-1`, past the end) is whitespace between tokens (R10.2.8).
    space(c: i64) -> bool [] space;
    /// Where the first byte at or past `i` that is not whitespace is, or the end.
    skip_space(b: Bytes, i: usize) -> usize [] skip_space;
    /// Where the token at `i` ends: its first whitespace byte, or the end.
    skip_word(b: Bytes, i: usize) -> usize [] skip_word;
    /// Where the spaces, tabs and `\r` at `i` end.
    skip_blank(b: Bytes, i: usize) -> usize [] skip_blank;
    /// How many bytes a token read takes, once the token ends at `e` and its line's blank rest
    /// at `k`: a line's end after its last token is taken too, so a `read_line()` after it
    /// reads the next line (R10.2.3).
    after_token(b: Bytes, e: usize, k: usize) -> usize [] after_token;
    /// How many characters of `len` an output of `n` writes: `n` clamped to the storage.
    out_len(n: i64, len: usize) -> usize [] out_len;
}

/// A C++ helper `cpl_NAME`, as the piece of the runtime that defines it.
fn cpp_fn(
    s: &mut Vec<(String, String)>,
    name: &str,
    params: &[(&str, &str)],
    ret: &str,
    body: &str,
) {
    let ps: Vec<String> = params
        .iter()
        .map(|(p, t)| format!("{} {p}", cty(t)))
        .collect();
    let text = format!(
        "static inline {} cpl_{name}({}) {{ {body} }}\n",
        cty(ret),
        ps.join(", ")
    );
    s.push((format!("cpl_{name}"), text));
}

/// Each Rust type a row is written in, with its C++ type.
const CTYS: [(&str, &str); 10] = [
    ("i64", "int64_t"),
    ("f64", "double"),
    ("i128", "__int128"),
    ("u64", "uint64_t"),
    ("u8", "uint8_t"),
    ("usize", "size_t"),
    ("bool", "bool"),
    ("Unit", "cpl_unit"),
    ("Tok", "const std::string&"),
    ("Bytes", "std::string_view"),
];

/// The C++ type of a row's Rust type.
fn cty(t: &str) -> &'static str {
    CTYS.iter()
        .find(|(r, _)| *r == t)
        .map_or("void", |(_, c)| c)
}

/// Each row as one C++ helper, with its guards before the kernel.
pub fn cpp() -> String {
    cpp_pieces().into_iter().map(|(_, text)| text).collect()
}

/// `cpp()` by piece: each constant and helper with the name it defines.
pub fn cpp_pieces() -> Vec<(String, String)> {
    let consts = [
        (
            "INT_LAST",
            format!("static const uint64_t INT_LAST = {INT_LAST}ULL;"),
        ),
        (
            "BIT_CEIL_LAST",
            format!("static const int64_t BIT_CEIL_LAST = {BIT_CEIL_LAST}LL;"),
        ),
        (
            "INT_SPAN",
            format!("static const double INT_SPAN = {INT_SPAN:?};"),
        ),
        (
            "WIDE_INT_LAST",
            "static const __int128 WIDE_INT_LAST = (__int128)INT64_MAX;".into(),
        ),
        (
            "WIDE_U64_LAST",
            "static const __int128 WIDE_U64_LAST = (__int128)UINT64_MAX;".into(),
        ),
        (
            "I128_MAX",
            "static const __int128 I128_MAX = (__int128)(((unsigned __int128)1 << 127) - 1);"
                .into(),
        ),
        (
            "I128_MIN",
            "static const __int128 I128_MIN = -I128_MAX - 1;".into(),
        ),
    ];
    let mut s: Vec<(String, String)> = (consts.into_iter())
        .map(|(n, t)| (n.to_string(), t + "\n"))
        .collect();
    // Several kernels report these faults, sometimes twice in one loop.
    for (name, fault) in [
        ("cpl_overflow", Fault::Overflow),
        ("cpl_bad_integer", Fault::BadIntToken),
    ] {
        let trap = cpp_trap(fault);
        s.push((name.into(), format!("static void {name}() {{ {trap}; }}\n")));
    }
    s.push(("cpl_int_overflow".into(), format!(
        r#"static void cpl_int_overflow(int64_t a, const char* op, int64_t b) {{
    char message[128];
    snprintf(message, sizeof message, "integer overflow: `%lld %s %lld` does not fit in an `Int` (64 bits)", (long long)a, op, (long long)b);
    cpl_trap({:?}, message);
}}
"#, Fault::Overflow.code())));
    // A power reports the source operands even when an intermediate square overflows.
    s.push(("cpl_mul_checked".into(), r#"static int64_t cpl_mul_checked(int64_t x, int64_t y, int64_t a, const char* op, int64_t b) {
    int64_t r;
    if (__builtin_mul_overflow(x, y, &r) || r == INT64_MIN) cpl_int_overflow(a, op, b);
    return r;
}
"#.into()));
    rows_cpp(&mut s);
    s
}
