//! The green/red tree (rust-analyzer's design).
//!
//! A green node is immutable and position-free: its kind, its width and
//! its children, shared behind an `Arc`, so an unchanged subtree is reused
//! as is. A red node is a cursor over a green one that knows its parent and
//! its offset in the file, made on demand while walking.

use crate::file::NodeKind;
use crate::token::TokenKind;
use cpl_base::ids::NodeId;
use cpl_diag::Span;
use std::fmt;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GreenToken(Arc<GreenTokenData>);

#[derive(PartialEq, Eq, Hash)]
struct GreenTokenData {
    kind: TokenKind,
    text: Box<str>,
}

impl GreenToken {
    pub fn new(kind: TokenKind, text: &str) -> GreenToken {
        GreenToken(Arc::new(GreenTokenData {
            kind,
            text: text.into(),
        }))
    }

    pub fn kind(&self) -> TokenKind {
        self.0.kind
    }

    pub fn text(&self) -> &str {
        &self.0.text
    }

    pub fn width(&self) -> u32 {
        self.0.text.len() as u32
    }
}

impl fmt::Debug for GreenToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} {:?}", self.kind(), self.text())
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum GreenElement {
    Node(GreenNode),
    Token(GreenToken),
}

impl GreenElement {
    fn width(&self) -> u32 {
        match self {
            GreenElement::Node(n) => n.width(),
            GreenElement::Token(t) => t.width(),
        }
    }

    /// How many ids it and what is under it take: trivia take none.
    fn size(&self) -> u32 {
        match self {
            GreenElement::Node(n) => n.0.size,
            GreenElement::Token(t) => u32::from(!t.kind().is_trivia()),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GreenNode(Arc<GreenNodeData>);

#[derive(PartialEq, Eq, Hash)]
struct GreenNodeData {
    kind: NodeKind,
    width: u32,
    /// Its own id and those of every node and non-trivia token under it.
    size: u32,
    children: Box<[GreenElement]>,
}

impl GreenNode {
    pub fn new(kind: NodeKind, children: Vec<GreenElement>) -> GreenNode {
        let width = children.iter().map(GreenElement::width).sum();
        let size = 1 + children.iter().map(GreenElement::size).sum::<u32>();
        GreenNode(Arc::new(GreenNodeData {
            kind,
            width,
            size,
            children: children.into(),
        }))
    }

    pub fn kind(&self) -> NodeKind {
        self.0.kind
    }

    pub fn width(&self) -> u32 {
        self.0.width
    }

    pub fn children(&self) -> &[GreenElement] {
        &self.0.children
    }

    /// Every token's text under it, in order, walked without making red nodes.
    fn write_text<W: fmt::Write>(&self, out: &mut W) -> fmt::Result {
        self.children().iter().try_for_each(|c| match c {
            GreenElement::Node(n) => n.write_text(out),
            GreenElement::Token(t) => out.write_str(t.text()),
        })
    }

    /// Each token under it from `at` on, by its start and text, walked without red nodes.
    fn each_token(&self, mut at: u32, f: &mut impl FnMut(u32, &str)) -> u32 {
        for c in self.children() {
            match c {
                GreenElement::Node(n) => at = n.each_token(at, f),
                GreenElement::Token(t) => {
                    f(at, t.text());
                    at += t.width();
                }
            }
        }
        at
    }

    /// Whether it or a node under it has a kind `pick` takes.
    fn any_node(&self, pick: &impl Fn(NodeKind) -> bool) -> bool {
        pick(self.kind())
            || (self.children().iter())
                .any(|c| matches!(c, GreenElement::Node(n) if n.any_node(pick)))
    }
}

impl fmt::Debug for GreenNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(&format!("{:?}", self.kind()))
            .field(&self.children())
            .finish()
    }
}

/// Builds a green tree from a preorder stream of starts, tokens and
/// finishes. A checkpoint lets a parser wrap what it already built in a
/// node it only now knows it needs, as a binary expression wraps its
/// left operand.
#[derive(Default)]
pub struct GreenBuilder {
    parents: Vec<(NodeKind, usize)>,
    children: Vec<GreenElement>,
}

#[derive(Clone, Copy, Debug)]
pub struct Checkpoint(usize);

impl GreenBuilder {
    pub fn start_node(&mut self, kind: NodeKind) {
        self.parents.push((kind, self.children.len()));
    }

