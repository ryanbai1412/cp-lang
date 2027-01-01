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
            msg.fixes
                .push(cpl_base::msg::Fix::replace(self.b.item.at(kw.span()), &new));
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
            true => {
                let mut chars = old.chars();
                chars.next().unwrap().to_lowercase().to_string() + chars.as_str()
            }
            false => old.to_lowercase(),
        };
        msg.help = Some(cpl_diag::habits::RENAME_VALUES.say(&[&old, &new]));
        let mut edits = vec![(self.b.item.at(n.span()), new.clone())];
        let mut visit = |id: &ItemId, node: &SyntaxNode, start: u32| {
            for token in node.tokens().filter(|t| t.kind() == TokenKind::Ident) {
                if token.text() == new {
                    return false;
                }
                if token.text() == old && token.span().start >= start {
                    // An unrelated declaration or a type with the same spelling
                    // would make this a rename we cannot prove safe.
                    if token.parent().kind() != NodeKind::NameRef {
                        return false;
                    }
                    edits.push((id.at(token.span()), new.clone()));
                }
            }
            true
        };
        let Some(block) = block else { return };
        if !visit(&self.b.item, &block, n.span().end) {
            return;
        }
        // Top-level statements are separate syntax trees. Resolve each edit
        // relative to the item it belongs to, including the collision check.
        if self.at_top() {
            let mut after = false;
            for id in self
                .tops
                .order
                .iter()
                .filter(|id| id.file == self.b.item.file)
            {
                if id == &self.b.item {
                    after = true;
                    continue;
                }
                let Some(item) = self.bodies.item(id) else {
                    return;
                };
                if !visit(id, item.syntax(), if after { 0 } else { u32::MAX }) {
                    return;
                }
            }
        }
        msg.fixes.push(cpl_base::msg::Fix::new(
            cpl_diag::habits::RENAME_VALUES.say(&[&old, &new]),
            edits,
        ));
    }
}
