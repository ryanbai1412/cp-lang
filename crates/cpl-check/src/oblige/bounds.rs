//! A type parameter's bounds as the body sees them, a walked field's among them (check.md 5.3a).
use super::*;

impl Infer<'_> {
    /// Offer a local signature edit only when the role's trait is in scope
    /// by its own name. A method must not change its owner's constraints.
    pub(crate) fn domain_bound_fix(&self, ty: &Ty, tr: TraitId) -> Option<cpl_base::msg::Fix> {
        let Ty::Param(i) = self.shallow_ref(ty) else {
            return None;
        };
        let f = self.items.f(self.b.decl?);
        if *i < f.owner_generics || self.bound_traits(*i).iter().any(|b| b.tr == tr) {
            return None;
        }
        let bound = &self.items.t(tr).name;
        if self.named(self.b.module, bound) != Some(decls::Named::Trait(tr)) {
            return None;
        }
        let param = self.items.text(*f.generics.get(*i)?);
        let params = self.written_fn(&f.item, f.span.span)?.generics()?;
        let p = params
            .params()
            .find(|p| p.name().is_some_and(|n| n.text() == param))?;
        if p.is_const() || p.is_domain() {
            return None;
        }
        let (at, replacement) = match p.bound() {
            Some(b) => (b.syntax().span().start, format!("{bound} + ")),
            None => (p.name()?.span().end, format!(": {bound}")),
        };
        Some(cpl_base::msg::Fix::new(
            format!("bound `{param}` by `{bound}`"),
            vec![(f.item.at(Span::new(at, at)), replacement)],
        ))
    }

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
        if let Some(tr) = self.rows.role_trait(Role::Positions).filter(|_| dom) {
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
        let &(p, w) = self
            .b
            .env
            .walked
            .get(i.checked_sub(self.b.generics.len())?)?;
        let fd = self.items.f(self.b.decl?);
        let at_walk = |a: &Ty| {
            let Ty::Walked(q, _) = a else {
                return a.clone();
            };
            let Ty::Param(q) = **q else {
                return a.clone();
            };
            self.walked_at(q, w).map_or(a.clone(), Ty::Param)
        };
        let traits = (fd.field_bounds.iter())
            .filter(|b| b.param == p)
            .map(|b| TraitRef {
                tr: b.tr.tr,
                args: b.tr.args.iter().map(at_walk).collect(),
            })
            .collect();
        Some(solve::with_supers(self.items, &Ty::Param(i), traits))
    }
    /// A new walk of the fields of parameters `ps` in step: its number, and a virtual type
    /// parameter for each of `ps`, made with one for each parameter a field-wise bound pairs
    /// them with, so the bound's `fields(T)` reads as `T`'s field at this walk.
    pub(crate) fn walk_params(&mut self, ps: &[usize]) -> (u32, Vec<usize>) {
        let w = (self.b.env.walked.iter())
            .map(|x| x.1 + 1)
            .max()
            .unwrap_or(0);
        let mut todo = ps.to_vec();
        while let Some(p) = todo.pop() {
            if self.walked_at(p, w).is_some() {
                continue;
            }
            self.b.env.walked.push((p, w));
            todo.extend(self.partners(p));
        }
        let vs = ps.iter().filter_map(|&p| self.walked_at(p, w)).collect();
        (w, vs)
    }
    /// Walk `w`'s virtual parameter for parameter `p`'s field, once made.
    fn walked_at(&self, p: usize, w: u32) -> Option<usize> {
        let k = self.b.env.walked.iter().position(|&x| x == (p, w))?;
        Some(self.b.generics.len() + k)
    }
    /// The parameters a field-wise bound of the fn pairs with `p`: `T` and `Ms` of
    /// `fields(Ms): FromOp<fields(T)>`, each the other's.
    pub(crate) fn partners(&self, p: usize) -> Vec<usize> {
        let Some(d) = self.b.decl else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for b in &self.items.f(d).field_bounds {
            for a in &b.tr.args {
                let Ty::Walked(q, _) = a else {
                    continue;
                };
                let Ty::Param(q) = **q else {
                    continue;
                };
                if b.param == p {
                    out.push(q);
                } else if q == p {
                    out.push(b.param);
                }
            }
        }
        out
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
        self.b.decl.is_some_and(field_bounds) || !self.partners(p).is_empty()
    }
}
