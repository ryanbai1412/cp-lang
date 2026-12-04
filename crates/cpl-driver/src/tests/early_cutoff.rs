//! An edit inside one fn's body checks and lowers that body again and no other (db.md, early
//! cutoff; check counter.edit-work): every other body's answer reads only its own item. The
//! counts are ratcheted in check.md section 9.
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
fn an_edit_to_a_top_level_statement_checks_no_body() {
    assert_eq!(redone(&BASE.replace("print(h(3))", "print(h(4) + 1)")).0, 0);
}

#[test]
fn a_comment_after_the_last_item_checks_no_body() {
    assert_eq!(redone(&format!("{BASE}// done\n")), (0, 0));
}

/// A signature edit reruns the bodies that read it, std's included: 46 today (check.md 0.1,
/// section 9). Lower the bound when it falls; never raise it.
#[test]
fn a_signature_edit_checks_at_most_the_bodies_measured() {
    let edited = (BASE.replace("fn h(z: Int) -> Int:", "fn h(z: Int, k: Int) -> Int:"))
        .replace("print(h(3))", "print(h(3, 0))");
    let bodies = redone(&edited).0;
    assert!(bodies <= 46, "{bodies} bodies");
}
