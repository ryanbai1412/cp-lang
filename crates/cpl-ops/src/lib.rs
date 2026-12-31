//! What each scalar operation computes and how it fails, written once: the reference
//! interpreter, the engine, the C++ emitter and constant folding all call these. A layer that
//! folds constants (decls) depends on this crate, not on the IR.
use cpl_diag::{codes, Code};
use cpl_ty::intr::{CheckKind, Intr};

pub mod intrinsic;
pub mod prim;
pub mod rules;
pub use prim::{Kind, PrimOp};
pub use rules::{
    abs, after_token, char_of, cpp as cpp_runtime, cpp_pieces as cpp_runtime_pieces, f64_bits,
    i128_of, i128_of_u64, i128_token, int_of_i128, int_of_u64, int_token, neg, out_len, skip_blank,
    skip_space, skip_word, stack_enter, storage_size, u64_of_i128, u64_token, wabs, wneg,
};

/// Every way a run can fail, one row each, with the code it carries and its message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Overflow,
    U64PastInt,
    CharPastAscii,
    DivisionByZero,
    NegativePower,
    ShiftOutside,
    NegativeSize,
    PastMemoryLimit,
    ReadOutside,
    WriteOutside,
    KeyOutside,
    NoVariant,
    RangeCut,
    BadIntToken,
    NoToken,
    InputOutside,
    IntPastInt,
    IntPastU64,
    IntPastI128,
    StackExhausted,
    F64PastInt,
    /// A swap of input with no peer: an `@interactor` run alone (R06.4.3).
    NoPeer,
    /// A `Check` statement: its code comes from its kind, its message from the IR.
    Check(CheckKind),
    /// The IR broke a rule the layers before the backend keep. Never the program's fault.
    Internal(&'static str),
}

/// The faults an operation raises by itself, in the order of the C++ runtime's trap table.
pub const FAULTS: [Fault; 22] = [
    Fault::Overflow,
    Fault::U64PastInt,
    Fault::CharPastAscii,
    Fault::DivisionByZero,
    Fault::NegativePower,
    Fault::ShiftOutside,
    Fault::NegativeSize,
    Fault::PastMemoryLimit,
    Fault::ReadOutside,
    Fault::WriteOutside,
    Fault::KeyOutside,
    Fault::NoVariant,
    Fault::RangeCut,
    Fault::BadIntToken,
    Fault::NoToken,
    Fault::InputOutside,
    Fault::IntPastInt,
    Fault::StackExhausted,
    Fault::F64PastInt,
    Fault::NoPeer,
    Fault::IntPastU64,
    Fault::IntPastI128,
];

/// The code a failure is reported with when the fault is in the compiler.
pub const INTERNAL: &str = "internal";

impl Fault {
    pub fn code(self) -> &'static str {
        let c: Code = match self {
            Fault::Overflow | Fault::U64PastInt | Fault::F64PastInt => codes::OVERFLOW,
            Fault::CharPastAscii => codes::RANGE_STORE,
            Fault::DivisionByZero => codes::DIVISION_BY_ZERO,
            Fault::NegativePower
            | Fault::ShiftOutside
            | Fault::NegativeSize
            | Fault::PastMemoryLimit
            | Fault::RangeCut
            | Fault::NoPeer => codes::RUNTIME,
            Fault::ReadOutside | Fault::WriteOutside | Fault::KeyOutside => {
                codes::INDEX_OUT_OF_RANGE
            }
            Fault::NoVariant => codes::DOMAIN_CAST,
            Fault::BadIntToken | Fault::NoToken => codes::BAD_INPUT_TOKEN,
            Fault::IntPastInt | Fault::IntPastU64 | Fault::IntPastI128 | Fault::InputOutside => {
                codes::INPUT_OUT_OF_CONTRACT
            }
            Fault::StackExhausted => codes::STACK_EXHAUSTED,
            Fault::Check(k) => k.code(),
            Fault::Internal(_) => return INTERNAL,
        };
        c.0
    }
    /// The message; a `Check`'s is the one its statement carries.
    pub fn message(self) -> &'static str {
        match self {
            Fault::Overflow => "integer overflow",
            Fault::U64PastInt => "the value does not fit in an Int",
            Fault::CharPastAscii => "a `Char` is 0..=127",
            Fault::DivisionByZero => "division by zero",
            Fault::NegativePower => "a negative power",
            Fault::ShiftOutside => "a shift outside 0..64",
            Fault::NegativeSize => "negative storage size",
            Fault::PastMemoryLimit => "storage larger than the memory limit",
            Fault::ReadOutside => "read outside storage",
            Fault::WriteOutside => "write outside storage",
            Fault::KeyOutside => "key outside the sequence",
            Fault::NoVariant => "no variant has this value",
            Fault::RangeCut => "a cut of a range outside it",
            Fault::BadIntToken => "expected an integer in the input",
            Fault::NoToken => "expected a token in the input",
            Fault::InputOutside => "a value in the input is outside its contract",
            Fault::IntPastInt => "a whole number in the input does not fit in an `Int`",
            Fault::IntPastU64 => "a whole number in the input does not fit in a `U64`",
            Fault::IntPastI128 => "a whole number in the input does not fit in an `I128`",
            Fault::StackExhausted => "the stack ran out",
            Fault::F64PastInt => "the `F64` rounds to a value that does not fit in an `Int`",
            Fault::NoPeer => {
                "there is no solution to talk to: an `@interactor` runs under `cpl run` or `cpl stress`"
            }
            Fault::Check(_) => "a check failed",
            Fault::Internal(rule) => rule,
        }
    }
    /// Its row in the C++ runtime's trap table.
    pub fn row(self) -> usize {
        FAULTS.iter().position(|f| *f == self).unwrap_or(0)
    }
}

