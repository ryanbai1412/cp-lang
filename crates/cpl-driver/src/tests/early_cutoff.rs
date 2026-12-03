//! An edit inside one fn's body checks and lowers that body again and no other (db.md, early
//! cutoff; check counter.edit-work): every other body's answer reads only its own item.
use super::*;

const BASE: &str = "fn f(x: Int) -> Int:\n    x + 1\n\nfn g(y: Int) -> Int:\n    f(y) * 2\n\nfn h(z: Int) -> Int:\n    g(z) - f(z)\n\nprint(h(3))\n";

/// How many times `body` and `lowered` computed for the build of `edited` after `BASE`'s.
fn redone(edited: &str) -> (usize, usize) {
    let (db, root) = alone(BASE, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let count = |db: &Db, q: &str| db.computed().get(q).copied().unwrap_or(0);
    let _ = crate::compile(&db, &root, false, &build, None);
    let before = (count(&db, "body"), count(&db, "lowered"));
    program(&db, edited, &Roots::std());
    let _ = crate::compile(&db, &root, false, &build, None);
    (
        count(&db, "body") - before.0,
        count(&db, "lowered") - before.1,
    )
}

#[test]
fn an_edit_inside_one_body_checks_and_lowers_only_that_body() {
    assert_eq!(redone(&BASE.replace("f(y) * 2", "f(y) * 20 + 1")), (1, 1));
}

#[test]
fn a_comment_after_the_last_item_checks_no_body() {
    assert_eq!(redone(&format!("{BASE}// done\n")), (0, 0));
}
