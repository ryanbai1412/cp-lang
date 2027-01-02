//! The operations the IR names (`Intr`) and the checks it makes (`CheckKind`): what every
//! layer from the checker to the backends agrees an operation is. What each computes is
//! `cpl_ir::ops`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Intr {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    /// Integer division and remainder with the R09.3.6 fallback when div checks are off.
    DivOrZero,
    RemOrZero,
    Neg,
    /// The absolute value of an `Int` or `F64`; traps on `Int.MIN`.
    Abs,
    BitAnd,
    BitOr,
    BitXor,
    Pow,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `0 <= a < b`: whether `a` is an ordinal of a domain of `b` positions.
    Below,
    Not,
    RawEmpty,
    RawNew,
    RawGet,
    RawSet,
    /// Moves cell `i` out of storage, leaving it unset until a `RawSet` fills it again.
    RawTake,
    /// Storage of `n` unset cells, each filled by a `RawSet` before it is read.
    RawCap,
    /// A key check std makes before it reads: traps R0101 unless its operand is true (R07.2.17).
    CheckKey,
    /// A range check std makes before it cuts a range: traps R0001 unless its operand is true.
    CheckRange,
    /// A check an enum conversion makes: traps R0102 unless its operand is true (R02.7).
    CheckVariant,
    ReadInt,
    /// A `U64` and an `I128` token, read as `ReadInt` reads an `Int` one (R10.2.6).
    ReadU64,
    ReadI128,
    /// Whether the input has another token.
    InputLeft,
    /// The input's next byte, or `-1` at its end (`ops::Input::byte`).
    ReadByte,
    /// The input's byte `k` past the next, taking nothing (`ops::Input::peek`).
    PeekByte,
    /// A check a token read makes: traps R0501 unless a token is there (R10.2.6).
    CheckToken,
    /// A check a read makes of its input: traps R0502 unless it holds (R10.2.2).
    CheckInput,
    /// Writes the first `n` characters of storage to the output.
    Out,
    /// Writes the first `n` characters of storage apart from the output: `debug` (Rtrace.4).
    ErrOut,
    /// Traps R0401 with the first `n` characters of storage as its message: an `assert`
    /// whose message has holes (R09.3.7).
    Fail,
    /// The `F64` nearest the number the first `n` characters of storage spell, a token
    /// `Read for F64` has checked (`ops::f64_token`, R10.2.6).
    ParseF64,
    /// Hands the output written so far to the host now, not at exit.
    Flush,
    /// Trades the input reads take for the peer's: an `@interactor`'s hidden test and the
    /// solution's output (R06.4.3). Traps when the run has no peer.
    SwapInput,
    /// The next word of the program's one random stream (`ops::rand_word`).
    RandWord,
    /// The character with a code; traps R0201 outside `0..=127`.
    CharOf,
    /// A character's code.
    CodeOf,
    /// An `Int`'s two's-complement bits as a `U64`.
    ToU64,
    /// A `U64` as an `Int`; traps past `Int`.
    FromU64,
    /// An `Int` as an `I128`.
    ToI128,
    /// An `I128` as an `Int`; traps past `Int`.
    FromI128,
    /// The `F64` nearest an `I128`.
    F64OfI128,
    /// A `U64` as an `I128`.
    I128OfU64,
    /// An `I128` as a `U64`; traps below 0 or past `2^64 - 1`.
    U64OfI128,
    /// A 64-bit word's 1 bits, an `Int` as its two's complement.
    Popcount,
    /// A word's 0 bits below its lowest 1 bit; 64 for 0.
    Ctz,
    /// A word's 0 bits above its highest 1 bit; 64 for 0.
    Clz,
    /// The bits needed to write a word, `64 - clz`.
    BitWidth,
    /// The smallest power of two at least an `Int`, 1 at or below 1; past `2^62` it traps.
    BitCeil,
    /// The `F64` nearest an `Int`.
    ToF64,
    /// An `F64`'s bits, as a `U64`: what std's `Show` writes it from.
    F64Bits,
    /// An `F64` fn of one or two `F64`s: `sqrt`, `sin`, `atan2`, ...
    Float(FloatFn),
    /// An `F64` rounded to an `Int`; traps outside `Int`.
    ToInt(Rounding),
    /// A slot with no value yet, of the type it is given. Never read before it is stored to.
    Unset,
    /// `Int` arithmetic where overflow checks are off: it wraps to 64 bits (R09.4.2).
    AddWrap,
    SubWrap,
    MulWrap,
    PowWrap,
    ShlWrap,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatFn {
    Sqrt,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan2,
    Hypot,
    Exp,
    Ln,
}
impl FloatFn {
    /// The C++ runtime's row for the fn (`ops`), which every engine runs.
    pub fn cpp(self) -> &'static str {
        match self {
            FloatFn::Sqrt => "cpl_sqrt",
            FloatFn::Sin => "cpl_sin",
            FloatFn::Cos => "cpl_cos",
            FloatFn::Tan => "cpl_tan",
            FloatFn::Asin => "cpl_asin",
            FloatFn::Acos => "cpl_acos",
            FloatFn::Atan2 => "cpl_atan2",
            FloatFn::Hypot => "cpl_hypot",
            FloatFn::Exp => "cpl_exp",
            FloatFn::Ln => "cpl_ln",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rounding {
    Floor,
    Ceil,
    /// Halves away from zero.
    Round,
    Trunc,
}
impl Rounding {
    pub fn cpp(self) -> &'static str {
        match self {
            Rounding::Floor => "cpl_floor",
            Rounding::Ceil => "cpl_ceil",
            Rounding::Round => "cpl_round",
            Rounding::Trunc => "cpl_trunc",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    None,
    Allocate,
    StorageWrite,
    /// Even a peek may refill the buffer, flushing pending output.
    Input,
    Machine,
}

impl Intr {
    /// Whether it makes a value of whatever type it is given, holding nothing.
    pub fn untyped(self) -> bool {
        matches!(self, Intr::Unset)
    }
    /// The operation that wraps where this one traps on overflow; itself if it cannot overflow.
    /// What `a op b` holding says of `a` and `b`: that they differ (`!=`, `Some(true)`) or
    /// are equal (`==`, `Some(false)`).
    pub fn differs(self) -> Option<bool> {
        match self {
            Intr::Ne => Some(true),
            Intr::Eq => Some(false),
            _ => None,
        }
    }
    /// Integer operation when the `div` check is disabled (R09.3.6).
    pub fn or_zero(self) -> Intr {
        match self {
            Intr::Div => Intr::DivOrZero,
            Intr::Rem => Intr::RemOrZero,
            other => other,
        }
    }
    pub fn wrapping(self) -> Intr {
        match self {
            Intr::Add => Intr::AddWrap,
            Intr::Sub => Intr::SubWrap,
            Intr::Mul => Intr::MulWrap,
            Intr::Pow => Intr::PowWrap,
            Intr::Shl => Intr::ShlWrap,
            other => other,
        }
    }
    /// The check this operation is, which a build or `with checks` turns off by its name (R09.3).
    pub fn check(self) -> Option<CheckKind> {
        // A key test is `bounds` (R09.3.10); a check of std's other preconditions is an ordinary
        // assert there; a value read held to its contract is `reads`. Running out of input is no
        // check: there is nothing to read past it.
        const CHECKS: [(Intr, CheckKind); 4] = [
            (Intr::CheckKey, CheckKind::Key),
            (Intr::CheckRange, CheckKind::Assert),
            (Intr::CheckVariant, CheckKind::Assert),
            (Intr::CheckInput, CheckKind::ReadRange),
        ];
        CHECKS.iter().find(|&&(i, _)| i == self).map(|&(_, k)| k)
    }
    /// The arguments it stores, so a caller's owned heap value passed there moves in (R05.2.2).
    pub fn keeps(self) -> &'static [usize] {
        match self {
            Intr::RawSet => &[2],
            _ => &[],
        }
    }
    /// The arguments its result holds, so the result lends them (R05.5.3).
    pub fn lends(self) -> &'static [usize] {
        match self {
            Intr::RawGet => &[0],
            _ => &[],
        }
    }
    /// State touched directly by the operation, independent of argument evaluation
    /// and traps. A new intrinsic must declare its state dependencies here.
    pub fn state(self) -> State {
        match self {
            Intr::InputLeft
            | Intr::ReadInt
            | Intr::ReadU64
            | Intr::ReadI128
            | Intr::ReadByte
            | Intr::PeekByte
            | Intr::SwapInput => State::Input,
            Intr::Out | Intr::ErrOut | Intr::Flush | Intr::RandWord => State::Machine,
            Intr::RawEmpty | Intr::RawNew | Intr::RawCap | Intr::RawGet => State::Allocate,
            Intr::RawSet | Intr::RawTake => State::StorageWrite,
            Intr::Add
            | Intr::Sub
            | Intr::Mul
            | Intr::Div
            | Intr::Rem
            | Intr::DivOrZero
            | Intr::RemOrZero
            | Intr::Neg
            | Intr::Abs
            | Intr::BitAnd
            | Intr::BitOr
            | Intr::BitXor
            | Intr::Pow
            | Intr::Shl
            | Intr::Shr
            | Intr::Eq
            | Intr::Ne
            | Intr::Lt
            | Intr::Le
            | Intr::Gt
            | Intr::Ge
            | Intr::Below
            | Intr::Not
            | Intr::CheckKey
            | Intr::CheckRange
            | Intr::CheckVariant
            | Intr::CheckToken
            | Intr::CheckInput
            | Intr::Fail
            | Intr::ParseF64
            | Intr::CharOf
            | Intr::CodeOf
            | Intr::ToU64
            | Intr::FromU64
            | Intr::ToI128
            | Intr::FromI128
            | Intr::I128OfU64
            | Intr::U64OfI128
            | Intr::Popcount
            | Intr::Ctz
            | Intr::Clz
            | Intr::BitWidth
            | Intr::BitCeil
            | Intr::ToF64
            | Intr::F64OfI128
            | Intr::F64Bits
            | Intr::Float(_)
            | Intr::ToInt(_)
            | Intr::Unset
            | Intr::AddWrap
            | Intr::SubWrap
            | Intr::MulWrap
            | Intr::PowWrap
            | Intr::ShlWrap => State::None,
        }
    }
    /// Whether dropping an unused result can lose a state change.
    pub fn effectful(self) -> bool {
        matches!(
            self.state(),
            State::StorageWrite | State::Machine | State::Input
        )
    }
    pub fn checked(self) -> bool {
        use Intr::*;
        matches!(
            self,
            Add | Sub
                | Mul
                | Neg
                | Abs
                | Div
                | Rem
                | DivOrZero
                | RemOrZero
                | Pow
                | Shl
                | Shr
                | BitAnd
                | BitXor
                | RawGet
                | RawSet
                | RawTake
                | RawCap
                | CheckKey
                | CheckRange
                | CheckVariant
                | CheckToken
                | CheckInput
                | RawNew
                | ReadInt
                | ReadU64
                | ReadI128
                | FromU64
                | FromI128
                | F64OfI128
                | U64OfI128
                | CharOf
                | BitCeil
                | ToInt(_)
        )
    }
}

/// An opaque C++ function body and the parameter slots represented as list views.
#[derive(Clone, Debug, PartialEq)]
pub struct CppBody {
    pub text: String,
    pub lists: Vec<usize>,
}

/// What a `Check` statement checks, which decides the code its trap carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckKind {
    Assert,
    /// A value becoming a member of a domain.
    Domain,
    /// A value stored into a slot of a range type.
    RangeStore,
    /// A value read from the input into a range type.
    ReadRange,
    /// `x!` on an optional.
    Unwrap,
    /// `todo` reached (R01.6.7).
    Todo,
    /// A foreign body reached on a CP-only backend.
    CppOnly,
    /// An `Int` key becoming a position of the domain an array is keyed by (R07.2.17).
    Key,
    /// What the checker could not type: it fails wherever it runs.
    Untyped,
}

