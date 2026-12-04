//! A constant is worked out by one run on the engine: a batch of the program's closed constants
//! when it has two or more, and a failed batch's constants each alone (R01.6.8).
use super::*;

/// How many runs on the engine `src`'s build makes, and the codes of what it says.
fn runs(src: &str) -> (usize, Vec<&'static str>) {
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let said = match crate::compile(&db, &root, false, &build, None) {
        Ok(_) => vec![],
        Err(ds) => ds.iter().filter_map(|d| d.code()).collect(),
    };
    let ran = db.computed().get("marked_run_top").copied();
    (ran.unwrap_or(0), said)
}

#[test]
fn a_lone_constant_over_its_step_budget_runs_once() {
    let src = "fn spin(n: Int) -> Int:\n    var s = 0\n    for i in 0..n: s += i % 7\n    return s\nconst X = spin(100_000_000)\nprint(X)\n";
    assert_eq!(runs(src), (1, vec![cpl_diag::codes::CONST_BUDGET.0]));
}

#[test]
fn closed_constants_run_as_one_batch() {
    let src = "fn sq(n: Int) -> Int:\n    n * n\nconst A = sq(3)\nconst B = sq(A)\nprint(A + B)\n";
    assert_eq!(runs(src), (1, vec![]));
}
