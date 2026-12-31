//! `methods(scope)` folded from item signatures equals what the collected table answers.

use cpl_items::decls::{Decls, MethodIndex};
use cpl_items::views::{Methods, Signatures};

/// The index the collected table answers, name by name.
fn collected(d: &Decls) -> MethodIndex {
    let mut want = MethodIndex::default();
    for name in Methods::method_names(d) {
        want.methods
            .insert(name, Methods::methods_named(d, name).to_vec());
    }
    for tr in d.traits.ids() {
        for name in d.traits[tr].methods.keys() {
            want.traits.insert(*name, Signatures::traits_with(d, *name));
        }
    }
    for f in d.fns.ids() {
        let fd = &d.fns[f];
        let args = fd.aka_args.iter().map(|(n, _)| n);
        for n in fd.aka.iter().chain(&fd.was).chain(args) {
            want.renamed.insert(n.clone(), Methods::renamed_from(d, n));
        }
    }
    want
}

/// `methods(scope)` beside the index collection made.
pub(super) fn check(
    db: &crate::Db,
    scope: &crate::front::queries::Scope,
    d: &Decls,
) -> Vec<String> {
    let got = db.get::<crate::front::answers::MethodsOf>(scope).unwrap().0;
    let want = collected(d);
    (*got != want)
        .then(|| format!("methods: {got:?}\nvs {want:?}"))
        .into_iter()
        .collect()
}
