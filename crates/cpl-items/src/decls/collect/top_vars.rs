//! R05.11.2: only the program's main file holds top-level state.

use super::{Form, ItemId, Msg};

/// A top-level `var` outside the program's main file: a library fn touches only its arguments,
/// captures and top-level `let`s (R05.11.2).
pub(super) fn module_vars(forms: &[(ItemId, Form)]) -> impl Iterator<Item = Msg> + '_ {
    use cpl_syntax::ast::{AstNode, Stmt};
    forms.iter().filter_map(|(item, f)| {
        let Form::Stmt(Stmt::Let(l)) = f else {
            return None;
        };
        let m = "a top-level `var` is allowed only in the program's main file; make it a `let`, \
                 or pass the state to the fns that change it";
        let code = cpl_diag::codes::MODULE_TOP_VAR;
        l.is_var().then(|| {
            Msg::at(
                item.at(l.syntax().span()),
                Msg::verdict(code, m.to_string()),
            )
        })
    })
}