impl CheckKind {
    /// The check's name in `with checks(..)` (R09.3); `None` for one no build turns off.
    pub fn name(self) -> Option<cpl_base::build::CheckName> {
        use cpl_base::build::CheckName as N;
        match self {
            CheckKind::Assert => Some(N::Asserts),
            CheckKind::Domain | CheckKind::Key => Some(N::Bounds),
            CheckKind::RangeStore => Some(N::Ranges),
            CheckKind::ReadRange => Some(N::Reads),
            CheckKind::Unwrap => Some(N::Unwrap),
            CheckKind::CppOnly | CheckKind::Todo | CheckKind::Untyped => None,
        }
    }
    /// The trap a failed check of this kind is, in the diagnostic registry.
    pub fn code(self) -> cpl_diag::Code {
        use cpl_diag::codes;
        match self {
            CheckKind::Assert => codes::ASSERTION_FAILED,
            CheckKind::Domain => codes::DOMAIN_CAST,
            CheckKind::RangeStore => codes::RANGE_STORE,
            CheckKind::ReadRange => codes::INPUT_OUT_OF_CONTRACT,
            CheckKind::Unwrap => codes::UNWRAP_NONE,
            CheckKind::CppOnly => codes::RUNTIME,
            CheckKind::Todo => codes::TODO_REACHED,
            CheckKind::Key => codes::INDEX_OUT_OF_RANGE,
            CheckKind::Untyped => codes::UNTYPED_RAN,
        }
    }
}

/// A value `print` writes and an event shows as text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scalar {
    Int(i64),
    U64(u64),
    I128(i128),
    /// An `F64`, by its bits.
    F64(u64),
    Bool(bool),
    Char(u8),
}
