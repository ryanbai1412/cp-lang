//! [`Cause`]: why a type is [`Ty::Error`] (plan/next/design/check.md 4.1).
use crate::ty::Ty;
use cpl_base::ids::{ItemId, SourceId};

impl Ty {
    /// Whether this is [`Ty::Error`], whatever its cause.
    pub fn is_error(&self) -> bool {
        matches!(self, Ty::Error(_))
    }
}

/// Why a type is [`Ty::Error`]. Provenance only: `Eq`, `Hash` and `Ord` ignore it, so two errors
/// are the same type whatever their causes.
#[derive(Clone, Debug)]
pub enum Cause {
    /// A diagnostic said it: one in a body, or an item's own error.
    Said(DiagRef),
    /// The parser's error or missing node.
    Parse(SourceId),
    /// A variable nothing observed and nothing fixed (check.md 4.2), or an impl's parameter its
    /// head leaves open: silent.
    Unobserved(SourceId),
}
cpl_persist::persist!(
    enum Cause {
        Said(a),
        Parse(a),
        Unobserved(a),
    }
);

/// The `k`-th diagnostic of `item`'s `layer`. It may go stale when the item is rechecked, as
/// a cause is for navigation and ordering, never for correctness.
#[derive(Clone, Debug)]
pub struct DiagRef {
    pub item: ItemId,
    pub layer: Layer,
    pub k: u32,
}
cpl_persist::persist!(DiagRef { item, layer, k });

/// Which check of an item said a [`DiagRef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The item's own declaration.
    Items,
    /// A fn's or top-level statement's body.
    Body,
    /// Lowering's refusal of a body the check let through.
    Lower,
    /// What collecting declarations found misdeclared about the item, in the order it found.
    Decls,
}
cpl_persist::persist!(
    enum Layer {
        Items,
        Body,
        Lower,
        Decls,
    }
);

impl PartialEq for Cause {
    fn eq(&self, _: &Cause) -> bool {
        true
    }
}
impl Eq for Cause {}
impl std::hash::Hash for Cause {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}
