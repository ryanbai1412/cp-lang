//! Item-relative syntax: a decl names a node by its item and its id there (`NodeRef`), and a
//! reader finds it in that item's tree, so a decl holds no tree and moving an item changes none.
use std::collections::BTreeMap;
use std::sync::Arc;

use cpl_base::ids::{ItemId, NodeId, NodeRef};
use cpl_syntax::ast::AstNode;
use cpl_syntax::{SyntaxElement, SyntaxNode};

use crate::views::Bodies;

/// Node `n` of item `item`'s tree, by its id there.
pub(crate) fn node_ref(item: &ItemId, n: &impl AstNode) -> NodeRef {
    NodeRef {
        item: item.clone(),
        node: n.syntax().id(),
    }
}

/// `n`, if there is one, by its id in item `item`'s tree.
pub(crate) fn refs<N: AstNode>(item: &ItemId, n: Option<N>) -> Option<NodeRef> {
    n.map(|n| node_ref(item, &n))
}

/// Each of `ns` that there is, by its id in item `item`'s tree.
pub(crate) fn refs_all<N: AstNode>(
    item: &ItemId,
    ns: impl IntoIterator<Item = Option<N>>,
) -> Vec<Option<NodeRef>> {
    ns.into_iter().map(|n| refs(item, n)).collect()
}

/// The node with id `at` in `root`, an item's tree.
pub fn node_in(root: &SyntaxNode, at: NodeId) -> Option<SyntaxNode> {
    match root.element(at)? {
        SyntaxElement::Node(n) => Some(n),
        SyntaxElement::Token(_) => None,
    }
}

/// `n` read as an `N`.
pub fn cast<N: AstNode>(n: Option<SyntaxNode>) -> Option<N> {
    n.and_then(N::cast)
}

/// The `N` `at` names, read from its item's tree.
pub fn ast_at<N: AstNode>(bodies: &dyn Bodies, at: &NodeRef) -> Option<N> {
    cast(bodies.node(at))
}

/// The `N` `at` names, if there is one.
pub fn ast_of<N: AstNode>(bodies: &dyn Bodies, at: Option<&NodeRef>) -> Option<N> {
    ast_at(bodies, at?)
}

/// The trees of the items whose consts and aliases `Decls` reads while it builds: a bridge to
/// the `item` query, never persisted, deleted with `Decls` (items.md I7).
#[derive(Clone, Default)]
pub(crate) struct Syntax(Arc<BTreeMap<ItemId, SyntaxNode>>);

/// Equal when each item's tree has the same text and shape: a tree parsed again is the same.
impl PartialEq for Syntax {
    fn eq(&self, other: &Syntax) -> bool {
        let same = |(i, n): (&ItemId, &SyntaxNode), (j, m): (&ItemId, &SyntaxNode)| {
            i == j && n.green() == m.green()
        };
        Arc::ptr_eq(&self.0, &other.0)
            || self.0.len() == other.0.len()
                && self.0.iter().zip(other.0.iter()).all(|(a, b)| same(a, b))
    }
}

impl Syntax {
    pub(crate) fn node(&self, at: &NodeRef) -> Option<SyntaxNode> {
        node_in(self.0.get(&at.item)?, at.node)
    }
    /// `n`'s ref in item `item`, keeping that item's tree to read it by.
    pub(crate) fn refer(&mut self, item: &ItemId, n: &impl AstNode) -> NodeRef {
        let mut root = n.syntax().clone();
        while let Some(p) = root.parent() {
            root = p;
        }
        Arc::make_mut(&mut self.0).insert(item.clone(), root);
        node_ref(item, n)
    }
    pub(crate) fn merged<'a>(parts: impl IntoIterator<Item = &'a Syntax>) -> Syntax {
        let mut s = Syntax::default();
        for p in parts {
            Arc::make_mut(&mut s.0).extend(p.0.iter().map(|(i, n)| (i.clone(), n.clone())));
        }
        s
    }
}
