//! What each indexed name names: an item's kind and whether std declares it.
use super::{fn_path, item_path, Indexed, OfferKind};
use cpl_base::ids::{DeclKey, ItemPath, Span};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::Decls;
use cpl_ty::ty::Ty;
use std::collections::HashMap;

/// Each name's `written`, from the assignment targets `written`, and its `item_kind` and
/// `std`, from what its key names.
pub(super) fn facts(
    db: &Db,
    d: &Decls,
    written: &[Span],
    out: &mut [Indexed],
) -> Result<(), DbError> {
    let kinds = item_kinds(d);
    let std_modules = db.get::<crate::front::StdIndexed>(&())?;
    for n in out.iter_mut() {
        n.written = !n.declares && written.contains(&n.at);
        let Some(key) = &n.decl else { continue };
        if let DeclKey::Item(path) = key {
            n.item_kind = kinds.get(path).copied();
        }
        let module = &*home(key).module;
        n.std = std_modules.names.iter().any(|m| m == module);
    }
    Ok(())
}

/// What each item a `DeclKey::Item` may name is, by its path; an enum before the payload
/// structs of its variants.
fn item_kinds(d: &Decls) -> HashMap<ItemPath, OfferKind> {
    let fns = d.fns.ids().map(|f| {
        let kind = match d.f(f).owner {
            Some(_) => OfferKind::Method,
            None => OfferKind::Fn,
        };
        (fn_path(d, f), kind)
    });
    let structs = d.structs.iter().map(|s| {
        let kind = match s.variants.is_empty() {
            true => OfferKind::Struct,
            false => OfferKind::Enum,
        };
        (item_path(&s.item), kind)
    });
    let aliases = (d.aliases.iter()).map(|a| (item_path(&a.at.item), OfferKind::Alias));
    let domains = (d.top_doms.values()).filter_map(|t| {
        let Ty::Dom(i) = t else { return None };
        Some((item_path(&i.item), OfferKind::Domain))
    });
    let mut kinds = HashMap::new();
    for (path, kind) in fns.chain(aliases).chain(domains).chain(structs) {
        let enum_ = kind == OfferKind::Enum;
        kinds
            .entry(path)
            .and_modify(|k| *k = if enum_ { kind } else { *k })
            .or_insert(kind);
    }
    kinds
}

/// The item whose text declares what `key` names.
fn home(key: &DeclKey) -> &ItemPath {
    match key {
        DeclKey::Item(path) => path,
        DeclKey::TopValue { item, .. }
        | DeclKey::Local { item, .. }
        | DeclKey::Label { item, .. } => item,
        DeclKey::Param { fn_, .. } => fn_,
        DeclKey::Field { owner, .. } | DeclKey::Variant { owner, .. } => owner,
        DeclKey::CtxField { ctx, .. } => ctx,
    }
}
