//! The views a check reads by name, module, domain or top-level value, each answered from its own
//! answers, equal the views `decls` collected in one pass.

use crate::db_items::DbItems;
use cpl_items::decls::{Decls, ModId};
use cpl_items::paths::Paths;
use cpl_items::views::{DomFacts, Names, Texts, TypeTables};

/// The first read where `x`'s view and `d`'s differ, named with both answers.
fn differs(d: &Decls, x: &DbItems) -> Option<String> {
    macro_rules! same {
        ($read:literal, $view:ident :: $f:ident ($($a:expr),*)) => {
            let (want, got) = (<Decls as $view>::$f(d, $($a),*), $view::$f(x, $($a),*));
            if want != got {
                return Some(format!("{}{:?}: {got:?}, want {want:?}", $read, ($($a,)*)));
            }
        };
    }
    let syms = Vec::from_iter(d.syms.texts().into_iter().filter_map(|t| d.syms.get(t)));
    for m in (0..d.module_names.len()).map(ModId) {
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
    let rows = (d.fns.ids().map(|f| f.0))
        .chain(d.structs.ids().map(|s| s.0))
        .chain(d.traits.ids().map(|t| t.0))
        .chain(d.impls.ids().map(|i| i.0))
        .chain(d.consts.ids().map(|c| c.0))
        .chain(d.contexts.ids().map(|c| c.0))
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

/// For std and for every program that imports, nests modules or memoizes.
#[test]
fn slow_scope_views_are_the_collected_views() {
    use crate::front::items::Source;
    use crate::front::queries::Scope;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    if let Some(e) = differs(&std.0.d, &DbItems::new(&db, &Scope::Std)) {
        panic!("std: {e}");
    }
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        n += 1;
        if let Some(e) = differs(&d.0, &DbItems::new(&db, &Scope::Program(root.clone()))) {
            wrong.push(format!("{}: {e}", p.display()));
        }
    }
    assert!(n > 1000, "{n}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(5)].join("\n")
    );
}
