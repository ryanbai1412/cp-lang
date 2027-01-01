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
pub fn call_at(tree: &crate::cursor::Tree, text: &str, at: u32) -> Option<CallAt> {
    enclosing_call(tree, text, at).map(|(call, _)| call)
}

fn enclosing_call(
    tree: &crate::cursor::Tree,
    text: &str,
    at: u32,
) -> Option<(CallAt, ast::ArgList)> {
    let root = &tree.0;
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
    let call = (root.descendants().filter_map(ast::CallExpr::cast))
        .filter(holds)
        .last()?;
    let (callee, method) = callee_name(call.callee()?)?;
    let callee = callee.span();
    let args = call.args()?;
    // Check only below the innermost call: a call made *inside* a closure
    // still owns its arguments, even when the closure itself is unfinished.
    if args
        .syntax()
        .descendants()
        .filter_map(ast::LambdaExpr::cast)
        .any(|lambda| in_lambda_body(&lambda, text, at))
    {
        return None;
    }
    let tokens = args.syntax().children_with_tokens().filter_map(token);
    let arg = tokens
        .filter(|t| t.kind() == TokenKind::Comma && t.span().end <= at)
        .count();
    let label = (args.args().nth(arg))
        .and_then(|a| a.label())
        .map(|t| t.text().to_string());
    Some((
        CallAt {
            callee,
            method,
            arg,
            label,
        },
        args,
    ))
}

/// Only the start of an argument can take a label. Look at the call's own
/// delimiters so a comma inside a tuple or lambda never opens the outer list.
pub(crate) fn argument_labels(
    tree: &crate::Tree,
    text: &str,
    names: &[cpl_driver::host::Indexed],
    range: Span,
) -> Vec<(String, String)> {
    let mut labels = Vec::new();
    // A suffix or an existing colon would leave a broken label after insertion.
    if text.get(range.end as usize..).is_none_or(|rest| {
        rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
            || rest.trim_start().starts_with(':')
    }) {
        return labels;
    }
    let Some((call, args)) = enclosing_call(tree, text, range.end) else {
        return labels;
    };
    let delimiter = args
        .syntax()
        .children_with_tokens()
        .filter_map(token)
        .filter(|t| {
            matches!(t.kind(), TokenKind::Comma | TokenKind::LParen) && t.span().end <= range.start
        })
        .last();
    let Some(start) = delimiter.map(|t| t.span().end) else {
        return labels;
    };
    if !text
        .get(start as usize..range.start as usize)
        .is_some_and(|s| s.trim().is_empty())
    {
        return labels;
    }
    let Some(callee) = names.iter().find(|n| n.at == call.callee) else {
        return labels;
    };
    let used: std::collections::BTreeSet<_> = args
        .args()
        .filter_map(|a| a.label())
        .map(|t| t.text().to_owned())
        .collect();
    let positional = args
        .args()
        .take(call.arg)
        .filter(|a| a.label().is_none())
        .count();
    let others = callee.overloads.iter().flat_map(|o| o.iter());
    let mut seen = std::collections::BTreeSet::new();
    for shown in callee.shown.iter().chain(others) {
        let Some(head) = call_signature(&shown.title) else {
            continue;
        };
        let params = head.written(call.method);
        if !used
            .iter()
            .all(|u| params.iter().any(|p| head.name(p) == Some(u.as_str())))
        {
            continue;
        }
        for p in params.iter().skip(positional) {
            let Some(name) = head.name(p) else { continue };
            if p.rest
                || p.is_self
                || name == "_"
                || used.contains(name)
                || !seen.insert(name.to_owned())
            {
                continue;
            }
            let detail = &head.label[p.span.start as usize..p.span.end as usize];
            labels.push((format!("{name}:"), detail.to_owned()));
        }
    }
    labels
}

fn in_lambda_body(lambda: &ast::LambdaExpr, text: &str, at: u32) -> bool {
    let node = lambda.syntax();
    let span = node.span();
    // Blank lines after the last statement (or an empty `=>`) can fall
    // outside the node. Don't cross a comma or a closing delimiter.
    if at < span.start
        || (at > span.end
            && !text
                .get(span.end as usize..at as usize)
                .is_some_and(|gap| gap.trim().is_empty()))
    {
        return false;
    }
    node.children_with_tokens()
        .filter_map(token)
        .find(|t| t.kind() == TokenKind::FatArrow)
        .and_then(|arrow| text.get(arrow.span().end as usize..at as usize))
        .is_some_and(|body| body.contains('\n'))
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
    /// The spelling a caller uses, including an explicit outer label.
    pub label: Option<Span>,
    pub is_self: bool,
    /// After the `;`: passed by label only (R06.1.4).
    pub named_only: bool,
    /// `..xs: Ts`: takes every positional argument from here on.
    pub rest: bool,
}

