//! Impl choice over std's declarations.
use cpl_items::decls::*;
use cpl_items::views::{Chosen, ImplChoice};
use cpl_ty::ty::Cause;
use cpl_ty::ty::*;

#[test]
fn trait_impls_keep_the_live_candidates_in_declaration_order() {
    let std = crate::tests::warm()
        .get::<crate::front::StdDecls>(&())
        .unwrap();
    let d = &std.0.d;
    for tr in d.traits.ids() {
        let scan = d.impls.ids().filter(|&k| {
            let im = &d.impls[k];
            im.trait_.tr == tr && d.live(im)
        });
        assert!(d.trait_impls(tr).map(|(k, _)| k).eq(scan), "{tr:?}");
    }
}

fn trait_named(d: &Decls, name: &str) -> TraitId {
    (d.traits.ids())
        .find(|&t| d.traits[t].name == name)
        .expect(name)
}

fn list_of(d: &Decls, t: Ty) -> Ty {
    let s = (d.structs.ids())
        .find(|&s| d.structs[s].name == "List")
        .expect("List");
    Ty::Struct(s, vec![t], vec![])
}

fn at(tr: TraitId, args: Vec<Ty>) -> TraitRef {
    TraitRef { tr, args }
}

/// `Int` has `Into<Char>` and `Into<U64>`: the trait's arguments pick one, and with none
/// given the two fit alike, so neither is the choice.
#[test]
fn a_traits_arguments_pick_its_impl() {
    let std = crate::tests::warm()
        .get::<crate::front::StdDecls>(&())
        .unwrap();
    let d = &std.0.d;
    let c = Choice::new(Impls {
        items: d,
        rows: None,
        memo: None,
        log: cpl_base::log::Log::OFF,
        consts: None,
    });
    let into = trait_named(d, "Into");
    let to_char = c.impl_for(into, &[Ty::Char], &Ty::Int);
    let to_u64 = c.impl_for(into, &[Ty::U64], &Ty::Int);
    assert!(to_char.is_some() && to_u64.is_some());
    assert_ne!(to_char, to_u64);
    assert_eq!(c.impl_for(into, &[], &Ty::Int), None);
    assert!(c.impls.holds(&Ty::Int, &at(into, vec![])));
}

/// The memo keeps `choose`'s answers, so asking in another order gives the same ones.
#[test]
fn choices_do_not_depend_on_the_order_they_are_asked() {
    let std = crate::tests::warm()
        .get::<crate::front::StdDecls>(&())
        .unwrap();
    let d = &std.0.d;
    let (show, into) = (trait_named(d, "Show"), trait_named(d, "Into"));
    let qs = [
        (at(show, vec![]), list_of(d, list_of(d, Ty::Int))),
        (at(show, vec![]), list_of(d, Ty::Int)),
        (at(show, vec![]), Ty::Int),
        (at(into, vec![Ty::Char]), Ty::Int),
        (at(into, vec![Ty::U64]), Ty::Int),
        (at(into, vec![]), Ty::Int),
        (at(show, vec![]), list_of(d, Ty::Bool)),
    ];
    let ask = |order: Vec<usize>| {
        let c = Choice::new(Impls {
            items: d,
            rows: None,
            memo: None,
            log: cpl_base::log::Log::OFF,
            consts: None,
        });
        let mut got: Vec<_> = (order.into_iter())
            .map(|i| (i, c.impl_for(qs[i].0.tr, &qs[i].0.args, &qs[i].1)))
            .collect();
        got.sort_by_key(|g| g.0);
        got
    };
    let fwd = ask((0..qs.len()).collect());
    assert_eq!(fwd, ask((0..qs.len()).rev().collect()));
    let found: Vec<bool> = fwd.iter().map(|g| g.1.is_some()).collect();
    // `Bool` has no `Show`, so `List<Bool>` takes no impl rather than a later one.
    assert_eq!(found, [true, true, true, true, true, false, false]);
    let fresh = Impls {
        items: d,
        rows: None,
        memo: None,
        log: cpl_base::log::Log::OFF,
        consts: None,
    };
    assert!(fwd
        .iter()
        .all(|(i, a)| fresh.choose(&qs[*i].1, &qs[*i].0) == *a));
}

/// `impls_on` asks only the traits an impl's head may fit, and answers as asking every one.
#[test]
fn impls_on_answers_as_asking_every_trait() {
    let std = crate::tests::warm()
        .get::<crate::front::StdDecls>(&())
        .unwrap();
    let d = &std.0.d;
    let c = Choice::new(Impls::of(d));
    let every = |t: &Ty| -> Vec<(TraitId, Chosen)> {
        (d.traits.ids())
            .filter_map(|tr| Some((tr, c.impl_for(tr, &[], t)?)))
            .collect()
    };
    let mut tys = vec![
        Ty::Int,
        Ty::Bool,
        Ty::Char,
        Ty::U64,
        Ty::Error(Cause::Unobserved(
            d.impls[d.impls.ids().next().unwrap()].at.clone(),
        )),
        list_of(d, Ty::Int),
    ];
    let int_args = |s: StructId| vec![Ty::Int; d.structs[s].generics.len()];
    tys.extend((d.structs.ids()).map(|s| Ty::Struct(s, int_args(s), vec![])));
    let mut some = 0;
    for t in &tys {
        let got = c.impls_on(t);
        assert_eq!(got, every(t), "{t:?}");
        some += usize::from(!got.is_empty());
    }
    assert!(some > 3);
}
