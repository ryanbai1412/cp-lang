//! `impls(scope)` folded from item signatures equals the impl lookups collection made.

use cpl_items::decls::{Decls, ImplIndex};

/// Where `got` differs from `d`'s lookups, by lookup.
fn differs(got: &ImplIndex, d: &Decls) -> Vec<String> {
    let mut out = Vec::new();
    let mut by_trait: Vec<_> = d.impls_by_trait.iter().collect();
    by_trait.sort_by_key(|(tr, _)| **tr);
    if by_trait.len() != got.by_trait.len()
        || by_trait
            .iter()
            .any(|(tr, ks)| got.by_trait(**tr) != &ks[..])
    {
        out.push("by_trait".to_string());
    }
    if d.impls_by_trait_head != got.by_trait_head {
        out.push("by_trait_head".to_string());
    }
    if d.impls_by_member.len() != got.by_member.len()
        || (d.impls_by_member.iter()).any(|(n, ks)| got.named(*n) != &ks[..])
    {
        out.push("by_member".to_string());
    }
    if d.impls_by_head.len() != got.by_head.len()
        || (d.impls_by_head.iter()).any(|(s, ts)| got.by_head.get(s) != Some(ts))
    {
        out.push("by_head".to_string());
    }
    if d.impls_unheaded != got.unheaded {
        out.push("unheaded".to_string());
    }
    let ranked = d.impls_ranked.as_ref().expect("ranked");
    if ranked.len() != got.ranked.len() || ranked.iter().any(|(tr, ks)| got.ranked(*tr) != &ks[..])
    {
        out.push("ranked".to_string());
    }
    if (d.impls.ids()).any(|k| d.live(&d.impls[k]) != got.live(k)) {
        out.push("live".to_string());
    }
    if (d.impls.ids()).any(|k| got.decls.get(&k) != Some(&d.impls[k])) {
        out.push("decls".to_string());
    }
    if (d.impls.ids()).any(|k| got.rows.get(&k) != Some(&d.impls.row_of(k))) {
        out.push("rows".to_string());
    }
    out
}

/// `impls(scope)` beside the lookups collection made.
pub(super) fn check(
    db: &crate::Db,
    scope: &crate::front::queries::Scope,
    d: &Decls,
) -> Vec<String> {
    let got = db.get::<crate::front::answers::ImplsOf>(scope).unwrap().0;
    differs(&got, d)
}
