//! What a search asks of impls without a type to fit: any type, or any fn type of an arity
//! (check.md 4.1). A probe is no type, so it never reaches a printed one or a solved one.
use super::impls::fit;
use super::*;

/// The type a search stands for without naming one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Any type: only the trait's arguments are asked.
    Any,
    /// Any fn type of this many parameters.
    Fn(usize),
}

impl Impls<'_> {
    /// Whether impl `im` is for some type `p` stands for, with trait arguments `trait_args`
    /// (fewer are not checked).
    pub fn probe_fits(&self, im: &ImplDecl, p: Probe, trait_args: &[Ty]) -> bool {
        let head = match (p, &im.for_) {
            (Probe::Any, _) | (Probe::Fn(_), Ty::Param(_)) => true,
            (Probe::Fn(n), Ty::Fn(ps, ..)) => ps.len() == n,
            (Probe::Fn(_), _) => false,
        };
        let tr = self.items.t(im.trait_.tr);
        let mut binds = vec![None; im.generics.len()];
        head && (tr.inputs(&im.trait_.args).iter())
            .zip(tr.inputs(trait_args))
            .all(|(q, a)| fit(self.consts, q, a, &mut binds))
    }
    /// The impls of trait `tr` for some type `p` stands for, of the most specific rank among
    /// them (R08.1.4), in the order `best` gives.
    pub fn best_probe(&self, p: Probe, tr: TraitId) -> Vec<ImplIdx> {
        let found: Vec<(u8, ImplIdx)> = (self.trait_impls(tr))
            .filter(|(_, im)| self.probe_fits(im, p, &[]))
            .map(|(k, im)| (impl_rank(self.items, im), k))
            .collect();
        let top = found.iter().map(|f| f.0).min();
        let mut found: Vec<ImplIdx> = (found.into_iter())
            .filter(|f| Some(f.0) == top)
            .map(|f| f.1)
            .collect();
        found.sort_by_key(|k| match *k {
            ImplIdx::Decl(i) => (0, self.items.impl_row(i)),
            ImplIdx::Row(j) => (1, j),
        });
        found
    }
}
