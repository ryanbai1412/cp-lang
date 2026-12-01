//! The messages collecting declarations reports about one item.
use crate::decls::forms::Form;
use crate::decls::Role;
use crate::diag::Msg;
use cpl_diag::Span;
use cpl_next_base::ids::{ItemId, SourceId};
use cpl_next_syntax::ast::AstNode as _;

/// A top-level `var` outside the main file: library fns touch only their arguments, captures
/// and top-level `let`s (R05.11.2).
pub(super) fn module_var(item: &ItemId, f: &Form) -> Option<Msg> {
    use cpl_next_syntax::ast as next;
    let Form::Stmt(next::Stmt::Let(l)) = f else {
        return None;
    };
    let var = |p: next::Pattern| matches!(p, next::Pattern::Path(p) if p.is_var());
    (l.is_var() || l.patterns().any(var)).then(|| {
        let msg = "a module can't declare a top-level `var`: only the main file holds state \
                   shared between calls; make it a `let`, or pass it as an argument";
        Msg::at(
            item.at(l.syntax().span()),
            Msg::verdict(cpl_diag::codes::MODULE_VAR, msg),
        )
    })
}

/// A marker names one declaration: a second, in any module, is a duplicate.
pub(in crate::decls) fn again(item: &ItemId, at: Span, n: &str) -> Msg {
    let code = cpl_diag::codes::DUPLICATE_DEFINITION;
    Msg::at(
        item.at(at),
        Msg::verdict(code, format!("a second declaration marked `@{n}`")),
    )
}
pub(in crate::decls) fn misplaced_role(
    item: &ItemId,
    at: SourceId,
    role: Option<Role>,
    kind: &str,
) -> Msg {
    let msg = match role {
        Some(r) => Msg::verdict(
            cpl_diag::codes::TYPE_MISMATCH,
            format!("`@role({})` is not filled by a {kind}", r.name()),
        ),
        None => Msg::verdict(
            cpl_diag::codes::UNRESOLVED_NAME,
            "`@role` names one of the roles of R11.6.1".to_string(),
        ),
    };
    let _ = item;
    Msg::at(at, msg)
}
pub(in crate::decls) fn once<T>(slot: &mut Option<T>, id: T, dup: Msg, errors: &mut Vec<Msg>) {
    match slot {
        Some(_) => errors.push(dup),
        None => *slot = Some(id),
    }
}
