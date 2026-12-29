//! `resolve(item)`: what an item's text decides of its names with no types (check.md §6.5,
//! K7a). Built beside the body's recording, which it must agree with until it replaces it.

use cpl_base::ids::NodeId;
use cpl_syntax::tree::SyntaxNode;

/// What scope alone says of an item's name tokens: each read of a local and the binder it
/// meets, by item-relative node id, in source order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameFacts {
    pub locals: Vec<(NodeId, NodeId)>,
}

/// The name facts of the item whose syntax is `root`.
pub fn resolve(root: &SyntaxNode) -> NameFacts {
    let locals = (cpl_syntax::scope::meets(root).into_iter())
        .filter_map(|m| Some((m.read.id()?, m.binder.id()?)))
        .collect();
    NameFacts { locals }
}
