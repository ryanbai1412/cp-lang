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

/// The first conflict in declaration order. Derived heads yield to a
/// matching written head. A bound supplied later is blamed at its source.
pub(in crate::decls) enum Conflict {
    Duplicate,
    LastBound(TraitId),
}

/// Changes to the live impls and the bounds still separating pairs of heads.
/// Only an accepted declaration commits these changes.
#[derive(Default)]
pub(in crate::decls) struct Admission {
    replaced: Vec<ImplId>,
    remaining: Vec<(usize, Vec<(TraitId, Ty)>)>,
    apart: Vec<Absent>,
}

impl Admission {
    pub(in crate::decls) fn apply(self, d: &mut Decls) {
        for k in self.replaced {
            d.impls[k].replaced = true;
        }
        for (i, bounds) in self.remaining {
            d.absent[i].never = bounds;
        }
        d.absent.extend(self.apart);
    }
}

/// Check one candidate against the visible prefix. Written impls are
/// collected before derived ones in each layer, so only earlier layers
/// can have a derived head for a written impl to replace (R08.1.6).
pub(in crate::decls) fn admit(
    d: &Decls,
    reference: &TraitRef,
    head: &Ty,
    bounds: &[(usize, TraitRef)],
    written: bool,
    impls_from: usize,
) -> Result<Admission, Conflict> {
    let tr = reference.tr;
    let rank = d.rank_of(head, bounds);
    let mut admission = Admission::default();
    for (k, im) in d.trait_impls(tr) {
        let Some(obligations) = d.meets(im, rank, reference, head, bounds) else {
            continue;
        };
        let never = d.never_held(obligations);
        if written && im.derived {
            if never.is_empty() && d.impls.row_of(k) < impls_from {
                admission.replaced.push(k);
            }
        } else if never.is_empty() {
            return Err(Conflict::Duplicate);
        } else {
            admission.apart.push(Absent { of: tr, never });
        }
    }

    // Even an impl of another trait can supply the final missing bound
    // through a chain of blanket impls (R08.1.2).
    let mut overlap = Overlap::new(d, Some(Candidate { tr, head, bounds }));
    for (i, pair) in d.absent.iter().enumerate() {
        let remaining: Vec<_> = pair
            .never
            .iter()
            .filter(|(goal, ty)| !overlap.may_hold(*goal, ty))
            .cloned()
            .collect();
        if remaining.len() == pair.never.len() {
            continue;
        }
        if remaining.is_empty() {
            return Err(Conflict::LastBound(pair.of));
        }
        admission.remaining.push((i, remaining));
    }
    Ok(admission)
}
