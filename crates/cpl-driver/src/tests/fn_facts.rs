//! A fn's overloads, place pair and an item's fns, read from item signatures, equal what the
//! collected table answers.

use crate::db_items::read::{DeclRead, Read};
use crate::front::queries::Scope;
use cpl_base::ids::ItemId;
use cpl_items::decls::Decls;
use cpl_items::views::{FnFacts, Items};
use cpl_ty::ty::FnId;

/// Each of `d`'s fns and items whose signature read differs from `d`'s answer.
fn differ(db: &crate::Db, scope: &Scope, d: &Decls) -> Vec<String> {
    let read = |r: Read| db.get::<DeclRead>(&(scope.clone(), r)).unwrap();
    let mut wrong = Vec::new();
    for f in d.fns.ids() {
        let got = read(Read::FnFactsOverloads(f));
        if got.get::<Vec<FnId>>().map(Vec::as_slice) != Some(FnFacts::overloads(d, f)) {
            wrong.push(format!("overloads of {f:?}"));
        }
        let got = read(Read::FnFactsPlacePair(f));
        if got.get::<Option<FnId>>() != Some(&FnFacts::place_pair(d, f)) {
            wrong.push(format!("place pair of {f:?}"));
        }
    }
    let items: std::collections::BTreeSet<ItemId> =
        d.fns.ids().map(|f| d.fns.key(f).item.clone()).collect();
    for item in items {
        let got = read(Read::ItemsFnsOf(item.clone()));
        let want = Items::fns_of(d, &item);
        if got.get::<Vec<FnId>>().map(Vec::as_slice) != Some(want) {
            let name = |f: &FnId| {
                format!(
                    "{} {:?} {:?}",
                    d.fns[*f].name, d.fns[*f].module, d.fns[*f].self_ty
                )
            };
            let got: Vec<_> = got
                .get::<Vec<FnId>>()
                .into_iter()
                .flatten()
                .map(name)
                .collect();
            let want: Vec<_> = want.iter().map(name).collect();
            wrong.push(format!("fns of {item:?}: {got:?} vs {want:?}"));
        }
    }
    wrong
}

/// For std and for every program that imports, nests modules or memoizes.
#[test]
fn slow_fn_facts_read_from_signatures_are_the_collected_ones() {
    use crate::front::items::Source;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let wrong = differ(&db, &Scope::Std, &std.0.d);
    assert!(wrong.is_empty(), "std: {:?}", &wrong[..wrong.len().min(5)]);
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut bad, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        n += 1;
        let wrong = differ(&db, &Scope::Program(root.clone()), &d.0);
        if !wrong.is_empty() {
            bad.push(format!(
                "{}: {:?}",
                p.display(),
                &wrong[..wrong.len().min(3)]
            ));
        }
    }
    assert!(n > 1000, "{n}");
    assert!(
        bad.is_empty(),
        "{} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(5)].join("\n")
    );
}
