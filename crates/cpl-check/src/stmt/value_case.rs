//! A value named like a type (R01.6.3): a C++ constant `let N = 5` is made a `const` (the
//! `literal` habit); any other is renamed lowercase at each use (the `rename_values` habit).
use super::*;
use cpl_syntax::{NodeKind, SyntaxNode, TokenKind};

impl Infer<'_> {
    /// E0208 at `n`, the name a `let` or `var` binds to `v`, with the edit that makes it legal.
    pub(super) fn value_case(&mut self, n: &SyntaxToken, mutable: bool, v: &TExpr, span: Span) {
        let code = cpl_diag::codes::VALUE_NAME_CASE;
        let text = format!("a value's name starts lowercase, not `{}`", n.text());
        let mut msg = Msg::verdict(code, text);
        let stmt = n
            .parent()
            .ancestors()
            .find(|a| a.kind() == NodeKind::LetStmt);
        let kw = (stmt.iter().flat_map(|s| s.tokens()))
            .find(|t| matches!(t.kind(), TokenKind::Let | TokenKind::Var));
        let literal = matches!(v.kind, TK::Int(_) | TK::Float(_) | TK::Bool(_));
        let at_top = self.at_top();
        let made_const = kw.filter(|k| k.kind() == TokenKind::Let && !mutable && literal && at_top);
        if let Some(kw) = made_const {
            msg.help = Some(cpl_diag::habits::LITERAL.say(&[]));
            let new = "const".to_string();
            msg.fixes.push(cpl_base::msg::Fix {
                title: cpl_diag::habits::WRITE.say(&[&new]),
                edits: vec![(self.b.item.at(kw.span()), new)],
            });
        } else {
            self.renamed_lowercase(n, stmt.and_then(|s| s.parent()), &mut msg);
        }
        self.err(span, msg);
    }
    /// `Ans` becomes `ans` (`MOD` becomes `mod`) at its binding and each use after it in the
    /// block, unless that name is already written there.
    fn renamed_lowercase(&self, n: &SyntaxToken, block: Option<SyntaxNode>, msg: &mut Msg) {
        let old = n.text();
        let new = match old.chars().any(char::is_lowercase) {
            true => old[..1].to_lowercase() + &old[1..],
            false => old.to_lowercase(),
        };
        msg.help = Some(cpl_diag::habits::RENAME_VALUES.say(&[&old, &new]));
        let words: Vec<SyntaxToken> = (block.iter().flat_map(|b| b.tokens()))
            .filter(|t| t.kind() == TokenKind::Ident)
            .collect();
        if words.iter().any(|t| t.text() == new) {
            return;
        }
        let uses = words
            .iter()
            .filter(|t| t.text() == old && t.span().start >= n.span().start);
        msg.fixes.push(cpl_base::msg::Fix {
            title: cpl_diag::habits::RENAME_VALUES.say(&[&old, &new]),
            edits: uses
                .map(|t| (self.b.item.at(t.span()), new.clone()))
                .collect(),
        });
    }
}
