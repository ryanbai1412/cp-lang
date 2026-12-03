//! What the syntax says at a cursor where no name is written (editor/features/complete.md).
use cpl_syntax::{NodeKind, SyntaxToken, TokenKind};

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
