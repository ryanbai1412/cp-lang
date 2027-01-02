//! `struct_head(s)` made from its item's syntax equals the struct collection made.
use cpl_items::sig::{written_structs, StructHead};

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
        for (s, written) in written_structs(r, 0) {
            let h = written.head;
            n += 1;
            let row = ids
                .contains(&s)
                .then(|| StructHead::of_row(&d.structs[s], d.struct_arity.get(&s).cloned()));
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

/// Each struct's set count and defaults read through queries over `scope` beside its row.
pub(super) fn check(
    db: &crate::Db,
    scope: &crate::front::queries::Scope,
    d: &cpl_items::decls::Decls,
) -> Vec<String> {
    use crate::front::answers::{StructDefaultsOf, StructSetsOf};
    let mut wrong = Vec::new();
    for (s, row) in d.structs.ids().zip(d.structs.iter()) {
        let key = (scope.clone(), s);
        let got = db.get::<StructSetsOf>(&key).unwrap();
        if got != row.n_sets {
            wrong.push(format!("{}: sets {} vs {got}", row.name, row.n_sets));
        }
        let defaults = db.get::<StructDefaultsOf>(&key).unwrap().0;
        if *defaults != d.struct_defaults.get(&s).cloned() {
            wrong.push(format!("{}: defaults differ", row.name));
        }
    }
    wrong
}
