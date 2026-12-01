//! `global(root, id)` answers a top-level value from the whole top level's check, so a body
//! checked on its own reads the same type whichever bodies or values were asked for first.
use crate::linked::{set_std, Declared, Global};
use cpl_contract::FileId;
use cpl_next_db::db::Db;
use cpl_next_db::items::Source;
use cpl_next_decls::modules::{self, PROGRAM};

const BASE: &str = "let n = 5\nlet big = n > 2\n";

fn held(src: &str) -> (Db, FileId) {
    let (db, root) = (Db::default(), FileId::new(PROGRAM));
    set_std(&db, &modules::std_texts(None)).unwrap();
    db.set::<Source>(root.clone(), src.into()).unwrap();
    (db, root)
}

/// Each top-level value's answer, asked in `order`.
fn answers(src: &str, order: &[usize]) -> Vec<<Global as cpl_next_db::db::Query>::Value> {
    let (db, root) = held(src);
    let ids: Vec<_> = (db.get::<Declared>(&root).unwrap().0.top_values.iter())
        .map(|v| v.id)
        .collect();
    let mut got = vec![None; ids.len()];
    for &i in order {
        got[i] = Some(
            db.get::<Global>(&(
                root.clone(),
                cpl_next_base::build::Build::program(None, cpl_next_base::build::Checks::CHECKED),
                ids[i],
            ))
            .unwrap(),
        );
    }
    got.into_iter().map(Option::unwrap).collect()
}

#[test]
fn a_value_answers_its_global_and_type() {
    let got = answers(BASE, &[0, 1]);
    let [n, big] = &got[..] else {
        panic!("two values: {got:?}")
    };
    let (n, big) = (n.as_ref().unwrap(), big.as_ref().unwrap());
    assert!(format!("{:?}", n.ty).contains("Int"), "{:?}", n.ty);
    assert!(format!("{:?}", big.ty).contains("Bool"), "{:?}", big.ty);
}

#[test]
fn the_order_values_are_asked_in_leaves_answers_equal() {
    assert_eq!(answers(BASE, &[0, 1]), answers(BASE, &[1, 0]));
}

#[test]
fn an_unrelated_later_statement_leaves_a_value_equal() {
    let later = format!("{BASE}let s = big\n");
    assert_eq!(answers(BASE, &[0, 1]), answers(&later, &[0, 1, 2])[..2]);
}

#[test]
fn a_later_statement_fixes_an_earlier_values_type() {
    let got = answers("var v = []\nv.push(3)\n", &[0]);
    let t = format!("{:?}", got[0].as_ref().unwrap().ty);
    assert!(!t.contains("Error"), "{t}");
}
