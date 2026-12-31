//! Which library fn a method call names, and a trait reference with its defaults.
use super::impls::{fit, ConstInts};
use super::*;
use crate::views::{Items, Methods};

/// The library method `name` whose `self` can be `recv`, from any std module whether the
/// program loads it or not: a method call needs no import (R11.3.4).
pub fn method_for(
    items: &dyn Items,
    m: &dyn Methods,
    consts: Option<&dyn ConstInts>,
    name: Sym,
    recv: &Ty,
) -> Option<FnId> {
    (m.methods_named(name).iter().copied()).find(|f| self_fits(items, consts, *f, recv))
}

/// The fn of an impl over a shape of `recv`'s struct (`impl Rev<[D]T>:`) named `name` whose
/// `self` `recv` fits, as a trait impl's header is matched (R08.1.3).
pub fn shaped_member(
    items: &dyn Items,
    m: &dyn Methods,
    consts: Option<&dyn ConstInts>,
    recv: &Ty,
    name: Sym,
) -> Option<FnId> {
    let Ty::Struct(s, ..) = recv else {
        return None;
    };
    (m.shaped(*s, name).iter().copied()).find(|f| {
        let f = items.f(*f);
        let mut binds = vec![None; f.generics.len()];
        f.self_ty
            .as_ref()
            .is_some_and(|st| fit(consts, st, recv, &mut binds))
    })
}

/// Whether `recv` has the shape of `f`'s `self`: a struct whose arguments fit it, or the same kind of type.
pub fn self_fits(items: &dyn Items, consts: Option<&dyn ConstInts>, f: FnId, recv: &Ty) -> bool {
    let f = items.f(f);
    match (f.self_ty.as_ref(), recv) {
        (Some(Ty::Param(_)), _) | (_, Ty::Var(_) | Ty::Error(_)) => true,
        (Some(st @ Ty::Struct(..)), _) => fit(consts, st, recv, &mut vec![None; f.generics.len()]),
        // `self: 0..` takes an `Int` receiver as a parameter of that type takes an argument.
        (Some(st), Ty::Int) if st.is_int_range() => true,
        // A fn-typed `self` takes a closure's own type, coerced in as an argument is.
        (Some(Ty::Fn(..)), Ty::Clo(_)) => true,
        (Some(t), r) => std::mem::discriminant(t) == std::mem::discriminant(r),
        (None, _) => false,
    }
}

/// `r` with its trait's defaulted arguments filled in for `self_ty`.
pub fn with_defaults(items: &dyn Items, r: TraitRef, self_ty: &Ty) -> TraitRef {
    with_defaults_from(&items.t(r.tr).defaults, r, self_ty)
}

/// `r` with `defaults`, its trait's, filled in for `self_ty`.
pub(super) fn with_defaults_from(
    defaults: &[Option<Ty>],
    mut r: TraitRef,
    self_ty: &Ty,
) -> TraitRef {
    while let Some(Some(t)) = defaults.get(r.args.len()) {
        let mut tys = vec![self_ty.clone()];
        tys.extend(r.args.iter().cloned());
        let t = Subst {
            tys: &tys,
            sets: &[],
        }
        .ty(t);
        r.args.push(t);
    }
    r
}
