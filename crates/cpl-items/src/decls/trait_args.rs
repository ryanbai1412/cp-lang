//! Whether an impl's trait arguments fit, its head aside.
use super::impls::fit;
use super::*;

impl Impls<'_> {
    /// Whether `im`'s trait arguments can be `trait_args`, its own parameters bound
    /// consistently: `impl<S: Seq<T>, T> Into<List<T>> for S` can be `Into<List<Int>>`.
    pub fn trait_args_fit(&self, im: &ImplDecl, trait_args: &[Ty]) -> bool {
        let mut binds = vec![None; im.generics.len()];
        (im.trait_.args.iter().zip(trait_args)).all(|(p, a)| fit(self.consts, p, a, &mut binds))
    }
}