/// `Int` is `-(2^63-1)..=2^63-1`: the lowest bit pattern is not a value.
pub fn value(r: Option<i64>) -> Result<i64, Fault> {
    match r {
        Some(r) if r != i64::MIN => Ok(r),
        _ => Err(Fault::Overflow),
    }
}

/// A binary operation on two `Int`s (R03.3).
pub fn int(op: Intr, a: i64, b: i64) -> Result<i64, Fault> {
    use rules as r;
    match op {
        Intr::Add => r::add(a, b),
        Intr::Sub => r::sub(a, b),
        Intr::Mul => r::mul(a, b),
        Intr::Div => r::div(a, b),
        Intr::Rem => r::rem(a, b),
        Intr::Pow => r::pow(a, b),
        Intr::Shl => r::shl(a, b),
        Intr::Shr => r::shr(a, b),
        Intr::BitAnd => r::band(a, b),
        // `a | b` of two values is never the lowest bit pattern.
        Intr::BitOr => Ok(a | b),
        Intr::BitXor => r::bxor(a, b),
        Intr::AddWrap => r::add_wrap(a, b),
        Intr::SubWrap => r::sub_wrap(a, b),
        Intr::MulWrap => r::mul_wrap(a, b),
        Intr::PowWrap => r::pow_wrap(a, b),
        Intr::ShlWrap => r::shl_wrap(a, b),
        _ => Err(Fault::Internal("not an Int operation")),
    }
}

/// A binary operation on `U64`s: it wraps; division by zero and a shift outside 0..64 trap
/// (R03.4.1). A shift's amount is an `Int`, passed as its bits.
pub fn word(op: Intr, a: u64, b: u64) -> Result<u64, Fault> {
    use rules as r;
    Ok(match op {
        Intr::Add => a.wrapping_add(b),
        Intr::Sub => a.wrapping_sub(b),
        Intr::Mul => a.wrapping_mul(b),
        Intr::Div => return r::udiv(a, b),
        Intr::Rem => return r::urem(a, b),
        Intr::Pow => return r::upow(a, b as i64),
        Intr::Shl => return r::ushl(a, b as i64),
        Intr::Shr => return r::ushr(a, b as i64),
        Intr::BitAnd => a & b,
        Intr::BitOr => a | b,
        Intr::BitXor => a ^ b,
        _ => return Err(Fault::Internal("not a U64 operation")),
    })
}

/// A binary operation on `I128`s, which traps past 128 bits (R02.1). A shift's amount is an
/// `Int`.
pub fn wide(op: Intr, a: i128, b: i128) -> Result<i128, Fault> {
    use rules as r;
    let shift = || i64::try_from(b).unwrap_or(i64::MAX);
    match op {
        Intr::Add => r::wadd(a, b),
        Intr::Sub => r::wsub(a, b),
        Intr::Mul => r::wmul(a, b),
        Intr::Div => r::wdiv(a, b),
        Intr::Rem => r::wrem(a, b),
        Intr::Pow => r::wpow(a, b),
        Intr::Shl => r::wshl(a, shift()),
        Intr::Shr => r::wshr(a, shift()),
        Intr::BitAnd => r::wband(a, b),
        Intr::BitOr => r::wbor(a, b),
        Intr::BitXor => r::wbxor(a, b),
        _ => Err(Fault::Internal("not an I128 operation")),
    }
}

/// The C++ runtime's trap table, one `{code, message}` row per entry of `FAULTS`, then a name
/// per row (`CPL_OVERFLOW`) for the helpers to trap with: each piece with the name it defines.
pub fn cpp_trap_pieces() -> Vec<(String, String)> {
    let mut s = String::from("static const char* const cpl_faults[][2] = {\n");
    for f in FAULTS {
        s.push_str(&format!("    {{{:?}, {:?}}},\n", f.code(), f.message()));
    }
    s.push_str("};\n");
    let mut out = vec![("cpl_faults".to_string(), s)];
    for (i, f) in FAULTS.iter().enumerate() {
        let n = format!("CPL_{}", cpp_name(*f));
        out.push((n.clone(), format!("#define {n} {i}\n")));
    }
    out
}

/// `Fault::DivisionByZero` is `DIVISION_BY_ZERO` in the C++.
pub fn cpp_name(f: Fault) -> String {
    let mut out = String::new();
    for (i, c) in format!("{f:?}").chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}
