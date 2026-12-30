//! Domains as link and the backends read them (S11).

use super::*;

/// The traits domain `i` has impl rows of: decls' rows for the domains it declares, the rows
/// its id makes for the rest.
fn dom_impls(
    d: &dyn cpl_items::views::Items,
    roles: &dyn cpl_items::views::RoleRows,
    i: &cpl_ty::ty::DomId,
) -> Vec<cpl_ty::ty::TraitId> {
    let rows: cpl_items::decls::Rows = d.dom_rows(i).into_iter().collect();
    let impls = cpl_items::decls::Impls {
        items: d,
        rows: Some(&rows),
        memo: None,
        log: cpl_base::log::Log::OFF,
        // Never read: `impls_fitting` only lists heads, and each is compared by `==` with a
        // `Ty::Dom`, which holds no constant argument, so no head is fitted.
        consts: None,
    };
    let dom = cpl_ty::ty::Ty::Dom(i.clone());
    use cpl_ty::roles::Role;
    (roles
        .role_trait(Role::Positions)
        .into_iter()
        .chain(roles.role_trait(Role::Order)))
    .filter(|&tr| impls.impls_fitting(tr, &dom).any(|im| im.for_ == dom))
    .collect()
}

/// The domains `ds` declares, lowered, by id.
pub fn lowered_doms(
    d: &dyn Signatures,
    ds: &Domains,
) -> std::collections::BTreeMap<DomId, cpl_ir::whole::Dom> {
    ds.iter()
        .map(|(i, x)| (i.clone(), lowered_dom(d, i, x)))
        .collect()
}

/// Domain `i` as link and the backends read it: its size and first position, and the traits
/// it meets through its rows (S11).
pub fn lowered_dom(
    d: &dyn Signatures,
    i: &cpl_ty::ty::DomId,
    x: &cpl_check::DomInfo,
) -> cpl_ir::whole::Dom {
    cpl_ir::whole::Dom {
        name: x.name.clone(),
        len: x.len,
        lo: x.lo,
        owner: x.owner,
        counted: x.counted,
        impls: dom_impls(d, d, i),
    }
}
