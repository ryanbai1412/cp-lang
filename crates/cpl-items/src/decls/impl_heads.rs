//! Each trait's impls by the struct they are for, so an impl search reads only the impls whose
//! head can fit the type it asks about.
use super::*;

impl Decls {
    /// A program's lookups go through only the impls it sees: the others leave its indexes.
    pub(crate) fn drop_unseen_impls(&mut self) {
        let dead: std::collections::BTreeSet<ImplId> = (self.impls.ids().zip(self.impls.iter()))
            .filter(|(_, im)| !self.live(im))
            .map(|(k, _)| k)
            .collect();
        for ks in (self.impls_by_trait.values_mut())
            .chain(self.impls_by_member.values_mut())
            .chain(self.impls_by_trait_head.values_mut())
        {
            ks.retain(|k| !dead.contains(k));
        }
    }
    /// Files impl `k` under its trait, under its head, and under the two together.
    pub(super) fn index_head(&mut self, k: ImplId, im: &ImplDecl) {
        let tr = im.trait_.tr;
        self.impls_by_trait.entry(tr).or_default().push(k);
        let head = if let Ty::Struct(s, ..) = im.for_ {
            self.impls_by_head.entry(s).or_default().push(tr);
            Some(s)
        } else {
            self.impls_unheaded.push(tr);
            None
        };
        self.impls_by_trait_head
            .entry((tr, head))
            .or_default()
            .push(k);
    }
}

impl<'a> Impls<'a> {
    /// `trait_impls` less the impls for a struct other than `t`, which never fit it; a type not
    /// known yet fits them all.
    pub(super) fn trait_impls_fitting(
        &self,
        tr: TraitId,
        t: &Ty,
    ) -> impl Iterator<Item = (ImplIdx, &'a ImplDecl)> {
        let items = self.items;
        let all = matches!(t, Ty::Var(_) | Ty::Error(_));
        let head = if let Ty::Struct(s, ..) = t {
            Some(*s)
        } else {
            None
        };
        let (first, rest) = if all {
            (items.impls_by_trait(tr), &[][..])
        } else {
            let others = items.impls_by_trait_head(tr, None);
            (
                head.map_or(others, |s| items.impls_by_trait_head(tr, Some(s))),
                head.map_or(&[][..], |_| others),
            )
        };
        let rows = (self.rows.into_iter().flat_map(Rows::iter).enumerate())
            .filter(move |(_, im)| im.trait_.tr == tr)
            .map(|(j, im)| (ImplIdx::Row(j), im));
        (first.iter().chain(rest))
            .filter(move |&&k| items.live(k))
            .map(move |&k| (ImplIdx::Decl(k), items.imp(k)))
            .chain(rows)
    }
}
