//! Compare every lookup with collection, including absent answers and
//! interleaved generic and concrete index functions.
use crate::front::answers::{Lookup, MarksOf};
use crate::front::queries::Scope;
use cpl_items::decls::{Decls, MarkKey};
use std::collections::BTreeSet;

pub(super) fn check(db: &crate::Db, scope: &Scope, d: &Decls) -> Vec<String> {
    use cpl_items::views::MarkSearches;
    let mut keys: BTreeSet<_> = d.marks_by.keys().collect();
    keys.insert(MarkKey::IndexKey(usize::MAX));
    keys.insert(MarkKey::Index(None));
    for layer in scope.base().iter().chain([scope]) {
        keys.extend(db.get::<MarksOf>(layer).unwrap().0.keys());
    }
    let mut wrong = Vec::new();
    for key in keys {
        let found = db.get::<Lookup>(&(scope.clone(), key)).unwrap();
        let expected = d.lookup_mark(key);
        if found != expected {
            wrong.push(format!("{key:?} returned {found:?}, expected {expected:?}"));
        }
    }
    wrong
}

#[test]
fn competing_coercions_keep_the_first_declaration() {
    use crate::front::queries::Declared;
    let db = super::warm();
    let src =
        "struct A(x: Int)\n@coerce\nfn z(a: A) -> Int = a.x\n@coerce\nfn a(a: A) -> Int = 0\n";
    let root = super::program(&db, src, &super::Roots::std());
    let d = db.get::<Declared>(&root).unwrap().0;
    let wrong = check(&db, &Scope::Program(root), &d);
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_functions_marks_follow_edits_to_its_attributes() {
    use crate::db_items::DbItems;
    use crate::front::{items::Source, queries::Declared};
    use cpl_items::views::{MarkSearches, RoleRows};
    use cpl_syntax::grammar::Decorator;

    let db = super::warm();
    let src = "struct A(x: Int)\nfn val(a: A) -> Int = a.x\n";
    let root = super::program(&db, src, &super::Roots::std());
    let scope = Scope::Program(root.clone());
    for (attribute, coerce, trace, input) in [
        ("@coerce\n", true, false, false),
        ("@role(trace)\n", false, true, false),
        ("@input\n", false, false, true),
        ("", false, false, false),
    ] {
        db.set::<Source>(
            root.clone(),
            src.replace("fn val", &format!("{attribute}fn val")).into(),
        )
        .unwrap();
        let d = db.get::<Declared>(&root).unwrap().0;
        let f = d
            .fns
            .ids()
            .find(|&f| d.fns[f].module == d.program && d.fns[f].name == "val")
            .unwrap();
        let items = DbItems::new(&db, &scope);
        assert_eq!(items.marked(f, Decorator::Coerce), coerce);
        assert_eq!(items.traces(f), trace);
        assert_eq!(items.marked(f, Decorator::Input), input);
    }
}

#[test]
fn unrelated_mark_edits_leave_a_callers_lookup_cached() {
    use crate::front::items::Source;
    use crate::front::queries::Declared;
    use cpl_db::db::Query;

    let db = crate::tests::warm();
    let base = "struct A(x: Int)\nstruct B(x: Int)\n@coerce\nfn val(a: A) -> Int = a.x\n";
    let root = super::program(&db, base, &super::Roots::std());
    let d = db.get::<Declared>(&root).unwrap().0;
    let scope = Scope::Program(root.clone());
    let s = d
        .structs
        .ids()
        .find(|&s| d.structs[s].module == d.program && d.structs[s].name == "A")
        .unwrap();
    let key = (scope, MarkKey::Coercion(s, None, false));
    let read = || db.get::<Lookup>(&key).unwrap().fns;
    let before = read();
    assert_eq!(before.len(), 1);
    let count = db.computed()[Lookup::NAME];
    let extra = "@coerce\nfn other(b: B) -> Int = b.x\n";
    db.set::<Source>(root.clone(), format!("{base}{extra}").into())
        .unwrap();
    assert_eq!(read(), before);
    assert_eq!(db.computed()[Lookup::NAME], count);
    db.set::<Source>(root, base.replace("@coerce\n", "").into())
        .unwrap();
    assert!(read().is_empty());
}
