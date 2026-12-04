//! The `Methods` view: member-call candidates by name.

use super::*;

/// Methods by name, each keyed by its `Sym`: the candidates a member call picks among. It lists
/// candidates only, never fits or ranks them; which one a receiver takes is `ImplChoice`'s.
pub trait Methods {
    /// The library methods named `name`, from any std module: a method call needs no import
    /// (R11.3.4).
    fn methods_named(&self, name: Sym) -> &[FnId];
    /// Every name [`Self::methods_named`] answers, in name order: the library methods
    /// completion tries on a receiver.
    fn method_names(&self) -> Vec<Sym>;
    /// The fns named `name` of impls over a shape of struct `s` (`impl Rev<[D]T>:`, R08.1.3).
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId];
    /// The traits that declare a fn named `name`.
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId>;
    /// The fns once, or also, called `name` (`@aka`, `@was`).
    fn renamed_from(&self, name: &str) -> Vec<FnId>;
    /// Trait `tr`'s fns in the order it declares them (R01.8.8).
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)>;
}

impl Methods for Decls {
    fn methods_named(&self, name: Sym) -> &[FnId] {
        self.methods.get(&name).map_or(&[], Vec::as_slice)
    }
    fn method_names(&self) -> Vec<Sym> {
        let mut names: Vec<Sym> = self.methods.keys().copied().collect();
        names.sort_by(|a, b| self.syms.text(*a).cmp(self.syms.text(*b)));
        names
    }
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId] {
        self.structs[s].shaped.get(&name).map_or(&[], Vec::as_slice)
    }
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId> {
        Signatures::traits_with(self, name)
    }
    fn renamed_from(&self, name: &str) -> Vec<FnId> {
        let named = |f: &FnDecl| {
            let args = f.aka_args.iter().map(|(n, _)| n);
            f.aka.iter().chain(&f.was).chain(args).any(|n| n == name)
        };
        (self.fns.ids()).filter(|f| named(&self.fns[f])).collect()
    }
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)> {
        self.trait_fns(tr)
    }
}
