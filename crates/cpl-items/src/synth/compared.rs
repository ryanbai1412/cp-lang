//! The `Eq` and `Ord` an enum with a payload derives (R08.1.6).
use super::{derived_impl, plain, synth_fn, SynthBody};
use crate::decls::forms::{EnumForm, ImplForm};
use crate::sym::{Sym, Syms};
use cpl_base::ids::ItemId;

/// Enum `e`'s `==` and `<` traits of `cmp`, each comparing its tags, then its variant's fields,
/// as a made impl of `item`. A payload-free enum is a domain, ordered by position.
pub(super) fn enum_compared(
    item: &ItemId,
    e: &EnumForm,
    cmp: &[(Sym, Sym, bool, crate::decls::ModId)],
    (a, b): (Sym, Sym),
    syms: &Syms,
) -> Vec<(ItemId, String, ImplForm, bool)> {
    if e.variants.iter().all(|v| v.fields.is_empty()) {
        return Vec::new();
    }
    let variants: Vec<Vec<Sym>> = (e.variants.iter())
        .map(|v| v.fields.iter().map(|f| f.name).collect())
        .collect();
    let name = syms.text(e.name).to_string();
    let made = |&(tr, method, eq, home): &(Sym, Sym, bool, crate::decls::ModId)| {
        let body = SynthBody::VariantCmp {
            lt: !eq,
            variants: variants.clone(),
        };
        let f = synth_fn(
            method,
            vec![plain(a, e.span), plain(b, e.span)],
            body,
            e.span,
        );
        let imp = derived_impl(e.name, &e.generics, tr, Some(home), vec![f], e.span);
        (item.clone(), name.clone(), imp, false)
    };
    cmp.iter().map(made).collect()
}
