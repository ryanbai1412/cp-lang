//! One trait a parameter reaches through two supertraits (R08.1.9).
use super::*;
use decls::TraitRef;

impl Infer<'_> {
    /// Keeps one of the stated bounds of trait `tr` that fit when they agree on its inputs: the one
    /// that names its associated types says what the other leaves to its default
    /// (`Keyed`'s `Seq<T, Entry<K, T>>` beside `Bidir`'s `Seq<T>`).
    pub(super) fn one_bound(&self, tr: TraitId, fitting: &mut Vec<TraitRef>) {
        let td = self.items.t(tr);
        let first = td.defaults.len() - td.assoc.len();
        let same = |a: &TraitRef, b: &TraitRef| a.args[..first] == b.args[..first];
        if fitting.len() < 2 || !fitting.windows(2).all(|w| same(&w[0], &w[1])) {
            return;
        }
        let named = |h: &TraitRef| {
            let (ins, assoc) = h.args.split_at(first);
            (assoc.iter())
                .filter(|a| !matches!(a, Ty::Param(_)) && !ins.contains(a))
                .count()
        };
        fitting.sort_by_key(named);
        fitting.drain(..fitting.len() - 1);
    }
}