    pub fn token(&mut self, kind: TokenKind, text: &str) {
        self.children
            .push(GreenElement::Token(GreenToken::new(kind, text)));
    }

    pub fn finish_node(&mut self) {
        let Some((kind, first)) = self.parents.pop() else {
            debug_assert!(false, "finish_node without start_node");
            return;
        };
        let children = self.children.split_off(first);
        self.children
            .push(GreenElement::Node(GreenNode::new(kind, children)));
    }

    /// Adds a node built apart, as an item parsed on its own.
    pub fn node(&mut self, node: GreenNode) {
        self.children.push(GreenElement::Node(node));
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint(self.children.len())
    }

    /// Starts a node whose first child is the one built at `checkpoint`.
    pub fn start_node_at(&mut self, checkpoint: Checkpoint, kind: NodeKind) {
        debug_assert!(self.parents.last().is_none_or(|p| p.1 <= checkpoint.0));
        self.parents.push((kind, checkpoint.0));
    }

    /// Gives the node finished last another kind: a construct whose kind
    /// is known only once it is read, as `(a)` against `(a,)`.
    pub(crate) fn relabel_last(&mut self, kind: NodeKind) {
        if let Some(GreenElement::Node(node)) = self.children.last_mut() {
            *node = GreenNode::new(kind, node.children().to_vec());
        }
    }

