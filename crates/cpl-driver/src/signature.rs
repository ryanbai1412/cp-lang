//! What the syntax says of a call at a cursor, for signature help
//! (editor/features/signature.md §1): the innermost call whose argument list holds it.
use cpl_diag::Span;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{SyntaxElement, TokenKind};

/// The innermost call whose argument list holds a cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallAt {
    /// The callee's name token: `f` of `f(`, `m` of `x.m(`.
    pub callee: Span,
    /// `x.m(..)`: the receiver is the fn's first parameter, written before the `(`.
    pub method: bool,
    /// Which written argument holds the cursor: the top-level commas before it.
    pub arg: usize,
    /// That argument's label, `by` of `f(by: 2)`.
    pub label: Option<String>,
}

/// The innermost call at byte `at` of `text` whose argument list holds it: between its `(` and
/// its `)`, or, when it has no `)`, after the `(` on its last line, or on a blank line after it
/// when it ends in `(` or `,`, which want an argument after them.
pub fn call_at(text: &str, at: u32) -> Option<CallAt> {
    let file = cpl_syntax::parse(text);
    let holds = |c: &ast::CallExpr| {
        let Some(args) = c.args() else {
            return false;
        };
        // A `)` the lexer adds to close a bracket at the end of a line is not written.
        let written = |k: TokenKind| {
            let tokens = args.syntax().children_with_tokens();
            let mut own = tokens.filter_map(token);
            own.find(|t| t.kind() == k && !t.span().is_empty())
                .map(|t| t.span())
        };
        let (Some(open), close) = (written(TokenKind::LParen), written(TokenKind::RParen)) else {
            return false;
        };
        let end = close.map_or(args.syntax().span().end, |c| c.start);
        let wants = (args.syntax().tokens())
            .filter(|t| !t.kind().is_trivia() && !t.span().is_empty())
            .last()
            .is_some_and(|t| matches!(t.kind(), TokenKind::LParen | TokenKind::Comma));
        let gap = text.get(end as usize..at as usize);
        let rest = text
            .get(at as usize..)
            .and_then(|r| r.lines().next())
            .unwrap_or("");
        let later = wants && rest.trim().is_empty();
        let blank = gap.is_some_and(|g| g.trim().is_empty() && (later || !g.contains('\n')));
        open.end <= at && (at <= end || (close.is_none() && blank))
    };
    let call = (file.root.descendants().filter_map(ast::CallExpr::cast))
        .filter(holds)
        .last()?;
    let (callee, method) = callee_name(call.callee()?)?;
    let callee = callee.span();
    let args = call.args()?;
    let tokens = args.syntax().children_with_tokens().filter_map(token);
    let arg = tokens
        .filter(|t| t.kind() == TokenKind::Comma && t.span().end <= at)
        .count();
    let label = (args.args().nth(arg))
        .and_then(|a| a.label())
        .map(|t| t.text().to_string());
    Some(CallAt {
        callee,
        method,
        arg,
        label,
    })
}

/// The name token a call's callee is written with, and whether it is a method's (`x.m`); `None`
/// for a callee no name writes (a lambda, an index).
fn callee_name(e: ast::Expr) -> Option<(cpl_syntax::SyntaxToken, bool)> {
    if let ast::Expr::Generic(g) = &e {
        return callee_name(g.base()?);
    }
    if let ast::Expr::Name(n) = &e {
        return Some((n.ident()?, false));
    }
    let ast::Expr::Field(f) = &e else {
        return None;
    };
    Some((f.name()?, true))
}

/// A parameter of a shown signature: where it is in the label, and how a call passes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamAt {
    pub span: Span,
    pub is_self: bool,
    /// After the `;`: passed by label only (R06.1.4).
    pub named_only: bool,
}

impl ParamAt {
    fn field(span: Span) -> ParamAt {
        ParamAt {
            span,
            is_self: false,
            named_only: false,
        }
    }
}

/// What a call shows of its callee from the callee's head written on one line, as hover shows it:
/// a fn's (`fn f(a: Int) -> Int = a`) up to its body, and where each parameter is in that, `self`
/// included, with whether it is `self`; a struct's (`struct P(x: Int)`) whole, its fields being
/// its constructor's parameters; a variant's (`E.V(x: Int)`) whole, its payload's fields being
/// its parameters. `None` for any other head.
pub fn call_signature(head: &str) -> Option<(String, Vec<ParamAt>)> {
    let file = cpl_syntax::parse(head);
    let Some(f) = file.root.descendants().find_map(ast::FnDecl::cast) else {
        let label = head.trim_end();
        let Some(s) = file.root.descendants().find_map(ast::StructDecl::cast) else {
            let call = file.root.descendants().find_map(ast::CallExpr::cast)?;
            let args = call.args()?;
            let fields = (args.args())
                .map(|a| ParamAt::field(a.syntax().span()))
                .collect();
            return Some((label.to_string(), fields));
        };
        let fields = s
            .fields()
            .into_iter()
            .map(|f| ParamAt::field(f.syntax().span()));
        let fields = fields
            .filter(|p| p.span.end as usize <= label.len())
            .collect();
        return Some((label.to_string(), fields));
    };
    let end = (f.signature_span().end as usize).min(head.len());
    let label = head.get(..end)?.trim_end();
    let params = f.params();
    let spans = (params.iter().flat_map(|p| p.params())).map(|p| ParamAt {
        span: p.syntax().span(),
        is_self: p.is_self(),
        named_only: p.is_named_only(),
    });
    let params = spans
        .filter(|p| p.span.end as usize <= label.len())
        .collect();
    Some((label.to_string(), params))
}

fn token(e: SyntaxElement) -> Option<cpl_syntax::SyntaxToken> {
    let SyntaxElement::Token(t) = e else {
        return None;
    };
    Some(t)
}
