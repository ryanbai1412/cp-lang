//! K7a's check that `resolve(item)` and the body agree on what scope alone decides.
use super::*;
use crate::front::items::Resolve;

/// K7a, on every body the index reads: each local read `resolve(item)` decides from scope
/// alone should name the variable the body records its binder binding (check.md §6.5). Place
/// bindings (`let p = mut m[k]`) still read another local than they bind, so a disagreement
/// is a `resolve.disagrees` event, which K7b turns into an error once those bind their own.
pub(super) fn agree(db: &Db, keys: &Keys, item: &ItemId) -> Result<(), DbError> {
    let facts = db.get::<Resolve>(item)?;
    let to: BTreeMap<_, _> = (keys.typed.resolved.iter())
        .filter(|r| &r.at.item == item)
        .map(|r| (r.at.node, r.to.first()))
        .collect();
    for (read, binder) in &facts.locals {
        if let (Some(Resolution::Var(v)), Some(Resolution::Binds(b))) =
            (to.get(read), to.get(binder))
        {
            if v != b {
                cpl_base::ev!(
                    db.log(),
                    Check,
                    Info,
                    "resolve.disagrees",
                    item = format!("{item:?}"),
                    read = read.0,
                    body = format!("{v:?}"),
                    binder = format!("{b:?}")
                );
            }
        }
    }
    Ok(())
}
