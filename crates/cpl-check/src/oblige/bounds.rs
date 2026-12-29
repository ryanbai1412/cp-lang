//! A type parameter's bounds as the body sees them, a walked field's among them (check.md 5.3a).
use super::*;

impl Infer<'_> {
    /// The traits the fn being checked bounds its type parameter `i` by, with their supertraits (R08.1.1).
    pub(crate) fn bound_traits(&self, i: usize) -> Vec<TraitRef> {
        self.bounds_of(i, true)
    }
    /// `bound_traits`, or with `implied` false only those written: a stated bound or an
    /// `if T: Tr:`, not the `Domain` a domain parameter meets unwritten.
    pub(crate) fn bounds_of(&self, i: usize, implied: bool) -> Vec<TraitRef> {
        if let Some(traits) = self.walked_bounds(i) {
            return traits;
        }
        let Some(decl) = self.b.decl else {
            return Vec::new();
        };
        let fd = self.items.f(decl);
        let mut traits: Vec<TraitRef> = (fd.bounds.iter().chain(&fd.implied))
            .filter(|(pi, _)| *pi == i)
            .map(|(_, r)| r.clone())
            .collect();
        let dom = implied && self.facts.domain_params(decl).contains(&i);
        let ordered = implied && self.facts.ordered_params(decl).contains(&i);
        let implied = [
            self.rows.role_trait(Role::Positions).filter(|_| dom),
            self.rows.role_trait(Role::Order).filter(|_| ordered),
        ];
        for tr in implied.into_iter().flatten() {
            let r = TraitRef {
                tr,
                args: Vec::new(),
            };
            if !traits.contains(&r) {
                traits.push(r);
            }
        }
        for (j, r) in &self.b.close.assumed {
            if *j == i && !traits.contains(r) {
                traits.push(r.clone());
            }
        }
        solve::with_supers(self.items, &Ty::Param(i), traits)
    }
    /// A walked field's virtual parameter's bounds: the field-wise bounds of the parameter it
    /// walks (R08.2.13).
    fn walked_bounds(&self, i: usize) -> Option<Vec<TraitRef>> {
        let &(p, _) = self
            .b
            .env
            .walked
            .get(i.checked_sub(self.b.generics.len())?)?;
        let fd = self.items.f(self.b.decl?);
        let traits = (fd.field_bounds.iter())
            .filter(|b| b.param == p)
            .map(|b| b.tr.clone())
            .collect();
        Some(solve::with_supers(self.items, &Ty::Param(i), traits))
    }
    /// A new virtual type parameter for a walk of parameter `p`'s fields, and the walk's number.
    pub(crate) fn walked_param(&mut self, p: usize) -> (usize, u32) {
        let w = u32::try_from(self.b.env.walked.len()).unwrap_or(u32::MAX);
        self.b.env.walked.push((p, w));
        (self.b.generics.len() + self.b.env.walked.len() - 1, w)
    }
    /// `t` with a walked field's virtual parameter written as the `Ty::Walked` link reads.
    pub(crate) fn walked_out(&self, t: Ty) -> Ty {
        let Ty::Param(i) = &t else {
            return t;
        };
        match (i.checked_sub(self.b.generics.len())).and_then(|k| self.b.env.walked.get(k)) {
            Some(&(p, w)) => Ty::Walked(Box::new(Ty::Param(p)), w),
            None => t,
        }
    }
    /// Whether the fn being checked states a field-wise bound on its parameter `p`.
    pub(crate) fn bounds_fields(&self, p: usize) -> bool {
        let field_bounds = |f: FnId| self.items.f(f).field_bounds.iter().any(|b| b.param == p);
        self.b.decl.is_some_and(field_bounds)
    }
}
