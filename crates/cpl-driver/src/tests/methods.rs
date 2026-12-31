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

/// For std and for every program that imports, nests modules or memoizes.
#[test]
fn slow_methods_are_the_collected_index() {
    use crate::front::answers::MethodsOf;
    use crate::front::items::Source;
    use crate::front::queries::Scope;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let got = db.get::<MethodsOf>(&Scope::Std).unwrap().0;
    let want = collected(&std.0.d);
    assert!(*got == want, "std: {got:?}\nvs {want:?}");
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        n += 1;
        let got = db
            .get::<MethodsOf>(&Scope::Program(root.clone()))
            .unwrap()
            .0;
        let want = collected(&d.0);
        if *got != want {
            wrong.push(format!("{}: {got:?}\nvs {want:?}", p.display()));
        }
    }
    assert!(n > 1000, "{n}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(5)].join("\n")
    );
}
