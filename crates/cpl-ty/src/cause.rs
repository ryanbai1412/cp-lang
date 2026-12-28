//! [`Cause`]: why a type is [`Ty::Error`] (plan/next/design/check.md 4.1).
use crate::ty::Ty;

impl Ty {
    /// Whether this is [`Ty::Error`], whatever its cause.
    pub fn is_error(&self) -> bool {
        matches!(self, Ty::Error(_))
    }
}

/// Why a type is [`Ty::Error`]. Provenance only: `Eq`, `Hash` and `Ord` ignore it, so two errors
/// are the same type whatever their causes.
#[derive(Clone, Copy, Debug)]
pub enum Cause {
    /// Not classified yet (check.md 8, K3a): each site gets its cause in K3b.
    Pending,
}

impl PartialEq for Cause {
    fn eq(&self, _: &Cause) -> bool {
        true
    }
}
impl Eq for Cause {}
impl std::hash::Hash for Cause {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}
