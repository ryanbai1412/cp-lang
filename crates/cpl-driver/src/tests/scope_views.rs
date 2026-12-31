//! The views a check reads by name, module, domain or top-level value, each answered from its own
//! answers, equal the views `decls` collected in one pass.

use super::front_equal::Asked;
use crate::db_items::DbItems;
use cpl_items::decls::{Decls, ModId};
use cpl_items::paths::Paths;
use cpl_items::views::{DomFacts, Names, Texts, TypeTables};

/// The first read where `x`'s view and `d`'s differ, named with both answers.
fn differs(d: &Decls, x: &DbItems, asked: &Asked) -> Option<String> {
    macro_rules! same {
        ($read:literal, $view:ident :: $f:ident ($($a:expr),*)) => {
            let (want, got) = (<Decls as $view>::$f(d, $($a),*), $view::$f(x, $($a),*));
            if want != got {
                return Some(format!("{}{:?}: {got:?}, want {want:?}", $read, ($($a,)*)));
            }
        };
    }
    let modules = Vec::from_iter(
        (0..d.module_names.len())
            .map(ModId)
            .filter(|&m| asked.module(m)),
    );
    // A name std has answers under a program as under std unless a program module sees it.
    let seen: std::collections::HashSet<_> = (modules.iter())
        .flat_map(|m| {
            let views = d.views[m.0].in_name_order().map(|(n, _)| n);
            views.chain(d.exports[m.0].in_name_order().map(|(n, _)| n))
        })
        .chain(d.top_values.iter().map(|v| v.name))
        .collect();
    let syms = Vec::from_iter((d.syms.texts().into_iter()).filter_map(|t| {
        let n = d.syms.get(t)?;
        (seen.contains(&n) || asked.row(|s| s.syms.get(t).is_some())).then_some(n)
    }));
    for &m in &modules {
        same!("names", Names::names(m));
        same!("module_name", Names::module_name(m));
        same!("of_program", Names::of_program(m));
        same!("statements", Names::statements(m));
        let asked = (d.views[m.0].in_name_order().map(|(n, _)| n))
            .chain(d.exports[m.0].in_name_order().map(|(n, _)| n))
            .chain(d.top_values.iter().map(|v| v.name))
            .chain([cpl_items::sym::Sym(u64::MAX - 1)]);
        for n in asked {
            same!("named", Names::named(m, n));
            same!("export", Names::export(m, n));
            same!("is_ambiguous", Names::is_ambiguous(m, n));
            same!("free_form", Names::free_form(m, n));
            same!("top_value", Names::top_value(m, n));
        }
    }
    let rows = (d
        .fns
        .ids()
        .filter(|&f| asked.row(|s| s.fns.has(f)))
        .map(|f| f.0))
    .chain(
        d.structs
            .ids()
            .filter(|&i| asked.row(|s| s.structs.has(i)))
            .map(|s| s.0),
    )
    .chain(
        d.traits
            .ids()
            .filter(|&i| asked.row(|s| s.traits.has(i)))
            .map(|t| t.0),
    )
    .chain(
        d.impls
            .ids()
            .filter(|&i| asked.row(|s| s.impls.has(i)))
            .map(|i| i.0),
    )
    .chain(
        d.consts
            .ids()
            .filter(|&i| asked.row(|s| s.consts.has(i)))
            .map(|c| c.0),
    )
    .chain(
        d.contexts
            .ids()
            .filter(|&i| asked.row(|s| s.contexts.has(i)))
            .map(|c| c.0),
    )
    .chain([cpl_base::ids::ItemNo(u64::MAX - 1)]);
    for no in rows {
        same!("path", Paths::path(no));
    }
    for a in d.aliases.ids() {
        if *TypeTables::alias(x, a) != *<Decls as TypeTables>::alias(d, a) {
            return Some(format!("alias {a:?}"));
        }
    }
    for c in d.consts.ids() {
        same!("konst", TypeTables::konst(c));
    }
    for &n in &syms {
        same!("exporters", Names::exporters(n));
        same!("core_type", TypeTables::core_type(n));
        same!("operator", TypeTables::operator(n));
        same!("getter", TypeTables::getter(n));
        same!("tables.top_value", TypeTables::top_value(n));
        same!("top_type", TypeTables::top_type(n));
        same!("top_dom", DomFacts::top_dom(n));
        same!("text", Texts::text(n));
    }
    let doms = (d.top_dom_names.keys()).chain(d.fresh_doms.iter().map(|f| &f.0));
    for c in doms {
        same!("top_dom_name", DomFacts::top_dom_name(c));
        same!("fresh_name", DomFacts::fresh_name(c));
    }
    for m in (0..=d.module_names.len()).map(ModId) {
        same!("seen", DomFacts::seen(m));
    }
    None
}

/// The views read through queries over `scope` beside the ones collection made, one line per
/// view that differs.
pub(super) fn check(
    db: &crate::Db,
    scope: &crate::front::queries::Scope,
    d: &Decls,
    asked: &Asked,
) -> Vec<String> {
    differs(d, &DbItems::new(db, scope), asked)
        .into_iter()
        .collect()
}
