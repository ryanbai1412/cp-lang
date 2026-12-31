//! A fn's overloads, place pair and an item's fns, read from item signatures, equal what the
//! collected table answers.

use super::front_equal::Asked;
use crate::db_items::read::{DeclRead, Read};
use crate::front::queries::Scope;
use cpl_base::ids::ItemId;
use cpl_items::decls::Decls;
use cpl_items::views::{FnFacts, Items};
use cpl_ty::ty::FnId;

/// Each of `d`'s fns and items whose signature read differs from `d`'s answer.
pub(super) fn differ(db: &crate::Db, scope: &Scope, d: &Decls, asked: &Asked) -> Vec<String> {
    let read = |r: Read| db.get::<DeclRead>(&(scope.clone(), r)).unwrap();
    let mut wrong = Vec::new();
    let fns = Vec::from_iter(d.fns.ids().filter(|&f| asked.row(|s| s.fns.has(f))));
    for &f in &fns {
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
        fns.iter().map(|&f| d.fns.key(f).item.clone()).collect();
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
