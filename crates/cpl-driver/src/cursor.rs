//! What the syntax says at a cursor: whether a value may go where no name is written, and
//! whether a type goes there (editor/features/complete.md).
use cpl_diag::Span;
use cpl_syntax::{NodeKind, SyntaxNode, SyntaxToken, TokenKind};

/// Whether a value may go at byte `at` of `text` with nothing written there: just after the `(`
/// or `,` of a call's arguments, or the opening bracket or `,` of a list, tuple or parenthesis,
/// with only blanks between.
pub fn value_may_start(text: &str, at: u32) -> bool {
    let file = cpl_syntax::parse(text);
    let written = |t: &SyntaxToken| !t.kind().is_trivia() && !t.text().trim().is_empty();
    let before = (file.root.tokens())
        .take_while(|t| t.span().end <= at)
        .filter(written)
        .last();
    let Some(before) = before else {
        return false;
    };
    let gap = text.get(before.span().end as usize..at as usize);
    let opens = matches!(
        before.kind(),
        TokenKind::LParen | TokenKind::LBracket | TokenKind::Comma
    );
    let holds = matches!(
        before.parent().kind(),
        NodeKind::ArgList | NodeKind::ListExpr | NodeKind::TupleExpr | NodeKind::ParenExpr
    );
    gap.is_some_and(|g| g.trim().is_empty()) && opens && holds
}

/// What a type position takes: any type, or a trait in a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeSlot {
    Type,
    Bound,
}

/// A type position at a cursor: what it takes, the name written there so far, and the type
/// parameters of the declarations around it, innermost first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeAt {
    pub slot: TypeSlot,
    pub range: Span,
    pub generics: Vec<String>,
}

/// The type position at byte `at` of `text`: in the first name of a written type (`Fo` of
/// `x: Fo`, never `B` of `a.B`), or with only blanks after a token a type follows (`x: `,
/// `-> `, `List<`, `?`, a bound's `T: ` or `+ `, `impl `, `for `).
pub fn type_at(text: &str, at: u32) -> Option<TypeAt> {
    let file = cpl_syntax::parse(text);
    let touches = |t: &SyntaxToken| t.span().start <= at && at <= t.span().end;
    let touching = (file.root.tokens()).find(|t| t.kind() == TokenKind::Ident && touches(t));
    let (slot, range, from) = match touching {
        Some(t) => {
            let path = t.parent();
            let first = path.tokens().find(written).map(|f| f.span());
            if path.kind() != NodeKind::PathType || first != Some(t.span()) {
                return None;
            }
            let bound = path.parent().is_some_and(|b| b.kind() == NodeKind::Bound);
            let slot = if bound {
                TypeSlot::Bound
            } else {
                TypeSlot::Type
            };
            (slot, Span::new(t.span().start, at), path)
        }
        None => {
            let before = (file.root.tokens())
                .take_while(|t| t.span().end <= at)
                .filter(written)
                .last()?;
            let gap = text.get(before.span().end as usize..at as usize)?;
            if !gap.trim().is_empty() {
                return None;
            }
            (follows(&before)?, Span::new(at, at), before.parent())
        }
    };
    Some(TypeAt {
        slot,
        range,
        generics: generics(&from),
    })
}

fn written(t: &SyntaxToken) -> bool {
    !t.kind().is_trivia() && !t.text().trim().is_empty()
}

/// What follows token `t` when it ends a declaration's text so far, if a type does.
fn follows(t: &SyntaxToken) -> Option<TypeSlot> {
    use NodeKind as N;
    use TokenKind as T;
    let at = (t.kind(), t.parent().kind());
    let ty = matches!(
        at,
        (T::Colon, N::Param | N::LetStmt | N::FieldDecl)
            | (T::Arrow, N::RetType)
            | (T::Lt | T::Comma, N::GenericArgs)
            | (T::Question, N::OptionalType)
            | (T::For, N::ImplDecl)
    );
    let bound = matches!(
        at,
        (T::Colon, N::GenericParam) | (T::Plus, N::Bound) | (T::Impl, N::ImplDecl)
    );
    match (ty, bound) {
        (true, _) => Some(TypeSlot::Type),
        (false, true) => Some(TypeSlot::Bound),
        (false, false) => None,
    }
}

/// The type parameters `fn f<T>`, `struct S<T>` and `impl<T>` declare around `node`, innermost
/// first, each once.
fn generics(node: &SyntaxNode) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for decl in node.ancestors() {
        let params = decl
            .children()
            .filter(|c| c.kind() == NodeKind::GenericParams);
        let names = (params.flat_map(|ps| ps.children().collect::<Vec<_>>()))
            .filter(|p| p.kind() == NodeKind::GenericParam)
            .filter_map(|p| p.children().find(|n| n.kind() == NodeKind::Name))
            .filter_map(|n| n.tokens().find(|t| t.kind() == TokenKind::Ident));
        for n in names {
            if !out.iter().any(|o| o == n.text()) {
                out.push(n.text().to_string());
            }
        }
    }
    out
}
