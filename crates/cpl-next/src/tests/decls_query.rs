//! `decls(root)` answers by what the declarations say, not by which parse made them: a body
//! edit leaves the answer equal, so its readers keep theirs, and a signature edit changes it.
use crate::linked::{set_std, Declared};
use cpl_contract::FileId;
use cpl_next_db::db::{Db, Query};
use cpl_next_db::items::Source;
use cpl_next_decls::modules::{self, PROGRAM};
use std::path::Path;
use std::sync::Arc;

const BASE: &str = "fn f(x: Int) -> Int:\n    x + 1\n\nfn g(y: Int) -> Int:\n    f(y)\n";

/// A database holding std and `src` as the program.
fn held(src: &str) -> (Db, FileId) {
    let (db, root) = (Db::default(), FileId::new(PROGRAM));
    set_std(&db, &modules::std_texts(Path::new(modules::STD_DIR))).unwrap();
    db.set::<Source>(root.clone(), src.into()).unwrap();
    (db, root)
}

/// The answer before and after `src` replaces `BASE`, each from its own compute.
fn across(src: &str) -> (bool, usize) {
    let (db, root) = held(BASE);
    let before = db.get::<Declared>(&root).unwrap();
    db.set::<Source>(root.clone(), src.into()).unwrap();
    let after = db.get::<Declared>(&root).unwrap();
    (before == after, db.computed()["decls"])
}

#[test]
fn a_body_edit_leaves_decls_equal() {
    let longer = BASE.replace("x + 1", "x * 10 + (x - 1)");
    assert_eq!(across(&longer), (true, 2), "recomputed, and equal");
}

#[test]
fn a_signature_edit_changes_decls() {
    for edit in [
        BASE.replace("fn f(x: Int) -> Int", "fn f(x: Int, z: Int) -> Int"),
        BASE.replace("fn g(y: Int) -> Int", "fn g(y: Int) -> Bool"),
        BASE.replace("fn g(y: Int)", "fn h(y: Int)"),
    ] {
        assert_eq!(across(&edit), (false, 2), "{edit}");
    }
}

/// Programs reaching many std modules, so most of std's names and views are in the answer.
const WIDE: [&str; 3] = [
    include_str!("../../tests/programs/t14_domain_rec.cp"),
    include_str!("../../tests/programs/a_gen_07_generic_with_callers_domain.cp"),
    include_str!(
        "../../../../spec/conformance/std-graph/functional-walks-match-brute-with-jump-pointers.cp"
    ),
];

/// Two databases build the same answer, whatever order their maps keep: syms are numbered,
/// and views filled, in name order.
#[test]
fn equal_programs_from_two_databases_give_equal_decls() {
    for src in [BASE].into_iter().chain(WIDE) {
        let ((a, ra), (b, rb)) = (held(src), held(src));
        let (x, y) = (
            a.get::<Declared>(&ra).unwrap(),
            b.get::<Declared>(&rb).unwrap(),
        );
        assert!(x == y && !Arc::ptr_eq(&x.0, &y.0), "{src}");
    }
}

/// An edit to one std module parses that module again and no other.
#[test]
fn a_std_edit_parses_only_its_module() {
    let (db, root) = held(BASE);
    let texts = modules::std_texts(Path::new(modules::STD_DIR));
    db.get::<Declared>(&root).unwrap();
    let (name, text) = texts.last().unwrap();
    let edited: Arc<str> = format!("{text}\n").into();
    db.set::<Source>(modules::std_file(name), edited).unwrap();
    db.get::<Declared>(&root).unwrap();
    assert_eq!(db.computed()[modules::StdParsed::NAME], texts.len() + 1);
}
