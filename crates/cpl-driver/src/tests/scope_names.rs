//! `scope(module)` made from each module's own names equals the view collection made.
use crate::front::answers::ScopeOf;
use crate::front::items::Source;
use crate::front::queries::Scope;
use crate::linked::Declared;
use cpl_items::decls::{Decls, ModId, Named};
use cpl_items::scope::{self, Kind, Modules, OwnNames};
use cpl_items::sym::Sym;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A name both sides give, apart from the core's records (synthesized by content, items.md 2c)
/// and which refusal a refused name points at.
fn comparable(n: &str) -> bool {
    !n.starts_with('(')
}

fn same(a: Option<&Named>, b: Option<&Named>) -> bool {
    match (a, b) {
        (Some(Named::Refused(_)), Some(Named::Refused(_))) => true,
        _ => a == b,
    }
}

/// Every difference between `d`'s views and exports and `scopes`, one per module.
fn differences(d: &Decls, scopes: &[scope::Scope]) -> (Vec<String>, usize) {
    let (mut wrong, mut compared) = (Vec::new(), 0);
    let text = |k: &Sym| d.syms.find(*k).unwrap_or("?").to_string();
    for m in (0..scopes.len()).filter(|m| d.seen(ModId(*m))) {
        let s = &scopes[m];
        let old = &d.views[m];
        for k in old.keys().chain(s.view.keys()) {
            compared += 1;
            if comparable(&text(k)) && !same(old.get(k), s.view.get(k)) {
                wrong.push(format!(
                    "{}: `{}` was {:?}, is {:?}",
                    d.module_names[m],
                    text(k),
                    old.get(k),
                    s.view.get(k)
                ));
            }
        }
        let mut amb: Vec<_> = d.ambiguous[m].iter().copied().collect();
        amb.sort_by_key(|s| s.0);
        if amb != s.ambiguous {
            wrong.push(format!("{}: ambiguous differ", d.module_names[m]));
        }
        for k in d.exports[m].keys().chain(s.exports.keys()) {
            let (a, b) = (d.exports[m].get(k), s.exports.get(k));
            let eq = match (a, b) {
                (Some((x, p)), Some((y, q))) => p == q && same(Some(x), Some(y)),
                _ => a == b,
            };
            if comparable(&text(k)) && !eq {
                wrong.push(format!(
                    "{}: export `{}` was {a:?}, is {b:?}",
                    d.module_names[m],
                    text(k)
                ));
            }
        }
    }
    wrong.sort();
    wrong.dedup();
    (wrong, compared)
}

#[test]
fn std_scopes_are_its_views() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let none = BTreeSet::new();
    let own: Vec<Arc<OwnNames>> = (reads.iter())
        .map(|r| Arc::new(scope::own_names(r, &[], Kind::Library, 0, &none)))
        .collect();
    let d = &whole.d;
    let ms = Modules {
        names: &d.module_names,
        own: &own,
        within: &d.within,
        prelude: &BTreeMap::new(),
        core: d.core,
    };
    let scopes: Vec<_> = (0..own.len())
        .map(|m| scope::scope(&ms, m, false))
        .collect();
    let (wrong, compared) = differences(d, &scopes);
    assert!(compared > 10_000, "{compared}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
}

/// The conformance cases that import, nest modules, alias or memoize.
pub(super) fn programs() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/conformance");
    let mut out = Vec::new();
    let mut dirs = vec![root];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "cp") {
                let text = std::fs::read_to_string(&p).unwrap();
                let wide = [
                    "use ",
                    "mod ",
                    "@memo",
                    "type ",
                    "@free_form",
                    "@word",
                    "context ",
                ];
                if text
                    .lines()
                    .any(|l| wide.iter().any(|w| l.trim_start().starts_with(w)))
                {
                    out.push(p);
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn slow_program_scopes_are_their_views() {
    let db = crate::tests::warm();
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut checked) = (Vec::new(), 0);
    for p in programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        let sc = Scope::Program(root.clone());
        let scopes: Vec<_> = (0..d.0.module_names.len())
            .map(|m| scope::Scope::clone(&db.get::<ScopeOf>(&(sc.clone(), m)).unwrap().0))
            .collect();
        let (w, _) = differences(&d.0, &scopes);
        checked += 1;
        wrong.extend(w.into_iter().map(|x| format!("{}: {x}", p.display())));
    }
    assert!(checked > 500, "{checked}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(60)].join("\n")
    );
}
