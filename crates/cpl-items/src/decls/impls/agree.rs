//! Whether an impl and the impl of its supertrait for the same type choose one associated type
//! (R08.1.1): `impl Keyed` choosing `Hit = Entry<D, T>` needs `impl Seq`'s `Hit` to be it.
use super::*;
use crate::paths::ItemNames;
use cpl_ty::show::ty_text;

/// Why `sup`'s impl for `im`'s type chooses an associated type apart from what `im` names for
/// it; none when an impl agrees or none fits.
pub(super) fn assoc_disagrees(impls: &Impls<'_>, im: &ImplDecl, sup: &TraitRef) -> Option<String> {
    let items = impls.items;
    if matches!(im.for_, Ty::Param(_) | Ty::AnyRange(_)) {
        return None;
    }
    let r = with_defaults(items, im.trait_.clone(), &im.for_);
    let tys: Vec<Ty> = std::iter::once(im.for_.clone()).chain(r.args).collect();
    let sub = Subst {
        tys: &tys,
        sets: &[],
    };
    let want: Vec<Ty> = sup.args.iter().map(|t| sub.ty(t)).collect();
    let st = items.t(sup.tr);
    let first = st.defaults.len().saturating_sub(st.assoc.len());
    if want.len() <= first {
        return None;
    }
    let mut miss = None;
    let ks: Vec<_> = impls.ranked_impls(sup.tr).map(|(k, _)| k).collect();
    for k in ks {
        let o = impls.imp(k);
        let Some(b) = impls.impl_args_for(o, &im.for_, st.inputs(&want)) else {
            continue;
        };
        let got = with_defaults(items, o.trait_.clone(), &o.for_);
        let osub = Subst { tys: &b, sets: &[] };
        let bad = (first..want.len()).find(|&a| {
            let g = got.args.get(a).map(|t| osub.ty(t));
            g.is_some_and(|g| settled(&g) && settled(&want[a]) && g != want[a])
        });
        let a = bad?;
        miss.get_or_insert((
            st.assoc[a - first].clone(),
            want[a].clone(),
            osub.ty(&got.args[a]),
        ));
    }
    let names = ItemNames(items);
    let (a, w, g) = miss?;
    let (w, g) = (ty_text(&w, &names), ty_text(&g, &names));
    let (sn, tn) = (&st.name, &items.t(im.trait_.tr).name);
    Some(format!(
        "`impl {tn}` needs `{a} = {w}`, but `impl {sn}` chose `{g}` (R08.1.1)"
    ))
}

/// Whether `t` has no part a check has yet to fix.
fn settled(t: &Ty) -> bool {
    let mut ok = !matches!(t, Ty::Var(_) | Ty::Error(_));
    t.each_part(&mut |p| {
        if let cpl_ty::walk::Part::Ty(u) = p {
            ok &= settled(u);
        }
    });
    ok
}
