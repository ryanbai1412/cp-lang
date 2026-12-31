//! `marks(scope)` folded from item signatures equals the index collection made.

/// `marks(scope)` beside the index collection made.
pub(super) fn check(
    db: &crate::Db,
    scope: &crate::front::queries::Scope,
    d: &cpl_items::decls::Decls,
) -> Vec<String> {
    let got = db.get::<crate::front::answers::MarksOf>(scope).unwrap().0;
    (*got != d.marks_by)
        .then(|| format!("marks: {got:?}\nvs {:?}", d.marks_by))
        .into_iter()
        .collect()
}
