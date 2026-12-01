//! How a fn takes each param: read, `mut` or `var` (R05.2.3).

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