    /// The finished root: the one node left when every start has finished.
    pub fn finish(mut self) -> GreenNode {
        debug_assert!(self.parents.is_empty() && self.children.len() == 1);
        match self.children.pop() {
            Some(GreenElement::Node(n)) => n,
            _ => GreenNode::new(NodeKind::Error, Vec::new()),
        }
    }
}

/// A node of the red tree: a green node, where it sits, and its parent.
#[derive(Clone)]
pub struct SyntaxNode(Arc<NodeData>);

struct NodeData {
    green: GreenNode,
    parent: Option<SyntaxNode>,
    offset: u32,
    /// Its place among its parent's children, tokens included.
    index: u32,
    id: u32,
}

impl PartialEq for SyntaxNode {
    fn eq(&self, other: &SyntaxNode) -> bool {
        self.0.offset == other.0.offset && Arc::ptr_eq(&self.0.green.0, &other.0.green.0)
    }
}

impl Eq for SyntaxNode {}

impl std::hash::Hash for SyntaxNode {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.0.offset.hash(h);
        Arc::as_ptr(&self.0.green.0).hash(h);
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SyntaxToken {
    green: GreenToken,
    parent: SyntaxNode,
    offset: u32,
    index: u32,
    /// Its id if it is not trivia; a trivia token's is the next element's.
    id: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SyntaxElement {
    Node(SyntaxNode),
    Token(SyntaxToken),
}

impl SyntaxNode {
    pub fn new_root(green: GreenNode) -> SyntaxNode {
        SyntaxNode(Arc::new(NodeData {
            green,
            parent: None,
            offset: 0,
            index: 0,
            id: 0,
        }))
    }

    /// Its preorder place in its root's tree, counting nodes and tokens but not trivia: under
    /// an item's root, what keys it across edits, which a comment or a blank line never moves
    /// (check.md 3).
    pub fn id(&self) -> NodeId {
        NodeId(self.0.id)
    }

    /// The last id under it: its ids are `self.id()..=self.last_id()`.
    pub fn last_id(&self) -> NodeId {
        NodeId(self.0.id + self.0.green.0.size - 1)
    }

    /// The first and the last id of what lies wholly inside `span`: the outermost element
    /// starting there, and the last token ending there. `None` when nothing does.
    pub fn ids_within(&self, span: Span) -> Option<(NodeId, NodeId)> {
        let inside = |s: Span| span.start <= s.start && s.end <= span.end;
        let (mut first, mut last) = (None, None);
        let mut stack = vec![SyntaxElement::Node(self.clone())];
        while let Some(e) = stack.pop() {
            let (s, ids) = match &e {
                SyntaxElement::Token(t) => (t.span(), t.id().map(|i| (i, i))),
                SyntaxElement::Node(n) => (n.span(), Some((n.id(), n.last_id()))),
            };
            let Some((id, end)) = ids else { continue };
            if inside(s) && s.start < s.end {
                first = first.or(Some(id));
                last = last.max(Some(end));
            } else if let SyntaxElement::Node(n) = e {
                if s.start < span.end && span.start < s.end {
                    let at = stack.len();
                    stack.extend(n.children_with_tokens());
                    stack[at..].reverse();
                }
            }
        }
        first.zip(last)
    }

    /// The span of each id under it, itself first, in id order: entry `k` is id
    /// `self.id() + k`'s.
    pub fn id_spans(&self) -> Vec<Span> {
        let mut out = Vec::with_capacity(self.0.green.0.size as usize);
        let mut stack = vec![SyntaxElement::Node(self.clone())];
        while let Some(e) = stack.pop() {
            match e {
                SyntaxElement::Token(t) if t.kind().is_trivia() => {}
                SyntaxElement::Token(t) => out.push(t.span()),
                SyntaxElement::Node(n) => {
                    out.push(n.span());
                    let at = stack.len();
                    stack.extend(n.children_with_tokens());
                    stack[at..].reverse();
                }
            }
        }
        out
    }

    /// The node or non-trivia token under it (itself included) whose id is `id`.
    pub fn element(&self, id: NodeId) -> Option<SyntaxElement> {
        if id.0 == self.0.id {
            return Some(SyntaxElement::Node(self.clone()));
        }
        let child = (self.children_with_tokens()).find(|c| match c {
            SyntaxElement::Node(n) => n.0.id <= id.0 && id.0 < n.0.id + n.0.green.0.size,
            SyntaxElement::Token(t) => t.id == id.0 && !t.kind().is_trivia(),
        })?;
        match child {
            SyntaxElement::Node(n) => n.element(id),
            token => Some(token),
        }
    }

    pub fn green(&self) -> &GreenNode {
        &self.0.green
    }

    /// The same text at the same offset in its root, whichever parse made it: an unchanged
    /// item's node after an edit elsewhere, where `==` compares one parse's nodes.
    pub fn same_as(&self, other: &SyntaxNode) -> bool {
        self.0.offset == other.0.offset && self.0.green == other.0.green
    }

    /// A hash agreeing with [`SyntaxNode::same_as`]: where it sits and how wide it is.
    pub fn same_hash<H: std::hash::Hasher>(&self, h: &mut H) {
        use std::hash::Hash;
        self.0.offset.hash(h);
        self.0.green.width().hash(h);
    }

    pub fn kind(&self) -> NodeKind {
        self.0.green.kind()
    }

    /// The node's bytes in the file, trivia inside it included.
    pub fn span(&self) -> Span {
        Span::new(self.0.offset, self.0.offset + self.0.green.width())
    }

    pub fn parent(&self) -> Option<SyntaxNode> {
        self.0.parent.clone()
    }

    pub fn ancestors(&self) -> impl Iterator<Item = SyntaxNode> {
        std::iter::successors(Some(self.clone()), SyntaxNode::parent)
    }

    /// Its place among its parent's children, tokens included.
    pub fn index(&self) -> usize {
        self.0.index as usize
    }

    pub fn children_with_tokens(&self) -> impl Iterator<Item = SyntaxElement> + '_ {
        let mut offset = self.0.offset;
        let mut next = self.0.id + 1;
        self.0
            .green
            .children()
            .iter()
            .enumerate()
            .map(move |(index, child)| {
                let at = offset;
                let id = next;
                offset += child.width();
                next += child.size();
                match child {
                    GreenElement::Node(green) => {
                        SyntaxElement::Node(SyntaxNode(Arc::new(NodeData {
                            green: green.clone(),
                            parent: Some(self.clone()),
                            offset: at,
                            index: index as u32,
                            id,
                        })))
                    }
                    GreenElement::Token(green) => SyntaxElement::Token(SyntaxToken {
                        green: green.clone(),
                        parent: self.clone(),
                        offset: at,
                        index: index as u32,
                        id,
                    }),
                }
            })
    }

    /// Its child nodes, making no red token on the way.
    pub fn children(&self) -> impl Iterator<Item = SyntaxNode> + '_ {
        let mut offset = self.0.offset;
        let mut next = self.0.id + 1;
        (self.0.green.children().iter().enumerate()).filter_map(move |(index, child)| {
            let at = offset;
            let id = next;
            offset += child.width();
            next += child.size();
            let GreenElement::Node(green) = child else {
                return None;
            };
            Some(SyntaxNode(Arc::new(NodeData {
                green: green.clone(),
                parent: Some(self.clone()),
                offset: at,
                index: index as u32,
                id,
            })))
        })
    }

