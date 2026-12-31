//! A layer fn written against a view runs on a map as well as on the program's declarations.
use super::*;

#[test]
fn the_declarations_are_the_signatures_view() {
    let mut d = Decls::default();
    let f = d.syms.intern("f");
    let names = crate::sym::SymMap::from_iter([(f, Named::Fn(FnId(cpl_base::ids::ItemNo(0))))]);
    d.views.push(std::sync::Arc::new(names));
    let sigs: &dyn Signatures = &d;
    assert!(sigs.traits_with(f).is_empty());
    assert!(crate::decls::Impls::of(&d)
        .ranked_impls(TraitId(cpl_base::ids::ItemNo(0)))
        .map(|(k, _)| k)
        .collect::<Vec<_>>()
        .is_empty());
    assert_eq!(
        d.named(ModId(0), "f"),
        Some(Named::Fn(FnId(cpl_base::ids::ItemNo(0))))
    );
    assert_eq!(d.named(ModId(0), "g"), None);
}
