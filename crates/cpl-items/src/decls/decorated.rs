//! What the decorators of a module's items name: each decorator, of the language's closed set
//! (R06.4), and the table struct a `@memo(word)` keeps (R06.4.1).
use super::forms::AttrForm;
use super::*;
use cpl_syntax::ast;
use cpl_syntax::grammar::{AkaArg, Decorator};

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
        let table = home.and_then(|&(mi, name)| sc.modules[mi].own.get(d.text(name)));
        if let Some(&Named::Struct(s)) = table {
            out.push((word.span(), DecoratorWord::Table(s)));
        }
    }
    out
}

/// The names `a`'s decorators spell: `upper` and `toUpperCase` of `@aka(upper, toUpperCase)`. A
/// decorator with a named argument, `@aka(pop, args: 1)`, spells none: its names are qualified.
pub(super) fn words(attrs: &[AttrForm], a: Decorator) -> Vec<String> {
    named_args(attrs, a)
        .filter(|(_, args)| args.iter().all(|arg| arg.label().is_none()))
        .flat_map(|(names, _)| names)
        .collect()
}

/// `@aka(pop, args: 1)`: each name another language calls the fn with that many arguments
/// (R12.13.4).
pub(super) fn aka_args(attrs: &[AttrForm]) -> Vec<(String, usize)> {
    let count = |arg: &ast::Arg| {
        let ast::Expr::Literal(l) = arg.value()? else {
            return None;
        };
        l.token()?.text().parse().ok()
    };
    let mut out = Vec::new();
    for (names, args) in named_args(attrs, Decorator::Aka) {
        let n = (args.iter()).find(|a| a.label().and_then(|l| AkaArg::of(l.text())).is_some());
        if let Some(n) = n.and_then(count) {
            out.extend(names.into_iter().map(|name| (name, n)));
        }
    }
    out
}

/// Each `a` decorator's plain names and its whole argument list.
fn named_args(
    attrs: &[AttrForm],
    a: Decorator,
) -> impl Iterator<Item = (Vec<String>, Vec<ast::Arg>)> + '_ {
    (attrs.iter().filter(move |x| x.attr == a))
        .filter_map(|x| x.node.as_ref()?.args())
        .map(|args| {
            let args: Vec<ast::Arg> = args.args().collect();
            let names = (args.iter().filter(|arg| arg.label().is_none()))
                .filter_map(|arg| {
                    let ast::Expr::Name(n) = arg.value()? else {
                        return None;
                    };
                    Some(n.ident()?.text().to_string())
                })
                .collect();
            (names, args)
        })
}

/// Only whole-program alternates are independent entry points. An inner
/// alternate has the signature of the function it replaces.
pub(super) fn tools(attrs: &[AttrForm], free: bool) -> Vec<Tool> {
    if !free {
        return Vec::new();
    }
    let roots = [
        (Decorator::Test, Tool::Test),
        (Decorator::Interactor, Tool::Interactor),
        (Decorator::Check, Tool::Check),
        (Decorator::Gen, Tool::Gen),
        (Decorator::Alt, Tool::Alt),
    ];
    attrs
        .iter()
        .filter_map(|attr| {
            if attr.attr == Decorator::Alt
                && !attr
                    .node
                    .as_ref()
                    .is_some_and(ast::Decorator::targets_program)
            {
                return None;
            }
            roots
                .iter()
                .find(|(mark, _)| *mark == attr.attr)
                .map(|(_, tool)| *tool)
        })
        .collect()
}