    /// Whether the parser could not read some of the node: it holds a `Missing` or `Error` node,
    /// whose diagnostic the parser already said.
    pub fn is_unread(&self) -> bool {
        (self.0.green).any_node(&|k| matches!(k, NodeKind::Missing | NodeKind::Error))
    }

    /// The node and every node under it, in preorder.
    pub fn descendants(&self) -> impl Iterator<Item = SyntaxNode> {
        let mut stack = vec![self.clone()];
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            let at = stack.len();
            stack.extend(node.children());
            stack[at..].reverse();
            Some(node)
        })
    }

    /// Every token under the node, trivia included, in order.
    pub fn tokens(&self) -> impl Iterator<Item = SyntaxToken> {
        let mut stack = vec![SyntaxElement::Node(self.clone())];
        std::iter::from_fn(move || loop {
            match stack.pop()? {
                SyntaxElement::Token(t) => return Some(t),
                SyntaxElement::Node(n) => {
                    let at = stack.len();
                    stack.extend(n.children_with_tokens());
                    stack[at..].reverse();
                }
            }
        })
    }

    /// Every token under the node, trivia included, in order: each one's start and text,
    /// cheaper than [`SyntaxNode::tokens`] where the text is all that is read.
    pub fn each_token(&self, mut f: impl FnMut(u32, &str)) {
        self.0.green.each_token(self.0.offset, &mut f);
    }

    /// The node's text: every byte of it, trivia included.
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.0.green.width() as usize);
        let _ = self.0.green.write_text(&mut out);
        out
    }
}

impl fmt::Debug for SyntaxNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}@{:?}", self.kind(), self.span())
    }
}

impl fmt::Display for SyntaxNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.green.write_text(f)
    }
}

impl SyntaxToken {
    pub fn kind(&self) -> TokenKind {
        self.green.kind()
    }

    pub fn text(&self) -> &str {
        self.green.text()
    }

    pub fn span(&self) -> Span {
        Span::new(self.offset, self.offset + self.green.width())
    }

    /// Its id ([`SyntaxNode::id`]); trivia has none.
    pub fn id(&self) -> Option<NodeId> {
        (!self.kind().is_trivia()).then_some(NodeId(self.id))
    }

    pub fn parent(&self) -> SyntaxNode {
        self.parent.clone()
    }

    /// Its place among its parent's children, nodes included.
    pub fn index(&self) -> usize {
        self.index as usize
    }
}

impl fmt::Debug for SyntaxToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}@{:?} {:?}", self.kind(), self.span(), self.text())
    }
}
