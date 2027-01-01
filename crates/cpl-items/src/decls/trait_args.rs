//! Whether an impl's trait arguments fit, its head aside.
use super::impls::fit;
use super::*;

impl TraitDecl {
    /// The declared input prefix ends where associated types begin.
    pub fn input_count(&self) -> usize {
        self.defaults.len().saturating_sub(self.assoc.len())
    }

    /// A bound test can omit the associated outputs. Keep every supplied
    /// input even when the impl has yet to fill in those outputs.
    pub fn inputs<'a, T>(&self, args: &'a [T]) -> &'a [T] {
        &args[..args.len().min(self.input_count())]
    }
    /// Inputs requiring a concrete range before this impl can determine its outputs.
    pub fn range_inputs<'a>(&self, r: &'a TraitRef) -> impl Iterator<Item = usize> + 'a {
        self.inputs(&r.args)
            .iter()
            .enumerate()
            .filter_map(|(i, ty)| matches!(ty, Ty::AnyRange(_)).then_some(i))
    }
}

impl Impls<'_> {
    /// Whether `im`'s trait arguments can be `trait_args`, its own parameters bound
    /// consistently: `impl<S: Seq<T>, T> Into<List<T>> for S` can be `Into<List<Int>>`.
    pub fn trait_args_fit(&self, im: &ImplDecl, trait_args: &[Ty]) -> bool {
        let mut binds = vec![None; im.generics.len()];
        (im.trait_.args.iter().zip(trait_args)).all(|(p, a)| fit(self.consts, p, a, &mut binds))
    }
}
