//! The receiver head a member search is keyed by.

use cpl_ty::ty::{StructId, Ty};

/// What a member search knows of its receiver's head, which is all that decides whether a
/// struct's impl may fit it (`Impls::args_in`): that struct's, any type's while the type is not
/// known yet, and none for another known type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecvHead {
    Struct(StructId),
    Unknown,
    Other,
}

impl RecvHead {
    pub fn of(t: &Ty) -> Self {
        if let Ty::Struct(s, ..) = t {
            RecvHead::Struct(*s)
        } else if matches!(t, Ty::Var(_) | Ty::Error(_)) {
            RecvHead::Unknown
        } else {
            RecvHead::Other
        }
    }
    /// Whether an impl for struct `s` may fit the receiver.
    pub fn fits(self, s: StructId) -> bool {
        match self {
            RecvHead::Struct(r) => r == s,
            RecvHead::Unknown => true,
            RecvHead::Other => false,
        }
    }
}
