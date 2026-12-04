//! Where two impls' headers meet: one substitution of both impls' parameters making them equal,
//! each constant read by its value when a reader knows it (R08.1.2, decision 688).
use super::*;

impl Decls {
    /// Each program impl that meets an earlier one of its trait only once constants are read
    /// by value, `Mod<P>` beside `Mod<7>` for `P = 7`: a clash its declaration, read with no
    /// values, could not see (R08.1.2, decision 688). Each is where the later impl is written.
    pub fn const_clashes(&self, consts: &dyn ConstInts) -> Vec<(SourceId, String)> {
        let live: Vec<&ImplDecl> = (self.impls.iter())
            .filter(|im| self.live(im) && !im.derived)
            .collect();
        let mut out = Vec::new();
        for (j, b) in live
            .iter()
            .enumerate()
            .filter(|(_, b)| b.module == self.program)
        {
            let tr = &self.traits[b.trait_.tr];
            let rank = self.impl_rank(b);
            let bside = (&b.for_, tr.inputs(&b.trait_.args), &b.bounds[..]);
            let clashes = |a: &ImplDecl| {
                let aside = (&a.for_, tr.inputs(&a.trait_.args), &a.bounds[..]);
                let same = a.trait_.tr == b.trait_.tr && self.impl_rank(a) == rank;
                same && met_bounds(None, aside, bside).is_none()
                    && (met_bounds(Some(consts), aside, bside))
                        .is_some_and(|bs| self.never_held(bs).is_empty())
            };
            if live[..j].iter().any(|a| clashes(a)) {
                let msg = format!("a second impl of `{}` for one type (R08.1.2)", tr.name);
                out.push((b.at.clone(), msg));
            }
        }
        out
    }
}

/// Whether one type could fit both impl headers with the trait arguments each gives it. A bare
/// parameter and a written type don't: the impl for the written type is more specific and is the
/// one chosen (R08.1.2). Otherwise one substitution of both impls' parameters must make the
/// headers and the arguments equal, so `IndexGet<Cut<D>, T>` and `IndexGet<D, T>` for
/// `Prefix<D, T>` never meet. The answer is that substitution.
fn meet<'a>(
    consts: Option<&'a dyn ConstInts>,
    a: (&'a Ty, &'a [Ty]),
    b: (&'a Ty, &'a [Ty]),
) -> Option<Meet<'a>> {
    if matches!(a.0, Ty::Param(_)) != matches!(b.0, Ty::Param(_)) {
        return None;
    }
    let mut m = Meet {
        consts,
        ..Meet::default()
    };
    let met = m.unify((false, a.0), (true, b.0))
        && a.1.len() == b.1.len()
        && (a.1.iter().zip(b.1)).all(|(x, y)| {
            super::range_impl::int_meets_range(x, y) || m.unify((false, x), (true, y))
        });
    met.then_some(m)
}
/// Where two impls' headers meet, each bound of either as the trait it asks of the type there,
/// a parameter left open as itself: `None` when they never meet.
pub(super) fn met_bounds(
    consts: Option<&dyn ConstInts>,
    a: (&Ty, &[Ty], &[(usize, TraitRef)]),
    b: (&Ty, &[Ty], &[(usize, TraitRef)]),
) -> Option<Vec<(TraitId, Ty)>> {
    let m = meet(consts, (a.0, a.1), (b.0, b.1))?;
    let side = |s: bool, bs: &[(usize, TraitRef)]| {
        (bs.iter())
            .map(|(k, r)| (r.tr, m.var((s, *k))))
            .collect::<Vec<_>>()
    };
    let mut out = side(false, a.2);
    out.extend(side(true, b.2));
    Some(out)
}
