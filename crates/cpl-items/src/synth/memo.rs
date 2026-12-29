//! The names `@memo` and `@memo_table` declare (R06.4.1).
use super::*;

/// The structs marked `@memo_table(word)`, by word: the module that declares the table a
/// `@memo(word)` fn keeps, and its name there. Any module may declare one (R06.4.1).
pub(crate) fn memo_tables(
    forms: &[&[(ItemId, Form)]],
    syms: &mut crate::sym::Syms,
) -> Vec<(Sym, (usize, Sym), cpl_base::ids::SourceId)> {
    use cpl_syntax::ast::AstNode;
    let mut out = Vec::new();
    for (mi, items) in forms.iter().enumerate() {
        for (item, form) in items.iter() {
            let Form::Struct(sd) = form else {
                continue;
            };
            let Some(x) = sd.attrs.iter().find(|a| a.attr == Decorator::MemoTable) else {
                continue;
            };
            let at = item.at(x.node.as_ref().map_or(sd.span, |n| n.syntax().span()));
            out.extend(attr_word(x, syms).map(|w| (w, (mi, sd.name), at)));
        }
    }
    out
}

/// The one bare word a `@memo(word)` or `@memo_table(word)` names.
pub(crate) fn attr_word(x: &AttrForm, syms: &mut crate::sym::Syms) -> Option<Sym> {
    let args: Vec<next::Arg> = x.node.as_ref()?.args()?.args().collect();
    let [a] = &args[..] else {
        return None;
    };
    let next::Expr::Name(n) = a.value()? else {
        return None;
    };
    Some(syms.intern(n.ident()?.text()))
}

/// The name every module sees `@memo(word)`'s table under, whatever it imports: none a program
/// can write, so the expansion finds the marked declaration and nothing in scope.
pub fn memo_key(word: &str) -> String {
    format!("$memo({word})")
}

/// The name `@memo` fn `f`'s clear is declared under, written `f.clear()` (R06.4.1).
pub fn memo_clear_name(f: &str) -> String {
    format!("{f}.clear")
}
