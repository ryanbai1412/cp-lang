//! `impls(scope)`: the scope's impl lookups, folded from the signatures declaring its impls.

use super::*;

/// `impls(scope)`: the scope's impl lookups. Std's fold its impls in row order; a program's add
/// its own items' impls to std's, by item path, then leave out the impls it does not see.
pub(crate) struct ImplsOf;
impl Query for ImplsOf {
    type Key = Scope;
    type Value = Shared<cpl_items::decls::ImplIndex>;
    const NAME: &'static str = "impls";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let rows = SigRows::new(db, scope)?;
        let Scope::Program(root) = scope else {
            let sigs = signatures(db, scope, lib.items.clone())?;
            let impls: BTreeMap<_, _> = (sigs.iter().flat_map(|s| &s.impls))
                .map(|(k, im)| (*k, im))
                .collect();
            let mut index = cpl_items::decls::ImplIndex::default();
            for k in &lib.facts.order.impls {
                let im = impls[k];
                index.add(*k, im, &rows.trait_fns(im)?, rows.home(im)?);
            }
            index.bury(|_| true, &BTreeSet::new());
            index.rank();
            return Ok(Shared(Arc::new(index)));
        };
        let mut index = Arc::unwrap_or_clone(db.get::<ImplsOf>(&Scope::Std)?.0);
        let sigs = signatures(db, scope, db.get::<ProgramSignatureItems>(scope)?)?;
        let own: BTreeMap<_, _> = (sigs.iter().flat_map(|s| &s.impls))
            .filter(|(k, _)| !index.homes.contains_key(k))
            .map(|(k, im)| (*k, im))
            .collect();
        for k in db.get::<ItemRowsOf>(scope)?.0.impls() {
            if let Some(im) = own.get(k) {
                index.add(*k, im, &rows.trait_fns(im)?, rows.home(im)?);
            }
        }
        let l = crate::front::load(db, root);
        let seen = |m: ModId| l.seen.get(m.0).copied().unwrap_or(true);
        index.bury(seen, &unseen_records(db, root)?);
        index.drop_dead();
        index.rank();
        Ok(Shared(Arc::new(index)))
    }
}

/// The core's records the program never writes: no module it loads writes their shape, so their
/// impls are not its (R02.5.2).
fn unseen_records<Q: Query>(
    db: &Computing<Q>,
    root: &FileId,
) -> Result<BTreeSet<cpl_ty::ty::StructId>, DbError> {
    use super::super::std_decls::StdShapeWriters;
    let writers = db.get::<StdShapeWriters>(&())?.0;
    let l = crate::front::load(db, root);
    let loaded: BTreeSet<&str> = (l.modules.iter().enumerate())
        .filter(|(i, _)| l.seen.get(*i).copied().unwrap_or(true))
        .map(|(_, m)| m.name.as_str())
        .collect();
    let own = db.get::<OwnWritten>(root)?.0;
    let lib = db.get::<StdLibAnswers>(&())?.0;
    let Some(home) = &lib.facts.record_home else {
        return Ok(BTreeSet::new());
    };
    Ok((writers.by_shape.iter())
        .filter(|(s, by)| {
            !by.iter().any(|m| loaded.contains(m.as_str())) && !own.shapes.contains(*s)
        })
        .map(|(s, _)| cpl_items::records::record_id(home, lib.facts.salt, s))
        .collect())
}

/// A scope's traits and structs, each read from the signature of the item that declares it.
struct SigRows<'a, 'b, Q: Query> {
    db: &'a Computing<'b, Q>,
    scope: &'a Scope,
    owners: Arc<RowOwners>,
}

impl<'a, 'b, Q: Query> SigRows<'a, 'b, Q> {
    fn new(db: &'a Computing<'b, Q>, scope: &'a Scope) -> Result<Self, DbError> {
        let owners = db.get::<RowOwnersOf>(scope)?.0;
        Ok(SigRows { db, scope, owners })
    }
    fn sig(&self, item: Option<&ItemId>) -> Result<Option<Arc<Signature>>, DbError> {
        let Some(i) = item else { return Ok(None) };
        Ok(Some(
            self.db
                .get::<SignatureOf>(&(self.scope.clone(), i.clone()))?
                .0,
        ))
    }
    /// The fn names of `im`'s trait.
    fn trait_fns(
        &self,
        im: &cpl_items::decls::ImplDecl,
    ) -> Result<Vec<cpl_items::sym::Sym>, DbError> {
        let tr = im.trait_.tr;
        let sig = self.sig(self.owners.of_trait(tr))?;
        let td = sig.iter().flat_map(|s| &s.traits).find(|(t, ..)| *t == tr);
        Ok(td.map_or_else(Vec::new, |(_, d, _)| d.methods.keys().copied().collect()))
    }
    /// What whether a lookup finds `im`, and where it ranks, depends on.
    fn home(&self, im: &cpl_items::decls::ImplDecl) -> Result<cpl_items::decls::ImplHome, DbError> {
        let head = if let cpl_ty::ty::Ty::Struct(s, ..) = im.for_ {
            let sig = self.sig(self.owners.of_struct(s))?;
            let sd = sig.iter().flat_map(|x| &x.structs).find(|(t, ..)| *t == s);
            sd.map(|(_, d, _)| (s, d.module))
        } else {
            None
        };
        let mut rows = BTreeMap::new();
        for (_, b) in &im.bounds {
            let sig = self.sig(self.owners.of_trait(b.tr))?;
            let td = sig
                .iter()
                .flat_map(|s| &s.traits)
                .find(|(t, ..)| *t == b.tr);
            rows.insert(b.tr, td.is_some_and(|(_, d, _)| d.row));
        }
        let rank = cpl_items::decls::rank_by(&im.for_, &im.bounds, |tr| rows[&tr]);
        Ok(cpl_items::decls::ImplHome {
            module: im.module,
            head,
            replaced: im.replaced,
            rank,
        })
    }
}
