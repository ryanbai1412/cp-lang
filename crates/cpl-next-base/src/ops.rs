//! The operators a program writes, as data every stage names: the parser reads them from
//! tokens (`cpl-next-syntax::ops` holds precedence), lowering maps them to intrinsics.

/// What a binary operator computes; a comparison is a [`CmpOp`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    And,
    Or,
    Coalesce,
    /// `<=>`.
    Spaceship,
}

/// A link of a comparison chain: `a < b <= c` has two.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    /// `not in`, two tokens read as one.
    NotIn,
}

/// What a prefix operator computes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UnOp {
    Pos,
    Neg,
    Not,
    BitNot,
}

impl BinOp {
    pub const ALL: [BinOp; 15] = {
        use BinOp::*;
        [
            Add, Sub, Mul, Div, Rem, Pow, BitAnd, BitOr, BitXor, Shl, Shr, And, Or, Coalesce,
            Spaceship,
        ]
    };
    pub const fn spelling(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Pow => "**",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Coalesce => "??",
            BinOp::Spaceship => "<=>",
        }
    }
    /// The operator written `text`: `@operator("+")` names [`BinOp::Add`].
    pub fn from_spelling(text: &str) -> Option<BinOp> {
        BinOp::ALL.into_iter().find(|op| op.spelling() == text)
    }
}

impl CmpOp {
    pub const ALL: [CmpOp; 8] = {
        use CmpOp::*;
        [Eq, Ne, Lt, Le, Gt, Ge, In, NotIn]
    };
    pub const fn spelling(self) -> &'static str {
        match self {
            CmpOp::Eq => "==",
            CmpOp::Ne => "!=",
            CmpOp::Lt => "<",
            CmpOp::Le => "<=",
            CmpOp::Gt => ">",
            CmpOp::Ge => ">=",
            CmpOp::In => "in",
            CmpOp::NotIn => "not in",
        }
    }
    /// The comparison written `text`; `not in` is the prefix `not` before `in`.
    pub fn from_spelling(text: &str) -> Option<CmpOp> {
        CmpOp::ALL.into_iter().find(|op| op.spelling() == text)
    }
}

impl UnOp {
    pub const ALL: [UnOp; 4] = [UnOp::Pos, UnOp::Neg, UnOp::Not, UnOp::BitNot];
    pub const fn spelling(self) -> &'static str {
        match self {
            UnOp::Pos => "+",
            UnOp::Neg => "-",
            UnOp::Not => "not",
            UnOp::BitNot => "~",
        }
    }
    /// The prefix operator written `text`.
    pub fn from_spelling(text: &str) -> Option<UnOp> {
        UnOp::ALL.into_iter().find(|op| op.spelling() == text)
    }
}

macro_rules! spelled {
    ($($t:ty),*) => {$(
        impl std::fmt::Display for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.spelling())
            }
        }
    )*};
}
spelled!(BinOp, CmpOp, UnOp);
