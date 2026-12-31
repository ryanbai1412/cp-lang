//! `marks(scope)` folded from item signatures equals the index collection made.

/// For std and for every program that imports, nests modules or memoizes.
#[test]
fn slow_marks_are_the_collected_index() {
    use crate::front::answers::MarksOf;
    use crate::front::items::Source;
    use crate::front::queries::Scope;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let got = db.get::<MarksOf>(&Scope::Std).unwrap().0;
    assert!(
        *got == std.0.d.marks_by,
        "std: {got:?}\nvs {:?}",
        std.0.d.marks_by
    );
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs() {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        n += 1;
        let got = db.get::<MarksOf>(&Scope::Program(root.clone())).unwrap().0;
        if *got != d.0.marks_by {
            wrong.push(format!("{}: {got:?}\nvs {:?}", p.display(), d.0.marks_by));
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