impl ParamAt {
    fn field(span: Span, name: Option<cpl_syntax::SyntaxToken>) -> ParamAt {
        ParamAt {
            span,
            label: name.map(|t| t.span()),
            is_self: false,
            named_only: false,
            rest: false,
        }
    }
}

/// What a call shows of its callee: the label, and where each parameter is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallHead {
    pub label: String,
    pub params: Vec<ParamAt>,
    /// The label writes the parameters the call takes. A struct declared as a block, or a type
    /// a call converts a value to (R07.8.1), writes none, so says nothing of what its call takes.
    pub listed: bool,
}

impl CallHead {
    pub(crate) fn written(&self, method: bool) -> &[ParamAt] {
        let skip = usize::from(method && self.params.first().is_some_and(|p| p.is_self));
        &self.params[skip..]
    }

    pub(crate) fn name(&self, param: &ParamAt) -> Option<&str> {
        let s = param.label?;
        self.label.get(s.start as usize..s.end as usize)
    }
}

/// What a call shows of its callee from the callee's head written on one line, as hover shows it:
/// a fn's (`fn f(a: Int) -> Int = a`) up to its body, and where each parameter is in that, `self`
/// included, with whether it is `self`; a struct's (`struct P(x: Int)`) whole, its fields being
/// its constructor's parameters; a variant's (`E.V(x: Int)`) whole, its payload's fields being
/// its parameters; a type's or domain's (`type Z = Mod<7>`, `type Int`, `domain V = 0..n`)
/// whole, which a call converts its value to. `None` for any other head.
pub fn call_signature(head: &str) -> Option<CallHead> {
    let root = cpl_syntax::tree(head);
    let label = head.trim_end();
    let unlisted = || CallHead {
        label: label.to_string(),
        params: Vec::new(),
        listed: false,
    };
    if let Some(f) = root.descendants().find_map(ast::FnDecl::cast) {
        let end = (f.signature_span().end as usize).min(head.len());
        let label = head.get(..end)?.trim_end();
        let params = f.params();
        let spans = (params.iter().flat_map(|p| p.params())).map(|p| ParamAt {
            span: p.syntax().span(),
            label: p.label().or_else(|| p.name()).map(|t| t.span()),
            is_self: p.is_self(),
            named_only: p.is_named_only(),
            rest: p.is_variadic(),
        });
        let params = spans
            .filter(|p| p.span.end as usize <= label.len())
            .collect();
        return Some(CallHead {
            label: label.to_string(),
            params,
            listed: true,
        });
    }
    if let Some(s) = root.descendants().find_map(ast::StructDecl::cast) {
        let fields: Vec<ParamAt> = (s.fields().into_iter())
            .map(|f| ParamAt::field(f.syntax().span(), f.name()))
            .filter(|p| p.span.end as usize <= label.len())
            .collect();
        return Some(CallHead {
            label: label.to_string(),
            listed: !fields.is_empty(),
            params: fields,
        });
    }
    let typed = |d: &ast::Decl| matches!(d, ast::Decl::TypeAlias(_) | ast::Decl::Domain(_));
    if root
        .descendants()
        .filter_map(ast::Decl::cast)
        .any(|d| typed(&d))
    {
        return Some(unlisted());
    }
    let call = root.descendants().find_map(ast::CallExpr::cast)?;
    let fields = (call.args()?.args())
        .map(|a| ParamAt::field(a.syntax().span(), a.label()))
        .collect();
    Some(CallHead {
        label: label.to_string(),
        params: fields,
        listed: true,
    })
}

fn token(e: SyntaxElement) -> Option<cpl_syntax::SyntaxToken> {
    let SyntaxElement::Token(t) = e else {
        return None;
    };
    Some(t)
}

