//! What other libraries call a std item (`spec/lib/inventory.md`), for the names a hole offers:
//! typing `lower_bound` offers `first_ge`.
use crate::check::Resolution;
use crate::index::OfferKind;
use cpl_items::decls::Owner;
use cpl_items::views::Signatures;
pub use cpl_std::inventory::Foreign;
use cpl_std::inventory::{foreign, qualified};
use cpl_ty::ty::Ty;

/// An impl's item path names the whole impl. Use the declared type instead,
/// so a list's `push` and a heap's `push` don't share aliases.
pub(crate) fn of_member(d: &dyn Signatures, to: &Resolution) -> &'static [Foreign] {
    let &(Resolution::Method { fn_, .. } | Resolution::Fn { fn_, .. }) = to else {
        return &[];
    };
    let f = d.f(fn_);
    if !f.item.module.starts_with("std.") {
        return &[];
    }
    let name = &f.name;
    let s = match f.owner {
        None => {
            let scoped = qualified(&f.item.module, name);
            return if scoped.is_empty() {
                foreign(name)
            } else {
                scoped
            };
        }
        Some(Owner::Trait(t)) => return qualified(&d.t(t).name, name),
        Some(Owner::Struct(s)) => s,
        Some(Owner::Impl(k)) => {
            let imp = d.imp(k);
            let Ty::Struct(s, ..) = &imp.for_ else {
                return qualified(&d.t(imp.trait_.tr).name, name);
            };
            *s
        }
    };
    let direct = qualified(&d.s(s).name, name);
    if !direct.is_empty() {
        return direct;
    }
    // A concrete getter can also implement a trait property, e.g. Sized.len.
    let Some(sym) = d.sym(name) else {
        return &[];
    };
    d.impls_named(sym)
        .iter()
        .filter(|&&k| d.live(k))
        .map(|&k| d.imp(k))
        .filter(|imp| matches!(imp.for_, Ty::Struct(id, ..) if id == s))
        .map(|imp| qualified(&d.t(imp.trait_.tr).name, name))
        .find(|a| !a.is_empty())
        .unwrap_or_default()
}

/// The foreign names of a module-level name: one of the library's that the inventory lists.
pub(crate) fn of_top(name: &str, kind: OfferKind, own: bool) -> &'static [Foreign] {
    use OfferKind::*;
    match kind {
        Fn | Const | Struct | Enum | Trait | Alias if !own => foreign(name),
        Fn | Const | Struct | Enum | Trait | Alias => &[],
        Field | Method | Variant | Domain | Prim | Context => &[],
    }
}
