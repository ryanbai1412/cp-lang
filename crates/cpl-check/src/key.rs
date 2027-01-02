//! What a body is kept under across edits and compiles.

use super::*;

/// A body by where it is written, never by the `FnId` naming it in one compile: what its
/// checked copies are kept under across edits, and the per-body store's key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BodyKey {
    /// The fn's item and its place among the fns that item writes (`FnDecl::at`).
    pub fn_: ItemKey,
    /// The contexts it is checked under, in their keys' order.
    pub frames: Vec<CtxSetting>,
    /// The checks a `uses checks` body is checked under where its caller's differ from the
    /// build's (R09.1.3), else `None`.
    pub checks: Option<Keeps>,
    /// Where the impl is written that a trait's default method is checked for. A place, not
    /// an `ImplId`: an impl a body writes has none, and a place is relative to its item.
    pub at_impl: Option<SourceId>,
}

impl BodyKey {
    /// The fn whose body it is in this compile: the one use of its `FnId`.
    pub fn fn_id(&self, items: &dyn Items) -> Option<FnId> {
        items
            .fns_of(&self.fn_.item)
            .get(self.fn_.at as usize)
            .copied()
    }
}

/// The key of fn `d`'s own body, checked under no context.
pub fn body_key(d: &decls::FnDecl) -> BodyKey {
    BodyKey {
        fn_: ItemKey {
            item: d.item.clone(),
            at: d.at,
        },
        frames: Vec::new(),
        checks: None,
        at_impl: None,
    }
}

/// A copy is interned for the lifetime of the database. Its body key names
/// the values, but checking a setting also reads its expression in the item
/// that wrote it. Include that syntax and its relative sites so a new root
/// or an edit cannot inherit another setting's locations. The caller and
/// absolute line numbers play no part. Zero names the generic body.
pub(super) fn copy_of(key: &BodyKey, frames: &[CtxFrame], passed: &[usize]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = cpl_base::ids::StableHasher::new(0);
    key.hash(&mut h);
    if !passed.is_empty() {
        passed.hash(&mut h);
    }
    for frame in frames {
        (&frame.item, &frame.value).hash(&mut h);
    }
    h.finish().max(1)
}
