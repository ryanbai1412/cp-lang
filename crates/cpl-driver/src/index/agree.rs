//! K7a's check that `resolve(item)` and the body agree on what scope alone decides.
use super::*;
use crate::front::items::Resolve;

/// K7a, over the program's checked bodies: each local read `resolve(item)` decides from scope
/// alone should name the variable the body records its binder binding (check.md §6.5). The
/// reads that name another, or that the body records nothing or no variable for, in the
/// program's file.
pub(super) fn disagrees<'a>(
    db: &Db,
    bodies: impl Iterator<Item = (Option<ty::FnId>, &'a TypedFn)>,
    places: &Places,
) -> Result<Vec<Span>, DbError> {
    let mut out = Vec::new();
    for (_, typed) in bodies {
        let program = (typed.resolved.iter()).filter(|r| &*r.at.item.module == PROGRAM);
        let to: BTreeMap<_, _> = program.map(|r| (&r.at, r.to.first())).collect();
        let items: BTreeSet<&ItemId> = to.keys().map(|at| &at.item).collect();
        for item in items {
            for &(read, binder) in &db.get::<Resolve>(item)?.locals {
                let at = |node| NodeRef {
                    item: item.clone(),
                    node,
                };
                let (r, b) = (at(read), at(binder));
                let Some(Resolution::Binds(b)) = to.get(&b) else {
                    continue;
                };
                let names = |v: &VarRef| v == b;
                if !matches!(to.get(&r), Some(Resolution::Var(v)) if names(v)) {
                    out.extend(places.file(&r));
                }
            }
        }
    }
    out.sort_by_key(|s| s.start);
    Ok(out)
}
