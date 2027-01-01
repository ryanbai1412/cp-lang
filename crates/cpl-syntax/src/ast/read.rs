//! How a view reads its node: its children and its own tokens, trivia left out.

use super::AstNode;
use crate::file::NodeKind;
use crate::grammar::{contextual, Contextual};
use crate::token::TokenKind;
use crate::tree::{SyntaxElement, SyntaxNode, SyntaxToken};

pub(super) fn child<N: AstNode>(node: &SyntaxNode) -> Option<N> {
    node.children().find_map(N::cast)
}

pub(super) fn children<'a, N: AstNode + 'a>(node: &'a SyntaxNode) -> impl Iterator<Item = N> + 'a {
    node.children().filter_map(N::cast)
}

/// `node`'s own tokens, trivia left out.
pub(super) fn own_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + '_ {
    node.children_with_tokens().filter_map(|e| match e {
        SyntaxElement::Token(t) => (!t.kind().is_trivia()).then_some(t),
        SyntaxElement::Node(_) => None,
    })
}

pub(super) fn own_token(node: &SyntaxNode, kind: TokenKind) -> Option<SyntaxToken> {
    own_tokens(node).find(|t| t.kind() == kind)
}

pub(super) fn has(node: &SyntaxNode, kind: TokenKind) -> bool {
    own_token(node, kind).is_some()
}

/// Whether `t` is contextual `word` read as a keyword: a `Word` token, never a name spelled so.
pub(super) fn is_word(t: &SyntaxToken, word: Contextual) -> bool {
    t.kind() == TokenKind::Word && contextual(t.text()) == Some(word)
}

/// The first `N` child after `node`'s own `kind` token.
pub(super) fn after<N: AstNode>(node: &SyntaxNode, kind: TokenKind) -> Option<N> {
    let at = own_token(node, kind)?.span().end;
    node.children()
        .filter(|n| n.span().start >= at)
        .find_map(N::cast)
}

/// The first `N` child before `node`'s own `kind` token, or anywhere when
/// there is no such token.
pub(super) fn before<N: AstNode>(node: &SyntaxNode, kind: TokenKind) -> Option<N> {
    let end = own_token(node, kind).map_or(u32::MAX, |t| t.span().start);
    node.children()
        .take_while(|n| n.span().start < end)
        .find_map(N::cast)
}

/// The `Ident` of `node`'s `Name` child: `None` when the name is missing.
pub(super) fn name_of(node: &SyntaxNode) -> Option<SyntaxToken> {
    names_in(node).next()
}

/// The `Ident` of each of `node`'s `Name` children.
pub(super) fn names_in(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + '_ {
    node.children()
        .filter(|n| n.kind() == NodeKind::Name)
        .filter_map(|n| n.tokens().find(|t| t.kind() == TokenKind::Ident))
}

impl super::Arg {
    /// The `mut` mark of `f(mut x)`, and whether it is C's `&` of `f(&x)`, which the parser
    /// reads as one (R05.2.3).
    pub fn mark(&self) -> Option<(cpl_diag::Span, bool)> {
        let t = own_tokens(&self.0).find(|t| t.kind() == TokenKind::Mut)?;
        Some((t.span(), t.text() == "&"))
    }
}

/// Whether the source never closes `node`: its closer is missing, or one the lexer supplied.
fn unclosed(node: &SyntaxNode, closers: &[TokenKind]) -> bool {
    !own_tokens(node)
        .last()
        .is_some_and(|t| closers.contains(&t.kind()) && !t.span().is_empty())
}

impl super::ArgList {
    pub fn unclosed(&self) -> bool {
        unclosed(&self.0, &[TokenKind::RParen, TokenKind::RBrace])
    }
}

impl super::FnDecl {
    /// Where its parameters run unclosed into the body: the result is cut off unwritten too.
    pub fn cut_ret(&self) -> Option<cpl_diag::Span> {
        let ps = self
            .params()
            .filter(|p| unclosed(&p.0, &[TokenKind::RParen]))?;
        self.ret().is_none().then(|| ps.0.span())
    }
}

impl super::ListExpr {
    pub fn unclosed(&self) -> bool {
        unclosed(&self.0, &[TokenKind::RBracket])
    }
}

impl super::IndexExpr {
    /// Its brackets are its index list's own.
    pub fn unclosed(&self) -> bool {
        super::child::<super::IndexList>(&self.0)
            .is_none_or(|l| unclosed(&l.0, &[TokenKind::RBracket]))
    }
}

impl super::CompExpr {
    pub fn unclosed(&self) -> bool {
        unclosed(&self.0, &[TokenKind::RBracket])
    }
}

impl super::IntrinsicExpr {
    /// Both foreign body forms have a string argument, but only one names a table entry.
    pub fn is_cpp(&self) -> bool {
        own_tokens(&self.0).any(|t| is_word(&t, Contextual::Cpp))
    }

    /// The complete foreign body. Braces here belong to C++, not interpolation.
    pub fn cpp_body(&self) -> Option<String> {
        let token = own_token(&self.0, TokenKind::Str).filter(|_| self.is_cpp())?;
        let text = token.text().strip_prefix('"')?.strip_suffix('"')?;
        Some(crate::literal::unescape(text))
    }

    /// A bare identifier (including an intrinsic id) is not a statement.
    /// Leave validation of the C++ itself to the native compiler.
    pub fn has_cpp_body(&self, unit: bool) -> bool {
        self.cpp_body().is_some_and(|body| {
            let body = body.trim();
            if body.is_empty() {
                return unit;
            }
            !body.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
    }

    /// The string literal naming the intrinsic: `"dom_count"` in
    /// `@intrinsic("dom_count")`.
    pub fn id(&self) -> Option<SyntaxToken> {
        own_token(&self.0, TokenKind::Str).filter(|_| !self.is_cpp())
    }
}

impl super::Decorator {
    /// The target of `@alt(program, ...)` is a contextual word, not a callee.
    pub fn targets_program(&self) -> bool {
        let Some(super::Expr::Name(target)) = self
            .args()
            .and_then(|args| args.args().next())
            .and_then(|a| a.value())
        else {
            return false;
        };
        target.ident().is_some_and(|t| t.text() == "program")
    }
}