/// Only rewrite the prefix through the first comma, leaving other arguments intact.
/// The declaration distinguishes a sequence fold from a local namesake or variadic min/max.
pub fn free_folds(
    tree: &crate::Tree,
    index: &cpl_driver::host::Index,
    text: &str,
) -> Vec<(Span, String)> {
    tree.0
        .descendants()
        .filter_map(ast::CallExpr::cast)
        .filter_map(|call| {
            let ast::Expr::Name(name) = call.callee()? else {
                return None;
            };
            let ident = name.ident()?;
            let at = ident.span();
            let i = index.names.partition_point(|n| n.at.start < at.start);
            let cpl_driver::host::DeclKey::Item(path) = index.names.get(i)?.decl.as_ref()? else {
                return None;
            };
            if index.names[i].at != at
                || path.module.as_ref() != "std.seq"
                || !matches!(
                    ident.text(),
                    "sum"
                        | "prod"
                        | "count"
                        | "all"
                        | "any"
                        | "find"
                        | "rfind"
                        | "min"
                        | "max"
                        | "fold"
                        | "reduce"
                        | "sort"
                        | "sorted"
                )
            {
                return None;
            }
            fold_prefix(&call, text, ident.text())
        })
        .collect()
}

fn fold_prefix(call: &ast::CallExpr, text: &str, name: &str) -> Option<(Span, String)> {
    use ast::Expr;
    let args = call.args()?;
    let first = args.args().next()?;
    let value = first.value()?;
    if first.label().is_some() || matches!(value, Expr::Generator(_)) {
        return None;
    }
    let span = value.syntax().span();
    let start = call.syntax().span().start;
    let before = text
        .get(start as usize..span.start as usize)?
        .strip_prefix(name)?
        .trim_start()
        .strip_prefix('(')?;
    if before.trim() != (if first.is_mut() { "mut" } else { "" }) {
        return None;
    }
    let mut end = span.end as usize;
    let tail = text.get(end..args.syntax().span().end as usize)?;
    if let Some(rest) = tail.trim_start().strip_prefix(',') {
        end += tail.len() - rest.trim_start().len();
    } else if tail.trim() != ")" {
        return None;
    }
    let src = text.get(span.start as usize..span.end as usize)?;
    let receiver = match value {
        Expr::Name(_)
        | Expr::Field(_)
        | Expr::Index(_)
        | Expr::Call(_)
        | Expr::List(_)
        | Expr::Paren(_) => src.to_owned(),
        _ => format!("({src})"),
    };
    Some((Span::new(start, end as u32), format!("{receiver}.{name}(")))
}

/// Explicit name arguments and record fields whose value is the label itself.
/// The second span is safe to delete for shorthand, leaving the colon intact.
pub fn repeated_labels(tree: &crate::Tree, text: &str) -> Vec<(Span, Span)> {
    tree.0
        .descendants()
        .filter_map(|node| {
            let (label, value) = if let Some(arg) = ast::Arg::cast(node.clone()) {
                if arg.is_mut() {
                    return None;
                }
                (arg.label()?, arg.value()?)
            } else {
                let field = ast::RecordField::cast(node)?;
                (field.name()?, field.value()?)
            };
            let ast::Expr::Name(name) = value else {
                return None;
            };
            let ident = name.ident()?;
            if ident.text() != label.text() {
                return None;
            }
            let gap = text.get(label.span().end as usize..ident.span().start as usize)?;
            // Only offer a deletion across whitespace, never a comment.
            let colon = gap.find(':')?;
            if gap.trim() != ":" {
                return None;
            }
            let start = label.span().end + colon as u32 + 1;
            Some((ident.span(), Span::new(start, ident.span().end)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(source: &str, expected: Option<&str>) {
        let at = source.find('|').unwrap();
        let text = source.replace('|', "");
        let tree = crate::Tree::new(cpl_syntax::tree(&text));
        let call = call_at(&tree, &text, at as u32);
        let name = call.map(|c| &text[c.callee.start as usize..c.callee.end as usize]);
        assert_eq!(name, expected, "{source}");
    }

    #[test]
    fn multiline_lambda_keeps_only_calls_inside_its_body() {
        check("xs.map((i, |x) =>\n    i + x\n)", Some("map"));
        check("xs.map(x => x + |1)", Some("map"));
        check("xs.map(x =>\n    |)", None);
        check("xs.map(x =>\n    |", None);
        check("xs.map(x =>\n    let d = |\n)", None);
        check("xs.map(x =>\n    let d = min(x, |2)\n    d\n)", Some("min"));
        check("xs.map(x =>\n    let d = min(x, 2)|\n    d\n)", None);
        check("xs.map(x =>\n    let d = min(x, 2)\n\n    |\n)", None);
        check("apply(x =>\n    x + 1\n, |2)", Some("apply"));
    }
}
