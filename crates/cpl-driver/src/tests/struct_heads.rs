//! `struct_head(s)` made from its item's syntax equals the struct collection made.
use cpl_items::sig::{struct_heads, StructHead};

/// What `d`'s row for `s` says of its head.
fn row_head(d: &cpl_items::decls::Decls, s: cpl_ty::ty::StructId) -> StructHead {
    let r = &d.structs[s];
    StructHead {
        name: r.name.clone(),
        generics: r.generics.clone(),
        value_params: r.value_params.clone(),
        record: r.record,
        word: r.word.clone(),
        owned: r.owned.clone(),
        variants: r.variants.clone(),
        values: r.values.clone(),
    }
}

#[test]
fn std_struct_heads_are_its_rows() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    let ids: std::collections::BTreeSet<_> = d.structs.ids().collect();
    let mut wrong = Vec::new();
    let mut n = 0;
    for r in &reads {
        for (s, h) in struct_heads(r, 0) {
            n += 1;
            let row = ids.contains(&s).then(|| row_head(d, s));
            if row.as_ref() != Some(&h) {
                wrong.push(format!("{}: {:?} vs {:?}", h.name, row, h));
            }
        }
    }
    assert_eq!(
        n,
        d.structs
            .iter()
            .filter(|s| !s.name.starts_with('('))
            .count()
    );
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(20)].join("\n")
    );
}

/// `struct_sets(s)` as a query equals the count collection made, for every struct of every
/// program that imports, nests modules or memoizes.
#[test]
fn slow_struct_sets_are_their_rows() {
    use crate::front::answers::{StructDefaultsOf, StructSetsOf};
    use crate::front::items::Source;
    use crate::front::queries::Scope;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        for (s, row) in d.0.structs.ids().zip(d.0.structs.iter()) {
            n += 1;
            let got = db
                .get::<StructSetsOf>(&(Scope::Program(root.clone()), s))
                .unwrap();
            if got != row.n_sets {
                wrong.push(format!(
                    "{}: {}: {} vs {got}",
                    p.display(),
                    row.name,
                    row.n_sets
                ));
            }
            let key = (Scope::Program(root.clone()), s);
            let defaults = db.get::<StructDefaultsOf>(&key).unwrap().0;
            if *defaults != d.0.struct_defaults.get(&s).cloned() {
                wrong.push(format!("{}: {}: defaults differ", p.display(), row.name));
            }
        }
    }
    assert!(n > 10_000, "{n}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(30)].join("\n")
    );
}
