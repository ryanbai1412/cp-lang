//! What the decorators of a module's items name: each decorator, of the language's closed set
//! (R06.4), and the table struct a `@memo(word)` keeps (R06.4.1).
use super::*;
use cpl_syntax::ast;
use cpl_syntax::grammar::Decorator;

/// What each word of an item's decorators names, item-relative.
pub type DecoratorNames = Vec<(Span, DecoratorWord)>;

/// What a word of a decorator names.
#[derive(Clone, PartialEq, Debug)]
pub enum DecoratorWord {
    /// `memo` of `@memo(array)`: a live decorator.
    Decorator(Decorator),
    /// `array` of `@memo(array)`: the struct marked `@memo_table(array)` (R06.4.1).
    Table(StructId),
}

/// Records what each decorator word of each item of the modules in `built` names.
pub(super) fn record_decorators(d: &mut Decls, sc: &Scopes, built: &[crate::modules::Module]) {
    for m in built {
        let Some(mi) = sc.names.iter().position(|n| *n == m.name) else {
            continue;
        };
        for it in m.items.iter() {
            let names = decorator_names(d, sc, &it.item);
            if !names.is_empty() {
                d.decorator_names.push((ModId(mi), it.id.clone(), names));
            }
        }
    }
}

/// What each word of `item`'s decorators names: each live decorator, and a `@memo(word)`'s
/// table, found where `@memo_table(word)` marked it.
fn decorator_names(d: &Decls, sc: &Scopes, item: &ast::Item) -> DecoratorNames {
    let mut out = Vec::new();
    for x in item.decorators() {
        let path: Vec<_> = x.path().collect();
        let [name] = &path[..] else {
            continue;
        };
        let Some(attr) = Decorator::live(name.text()) else {
            continue;
        };
        out.push((name.span(), DecoratorWord::Decorator(attr)));
        if attr != Decorator::Memo {
            continue;
        }
        let args: Vec<ast::Arg> = (x.args().iter()).flat_map(|a| a.args()).collect();
        let [arg] = &args[..] else {
            continue;
        };
        let Some(ast::Expr::Name(w)) = arg.value() else {
            continue;
        };
        let Some(word) = w.ident() else {
            continue;
        };
        let home = d.sym(word.text()).and_then(|s| d.memo_homes.get(&s));
        let table = home.and_then(|&(mi, name)| sc.own[mi].get(d.text(name)));
        if let Some(&Named::Struct(s)) = table {
            out.push((word.span(), DecoratorWord::Table(s)));
        }
    }
    out
}
