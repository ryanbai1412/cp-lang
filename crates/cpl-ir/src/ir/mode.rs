//! How a fn takes each param: read, `mut` or `var` (R05.2.3).

use super::{Arg, ByValue, Expr, IrStage, Ty};

/// A generic value argument. Its parameter mode is independent of whether
/// the operand names storage that can be viewed (`EK::Pass`).
#[derive(Clone, Debug, PartialEq)]
pub struct Passed(pub ByValue, pub Expr<Ty>);

impl Arg<Ty> {
    pub fn read(value: Expr<Ty>) -> Self {
        Self::Value(Passed(ByValue::Read, value))
    }

    pub fn mode(&self) -> Mode {
        match self {
            Self::Value(Passed(ByValue::Own, _)) => Mode::Own,
            Self::Value(Passed(ByValue::Read, _)) | Self::View(_) => Mode::Read,
            Self::Lend(_) => Mode::Mut,
        }
    }
}

impl AsRef<Expr<Ty>> for Passed {
    fn as_ref(&self) -> &Expr<Ty> {
        &self.1
    }
}

impl AsMut<Expr<Ty>> for Passed {
    fn as_mut(&mut self) -> &mut Expr<Ty> {
        &mut self.1
    }
}

impl<T: IrStage> AsRef<Self> for Expr<T> {
    fn as_ref(&self) -> &Self {
        self
    }
}

impl<T: IrStage> AsMut<Self> for Expr<T> {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}

/// How a fn takes a param (R05.2.3): these three never mix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Plain: lent for reading.
    #[default]
    Read,
    /// `mut`: the caller lends its place, which the body may write whole.
    Mut,
    /// `var`: the body owns its argument and may write it.
    Own,
}

impl Mode {
    pub fn of(mutable: bool, owned: bool) -> Mode {
        match (mutable, owned) {
            (true, _) => Mode::Mut,
            (false, true) => Mode::Own,
            (false, false) => Mode::Read,
        }
    }
    /// Whether the caller lends its place to write: a `mut` param.
    pub fn lent(self) -> bool {
        self == Mode::Mut
    }
}
