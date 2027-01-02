//! Whether a bound can keep two impls apart (R08.1.2).
use super::*;

/// Check the bounds separating two heads, optionally including the impl being
/// declared. Even a different trait can supply the last bound through a blanket impl.
pub(super) struct Candidate<'a> {
    pub tr: TraitId,
    pub head: &'a Ty,
    pub bounds: &'a [(usize, TraitRef)],
}

pub(super) struct Overlap<'a> {
    decls: &'a Decls,
    candidate: Option<Candidate<'a>>,
    active: Vec<(TraitId, Ty)>,
}

impl<'a> Overlap<'a> {
    pub(super) fn new(decls: &'a Decls, candidate: Option<Candidate<'a>>) -> Self {
        Self {
            decls,
            candidate,
            active: Vec::new(),
        }
    }

    pub(super) fn may_hold(&mut self, tr: TraitId, t: &Ty) -> bool {
        let d = self.decls;
        let td = &d.traits[tr];
        if matches!(t, Ty::Param(_) | Ty::Var(_) | Ty::Error(_))
            || td.alias
            || td.row
            || td.derived
            || (d.field_trait(tr)
                && matches!(t, Ty::Struct(s, ..)
                if td.methods.keys().all(|&n| d.field(*s, d.text(n)).is_some())))
        {
            return true;
        }
        // Binding a head selects subterms of t. Only blanket bounds can
        // revisit the same goal. A cycle cannot prove the heads disjoint.
        if self.active.iter().any(|(id, ty)| *id == tr && ty == t) {
            return true;
        }
        self.active.push((tr, t.clone()));
        let candidate = self
            .candidate
            .as_ref()
            .filter(|c| c.tr == tr)
            .map(|c| (c.head, c.bounds));
        let found = d
            .trait_impls(tr)
            .map(|(_, im)| (&im.for_, im.bounds.as_slice()))
            .chain(candidate)
            .any(|(head, bounds)| {
                if *head == Ty::Int && matches!(t, Ty::AnyRange(_)) {
                    return true;
                }
                let mut sub = std::collections::BTreeMap::new();
                bind(head, t, &mut sub)
                    && bounds
                        .iter()
                        .all(|(k, r)| sub.get(k).is_none_or(|u| self.may_hold(r.tr, u)))
            });
        self.active.pop();
        found
    }
}

/// Recheck the bounds separating existing heads with this candidate visible.
pub(in crate::decls) fn supplied_bounds(
    d: &Decls,
    tr: TraitId,
    head: &Ty,
    bounds: &[(usize, TraitRef)],
) -> Vec<Vec<bool>> {
    let mut overlap = Overlap::new(d, Some(Candidate { tr, head, bounds }));
    d.absent
        .iter()
        .map(|a| {
            a.never
                .iter()
                .map(|(tr, t)| overlap.may_hold(*tr, t))
                .collect()
        })
        .collect()
}
