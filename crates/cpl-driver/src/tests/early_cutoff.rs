//! An edit inside one fn's body checks and lowers that body again and no other (db.md, early
//! cutoff): every other body's answer reads only its own item. These are the five `incr.*`
//! checks (items.md 7a, I0); each count is ratcheted in check.md section 9: lower a bound when
//! it falls, never raise it.
use super::*;

const BASE: &str = "fn f(x: Int) -> Int:\n    x + 1\n\nfn g(y: Int) -> Int:\n    f(y) * 2\n\nfn h(z: Int) -> Int:\n    g(z) - f(z)\n\nprint(h(3))\n";

/// A trait with one impl, a fn that asks for it and one that doesn't.
const TRAITS: &str = "trait Tag:\n    fn tag(self) -> Int\n\nstruct P: x: Int\n\nstruct Q: y: Int\n\nimpl Tag for P:\n    fn tag(self) -> Int = self.x\n\nfn f(p: P) -> Int:\n    p.tag() + 1\n\nfn g(q: Q) -> Int:\n    q.y * 2\n\nprint(f(P(1)), g(Q(2)))\n";

/// How many times `body` and `lowered` computed for the build of `edited` after `BASE`'s.
fn redone(edited: &str) -> (usize, usize) {
    redone_from(BASE, edited)
}

/// How many times `body` and `lowered` computed for the build of `edited` after `base`'s.
fn redone_from(base: &str, edited: &str) -> (usize, usize) {
    let n = reran(base, edited);
    let n = |q: &str| n.get(q).copied().unwrap_or(0);
    (n("body"), n("lowered"))
}

/// How many times each query computed for the build of `edited` after `base`'s.
fn reran(base: &str, edited: &str) -> std::collections::HashMap<&'static str, usize> {
    let (db, root) = alone(base, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    crate::compile(&db, &root, false, &build, None).expect("baseline must reach the backend");
    let before = db.computed();
    program(&db, edited, &Roots::std());
    crate::compile(&db, &root, false, &build, None).expect("edited program must reach the backend");
    let after = db.computed();
    (after.into_iter())
        .map(|(q, n)| (q, n - before.get(q).copied().unwrap_or(0)))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// incr.body-edit-local: at target.
#[test]
fn an_edit_inside_one_body_checks_and_lowers_only_that_body() {
    assert_eq!(redone(&BASE.replace("f(y) * 2", "f(y) * 20 + 1")), (1, 1));
}

#[test]
fn an_edit_to_a_top_level_statement_checks_no_body() {
    assert_eq!(redone(&BASE.replace("print(h(3))", "print(h(4) + 1)")).0, 0);
}

/// incr.blank-line-local: a blank line between two items is in neither's text (P1).
#[test]
fn a_blank_line_between_items_checks_no_body() {
    assert_eq!(redone(&BASE.replace("fn g(y", "\nfn g(y")), (0, 0));
}

/// A lowered fn carries no line (P1): a line added above every item lowers and marks none again.
#[test]
fn a_blank_line_above_every_item_lowers_no_body() {
    let n = reran(BASE, &format!("\n{BASE}"));
    let n = |q: &str| n.get(q).copied().unwrap_or(0);
    assert_eq!((n("lowered"), n("lends")), (0, 0));
}

#[test]
fn a_comment_after_the_last_item_checks_no_body() {
    assert_eq!(redone(&format!("{BASE}// done\n")), (0, 0));
}

/// A comment marks no body's lends again (items.md 7a, I1): the top level and the bodies it
/// calls settle as one cycle, which is verified as one while nothing it read changed.
#[test]
fn a_comment_marks_no_lends() {
    let n = reran(BASE, &format!("{BASE}// done\n"));
    let n = |q: &str| n.get(q).copied().unwrap_or(0);
    assert_eq!((n("lends"), n("marked_globals")), (0, 0));
}

/// incr.signature-edit-local: a signature edit reruns the bodies that read it: 1 today, `h`'s
/// own (check.md 0.1; target: its callers only, std 0).
#[test]
fn a_signature_edit_checks_at_most_the_bodies_measured() {
    let edited = (BASE.replace("fn h(z: Int) -> Int:", "fn h(z: Int, k: Int) -> Int:"))
        .replace("print(h(3))", "print(h(3, 0))");
    let bodies = redone(&edited).0;
    assert!(bodies <= 1, "{bodies} bodies");
}

/// incr.impl-edit-local: adding an impl reruns 2 bodies today and removing it 1 (target: the
/// bodies that asked for `Tag`, here `f`).
#[test]
fn adding_or_removing_an_impl_checks_at_most_the_bodies_measured() {
    let with_q = TRAITS.replace(
        "fn f(p",
        "impl Tag for Q:\n    fn tag(self) -> Int = self.y\n\nfn f(p",
    );
    let added = redone_from(TRAITS, &with_q).0;
    let removed = redone_from(&with_q, TRAITS).0;
    assert!(
        added <= 2 && removed <= 1,
        "{added} bodies adding, {removed} removing"
    );
}

/// incr.add-item-local: adding a fn reruns 1 body, its own: at target.
#[test]
fn adding_an_item_checks_at_most_the_bodies_measured() {
    let edited = BASE.replace("print(h(3))", "fn k(w: Int) -> Int:\n    w\n\nprint(h(3))");
    let bodies = redone(&edited).0;
    assert!(bodies <= 1, "{bodies} bodies");
}

/// A separately lowered function reads its globals by key, so its lends
/// depend only on the marked values it names.
#[test]
fn a_body_reads_global_marks_by_key() {
    fn names_a_global(funcs: &mut [ir::Func<ty::Ty>]) -> bool {
        let mut named = false;
        for f in funcs {
            ir::visit_places(&mut f.body, &mut |p| {
                named |= matches!(p.root_mut(), ir::Place::Global(_));
            });
        }
        named
    }
    let src = "let xs = [1, 2, 3]\nvar total = 0\n\nfn add(x: Int):\n    total += x\n\nfn size() -> Int:\n    let f = move () => xs.len\n    f()\n\nadd(size())\nprint(total)\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    crate::compile(&db, &root, false, &build, None).unwrap();
    let reads = |r: &cpl_db::db::Row| r.read.iter().any(|(q, _)| *q == "marked_globals");
    let lends = db.rows("lends").unwrap_or_default();
    assert!(!lends.is_empty() && !lends.iter().any(reads));
    assert!(db
        .rows("marked_value")
        .is_some_and(|rows| rows.iter().any(reads)));
    let top = db.get::<crate::linked::LoweredTop>(&(root.clone(), build.clone()));
    assert!(names_a_global(&mut top.unwrap().0.funcs.clone()));
    for (_, key, low) in db.answers::<crate::linked::Lowered>() {
        let funcs = low.unwrap().map(|l| l.0.funcs.clone()).unwrap_or_default();
        assert!(!names_a_global(&mut { funcs }), "{}", key.text());
    }
}

/// `edited`'s diagnostics built after `base`'s in one db, beside a fresh db's: a body whose
/// views read nothing that changed keeps its answer, so the two must agree.
fn again_and_fresh(base: &str, edited: &str) -> (Option<Vec<Diag>>, Option<Vec<Diag>>) {
    let build = Build::program(None, Checks::CHECKED);
    let (db, root) = alone(base, &Roots::std());
    let _ = crate::compile(&db, &root, false, &build, None);
    program(&db, edited, &Roots::std());
    let again = crate::compile(&db, &root, false, &build, None).err();
    let (db, root) = alone(edited, &Roots::std());
    (again, crate::compile(&db, &root, false, &build, None).err())
}

#[test]
fn changing_a_top_level_cut_invalidates_a_captured_key_proof() {
    let base = "let a = [3, 4, 5, 6]\nlet w = a[1..3]\nfn f() -> Int = w[1]\nprint(f())\n";
    let edited = base.replace("1..3", "2..3");
    let (db, root) = alone(base, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let compile = || crate::compile(&db, &root, false, &build, None);
    compile().unwrap();
    program(&db, &edited, &Roots::std());
    let errors = compile().err().unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code(), Some(cpl_diag::codes::NOT_INDEXABLE.0));
    program(&db, base, &Roots::std());
    compile().unwrap();
}

#[test]
fn moving_a_body_across_a_shadow_changes_its_capture() {
    let before = "let k = 1\nfn get() -> Int = k\nlet k = \"x\"\nprint(get(), k)\n";
    let after = "let k = 1\nlet k = \"x\"\nfn get() -> Int = k\nprint(get(), k)\n";
    let (again, fresh) = again_and_fresh(before, after);
    assert!(fresh.as_ref().is_some_and(|d| !d.is_empty()));
    assert_eq!(again, fresh);
    assert_eq!(again_and_fresh(after, before), (None, None));
}

/// A decl names a default by its item and its id there, not by a tree: after a body edit that
/// adds nodes, a call's left-off argument is read from the fn's new tree, as a fresh build reads it.
#[test]
fn a_body_edit_keeps_where_a_default_is_read() {
    let base = "fn add(a: Int, b: Int = 5) -> Int:\n    a + b\n\nprint(add(1))\n";
    let edited = base.replace("    a + b\n", "    let c = [a, b]\n    c[0] + \"b\"\n");
    let (again, fresh) = again_and_fresh(base, &edited);
    assert!(again.as_ref().is_some_and(|d| !d.is_empty()));
    assert_eq!(again, fresh);
}

/// A body kept across an edit reads every view it used through `decl_read`: a signature, field
/// or impl edit that breaks a caller reruns that caller, with a fresh build's errors.
#[test]
fn an_edit_a_kept_body_read_reruns_it() {
    let edits = [
        (
            BASE,
            BASE.replace(
                "fn f(x: Int) -> Int:\n    x + 1",
                "fn f(x: Str) -> Int:\n    1",
            ),
        ),
        (
            TRAITS,
            TRAITS.replace("struct P: x: Int", "struct P: x: Str"),
        ),
        (
            TRAITS,
            TRAITS.replace("impl Tag for P:\n    fn tag(self) -> Int = self.x\n\n", ""),
        ),
        (
            TRAITS,
            TRAITS.replace("fn tag(self) -> Int\n", "fn tag(self) -> Str\n"),
        ),
    ];
    for (base, edited) in edits {
        assert_ne!(base, edited);
        let (again, fresh) = again_and_fresh(base, &edited);
        assert!(fresh.is_some(), "{edited}");
        assert_eq!(again, fresh, "{edited}");
    }
}

/// A kept answer may ask for the body of a fn an edit dropped (a `lends` cycle's, checked fresh
/// member by member): its id answers `body` none, not a panic (editor_sweep found it).
#[test]
fn a_dropped_fn_has_no_body() {
    let base = "fn a(n: Int) -> Int:\n    n + 1\n\nfn b(n: Int) -> Int:\n    a(n)\n\nprint(b(3))\n";
    let (db, root) = alone(base, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let _ = crate::compile(&db, &root, false, &build, None);
    let scope = crate::linked::Scope::Program(root.clone());
    let d = crate::front::queries::declared(&db, &scope).unwrap();
    let b = d.fns.ids().find(|&g| d.fns[g].name == "b").unwrap();
    let edited = base.replace("fn b(n: Int) -> Int:\n    a(n)\n\n", "");
    program(&db, &edited.replace("b(3)", "a(3)"), &Roots::std());
    let reads = db.get::<crate::linked::ReadsTop>(&(scope.clone(), build.typing(), b));
    assert_eq!(reads, Ok(false));
    let body = db.get::<crate::linked::Body>(&(scope, build, true, b));
    assert!(matches!(body, Ok(None)));
}

/// A generic fn whose body makes `D` a domain (R08.2.4), and its caller.
const DOMAIN: &str = "fn total<D>(d: [D]Int) -> Int:\n    var s = 0\n    for k in D: s += d[k]\n    s\n\nfn twice(xs: [0..3]Int) -> Int:\n    total(xs) * 2\n\nprint(twice([1, 2, 3]))\n";

/// A caller depends on the written array parameter, even when the body walks the domain.
#[test]
fn a_body_edit_that_keeps_domain_kinds_checks_no_caller() {
    let edited = DOMAIN.replace("s += d[k]", "s -= d[k]");
    assert_eq!(redone_from(DOMAIN, &edited).0, 1);
}

/// Switching from walking every key to iterating cells preserves the same contract.
#[test]
fn changing_how_an_array_is_read_checks_no_caller() {
    // Reach the array iterator in both builds so that the count excludes
    // newly demanded std bodies when total switches to iterating cells.
    let base = DOMAIN.replace("    total(xs)", "    for x in xs: print(x)\n    total(xs)");
    let edited = base.replace("for k in D: s += d[k]", "for x in d: s += x");
    assert_eq!(redone_from(&base, &edited).0, 1);
    let (again, fresh) = again_and_fresh(&base, &edited);
    assert_eq!(again, fresh);
    assert_eq!(fresh, None);
}

/// I4b: a body that writes a new record type makes its struct and derived impls, so every body
/// that searched those traits' impls checks again: 63 bodies, most of them std's, then 26 once
/// names are read one by one and impl groups and member searches are keyed by struct, then 21
/// once a member search on a known non-struct receiver skips every struct's impls, then 1 once
/// growth and ownership check the record's 20 derived members only where a written body reaches
/// them. Lowering still lowers 37 fns the record reaches for the first time; ratchet down.
#[test]
fn a_body_edit_adding_a_record_checks_only_that_body() {
    let edited = BASE.replace("f(y) * 2", "(lo: y, hi: 2).hi * f(y)");
    let (checked, lowered) = redone_from(BASE, &edited);
    assert_eq!(checked, 1);
    assert!(lowered <= 37);
}

/// A memo fn, a struct and a fn that uses both.
const MEMO: &str = "fn a(x: Int) -> Int:\n    x + 1\n\n@memo(map)\nfn steps(k: Int) -> Int = if k <= 1: 0 else: 1 + steps(k / 2)\n\nstruct P: x: Int\n\nfn b(p: P) -> Int = steps(p.x) + a(1)\n\nprint(b(P(6)), if P(1) == P(2): 1 else: 0)\n";

/// Adding a struct checks no body and lowers 1: lowering reads the items it uses through
/// `DbItems`, not the whole `decls` (I3a), which reran every lowering (25) before.
#[test]
fn adding_a_struct_checks_no_body_and_lowers_at_most_the_bodies_measured() {
    let edited = MEMO.replace("struct P:", "struct R: z: Int\n\nstruct P:");
    let (checked, lowered) = redone_from(MEMO, &edited);
    assert!(
        checked == 0 && lowered <= 1,
        "{checked} checked, {lowered} lowered"
    );
}

/// I4c: adding a memo fn checks and lowers no other body: a body reads only the top-level values
/// it names and their lambdas (`global`, `top_value_type_read`), and lowers reading no global.
#[test]
fn adding_a_memo_fn_checks_at_most_the_bodies_measured() {
    let up =
        "@memo(map)\nfn up(k: Int) -> Int = if k <= 1: 0 else: up(k - 1)\n\n@memo(map)\nfn steps";
    let (checked, lowered) = redone_from(MEMO, &MEMO.replace("@memo(map)\nfn steps", up));
    assert!(
        checked <= 1 && lowered <= 1,
        "{checked} checked, {lowered} lowered"
    );
}

/// I4c: a top-level item numbers the lambdas its statements make on its own, so adding a memo fn
/// above one renames none of the lambdas the others made.
#[test]
fn adding_a_memo_fn_renames_no_other_top_level_lambda() {
    let lambdas = |src: &str| {
        let (db, root) = alone(src, &Roots::std());
        let build = Build::program(None, Checks::CHECKED);
        let _ = crate::compile(&db, &root, false, &build, None);
        let top = db
            .get::<crate::linked::Top>(&(root, build))
            .expect("top level checks");
        (top.0.lambdas.iter())
            .map(|(id, _)| *id)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let owners = |ids: &std::collections::BTreeSet<cpl_ty::ty::LambdaId>| {
        ids.iter()
            .map(|l| l.owner)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let up =
        "@memo(map)\nfn up(k: Int) -> Int = if k <= 1: 0 else: up(k - 1)\n\n@memo(map)\nfn steps";
    let (before, after) = (
        lambdas(MEMO),
        lambdas(&MEMO.replace("@memo(map)\nfn steps", up)),
    );
    let added: std::collections::BTreeSet<_> = after.difference(&before).copied().collect();
    let kept = before.is_subset(&after) && owners(&added).is_disjoint(&owners(&before));
    assert!(!added.is_empty() && kept, "{before:?}\n{after:?}");
}

/// I4c: a fresh domain is kept under a name its own item makes, so adding a fn with one above
/// another renames none.
#[test]
fn adding_a_fresh_domain_renames_no_other() {
    let base = "fn halves(n: Int) -> (domain P, [P]Int):\n    domain J = 0..n\n    (J, [J] j => j.ord * 2)\n\nlet (H, t) = halves(3)\nprint(t[H.first!])\n";
    let more = "fn thirds(n: Int) -> (domain Q, [Q]Int):\n    domain J = 0..n\n    (J, [J] j => j.ord * 3)\n\n";
    let keys = |src: &str| {
        let (db, root) = alone(src, &Roots::std());
        let d = crate::front::queries::declared(&db, &crate::linked::Scope::Program(root))
            .expect("declares");
        let halves =
            |t: &&cpl_ty::ty::Ty| matches!(t, cpl_ty::ty::Ty::Dom(i) if &*i.item.name == "halves");
        let mut k: Vec<String> = (d.top_doms.iter())
            .filter(|(_, t)| halves(t))
            .map(|(k, _)| d.text(*k).to_string())
            .collect();
        k.sort();
        k
    };
    let before = keys(base);
    assert!(
        !before.is_empty() && before == keys(&format!("{more}{base}")),
        "{before:?}"
    );
}

const DOMS: &str = "fn halves(n: Int) -> (domain P, [P]Int):\n    domain J = 0..n\n    (J, [J] j => j.ord * 2)\n\nfn g(x: Int) -> Int = x + 1\n\nlet (H, t) = halves(3)\nprint(t[H.first!] + g(1))\n";

/// I4c: a top-level `let` above a domain's checks no other body: the domain's end slots are
/// keyed by the statement that makes them, so the new value renumbers none `top_read` names.
#[test]
fn a_new_top_level_let_above_a_domain_checks_no_other_body() {
    let more = DOMS.replace("let (H, t)", "let v = 5\nprint(v)\nlet (H, t)");
    let (checked, lowered) = redone_from(DOMS, &more);
    assert!(
        checked <= 1 && lowered == 0,
        "{checked} checked, {lowered} lowered"
    );
}

/// I4c: a new fn returning a `domain C` reruns every body: each check declares every domain
/// `decl_basics` lists. Target (I5/I6): a body declares the domains of the signatures it reads,
/// then 1. Ratchet down.
#[test]
fn a_new_fresh_domain_checks_at_most_the_bodies_measured() {
    let thirds = "fn thirds(n: Int) -> (domain Q, [Q]Int):\n    domain J = 0..n\n    (J, [J] j => j.ord * 3)\n\nfn g(";
    let (checked, lowered) = redone_from(DOMS, &DOMS.replace("fn g(", thirds));
    assert!(
        checked <= 13 && lowered <= 2,
        "{checked} checked, {lowered} lowered"
    );
}

/// I4c: a top-level `let` above a fn-valued global checks only the body that names it: that
/// global's set is still `SetTy::Global` by place, so the shift reaches its readers alone.
#[test]
fn a_new_top_level_let_above_a_fn_valued_global_checks_only_its_readers() {
    let base = "var add = (x: Int) => x + 1\n\nfn g(x: Int) -> Int = add(x) * 2\n\n\
        fn h(x: Int) -> Int = x * 3\n\nprint(g(1) + h(2))\n";
    let (checked, lowered) = redone_from(base, &format!("let v = 5\nprint(v)\n{base}"));
    assert!(
        checked <= 1 && lowered <= 2,
        "{checked} checked, {lowered} lowered"
    );
}

/// The writer, its reader and the top level may rerun. The two
/// readers of the other global still see their original set.
#[test]
fn global_callback_readers_depend_on_their_own_slot() {
    let base = "var left = (x: Int) => x + 1
var right = (x: Int) => x + 2
fn a(x: Int) -> Int = left(x)
fn b(x: Int) -> Int = right(x)
fn c(x: Int) -> Int = right(x + 1)
fn change():
    left = (x: Int) => x + 3
change()
print(a(2), b(2), c(2))
";
    let edited = base.replace("x + 3", "x + 3\n    left = (x: Int) => x + 4");
    let (db, root) = alone(base, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let run = || {
        crate::compile(&db, &root, false, &build, None)
            .unwrap()
            .run("")
            .output
    };
    assert_eq!(run(), "5 4 5\n");
    let before = db.computed();
    program(&db, &edited, &Roots::std());
    assert_eq!(run(), "6 4 5\n");
    let after = db.computed();
    assert_eq!(after["global_set"] - before["global_set"], 1);
    let groups = after["own_group"] - before["own_group"];
    assert!(groups <= 3, "{groups} ownership checks");
}

/// std.firewall: editing a program reruns no std query, and a fn's `uses` and `lends` only when
/// its body was checked or lowered again: they read items one by one, never the whole table.
#[test]
fn a_program_edit_reruns_no_std_answer() {
    let impl_q = "impl Tag for Q:\n    fn tag(self) -> Int = self.y\n\nfn f(p";
    let edits = [
        (BASE, BASE.replace("x + 1", "x + 2")),
        (
            BASE,
            BASE.replace("fn f(x: Int)", "fn f(x: Int, w: Int = 0)"),
        ),
        (
            BASE,
            BASE.replace("print(h(3))", "fn k(w: Int) -> Int:\n    w\n\nprint(h(3))"),
        ),
        (TRAITS, TRAITS.replace("fn f(p", impl_q)),
    ];
    for (base, edited) in edits {
        let n = reran(base, &edited);
        let std: Vec<_> = n.keys().filter(|q| q.starts_with("std_")).collect();
        let n = |q: &str| n.get(q).copied().unwrap_or(0);
        assert!(std.is_empty(), "{std:?} reran for {edited:?}");
        assert!(
            n("uses") <= n("body"),
            "{} uses, {} bodies",
            n("uses"),
            n("body")
        );
        let (lends, lowered) = (n("lends"), n("lowered"));
        assert!(lends <= lowered, "{lends} lends, {lowered} lowered");
    }
}

const CONSTS: &str = "const N = 4\n\nfn f(x: Int) -> Int = x + N\n\nfn g(y: Int) -> Int = y * 2\n\nlet a: [N]Int = [1, 2, 3, 4]\nprint(f(1) + g(2) + a[0])\n";

/// I6: a constant's value reads items one at a time, so a new fn redoes no constant.
#[test]
fn adding_a_fn_redoes_no_constant() {
    let edited = CONSTS.replace("fn g(", "fn k(w: Int) -> Int = w\n\nfn g(");
    let n = reran(CONSTS, &edited);
    assert_eq!(n.get("const_value"), None, "{n:?}");
}

/// I6: the top level's check reads items one at a time and its seeds apart, so an edit inside
/// a fn's body checks the top level again only if it changes what the top level reads.
#[test]
fn a_body_edit_checks_no_top_level() {
    let n = reran(BASE, &BASE.replace("x + 1", "x + 2"));
    assert_eq!(n.get("top"), None, "{n:?}");
}

/// The snapshot imports a retired module. Keep it as a recovery exercise:
/// a line edit must move the diagnostics just as a fresh check would.
#[test]
fn slow_missing_import_diagnostics_after_edit_match_a_fresh_build() {
    let base = include_str!("../../../../tests/v02-snapshot/cco16p3/port.cp");
    let (again, fresh) = again_and_fresh(base, &format!("\n{base}"));
    assert!(fresh.as_ref().is_some_and(|d| !d.is_empty()));
    assert_eq!(again, fresh);
}

/// The P1–P3 gates (core-plan.md section 2) on three contest programs: how many times each
/// query computes again after a blank line at the top, and after a `let` added to the first fn's
/// body. Each bound is the most any of the three reran: lower it when it falls, never raise it.
/// Targets: `decls` 0 (W2), `growing` 0 (W6).
#[test]
fn slow_the_core_plan_gates_hold_on_three_programs() {
    const QUERIES: [&str; 8] = [
        "body",
        "lowered",
        "lends",
        "own_check",
        "own_facts",
        "own_group",
        "decls",
        "growing",
    ];
    const BLANK: [usize; 8] = [0, 0, 0, 0, 0, 0, 1, 0];
    const BODY: [usize; 8] = [2, 1, 2, 1, 1, 1, 1, 1];
    let mut over = vec![];
    for name in ["cco23p5", "cco16p3", "ccc19s4"] {
        let dir = env!("CARGO_MANIFEST_DIR");
        let inputs = if name == "cco16p3" {
            "corpus/problems"
        } else {
            "tests/v02-snapshot"
        };
        let base = std::fs::read_to_string(format!("{dir}/../../{inputs}/{name}/port.cp")).unwrap();
        let first = base.find("\nfn ").expect("a fn") + 1;
        let body = (base[first..].find(":\n")).map(|i| first + i + 2).unwrap();
        let indent: String = base[body..].chars().take_while(|c| *c == ' ').collect();
        let probe = format!("{}{indent}let _probe = 1\n{}", &base[..body], &base[body..]);
        for (edit, src, bound) in [("blank", format!("\n{base}"), BLANK), ("body", probe, BODY)] {
            let n = reran(&base, &src);
            if name == "cco23p5" {
                for q in [
                    "instance",
                    "owned",
                    "canonical_instance",
                    "optimized_instance",
                ] {
                    assert_eq!(
                        n.get(q).copied().unwrap_or(0),
                        usize::from(edit == "body"),
                        "{name} {edit}: {q}: {n:?}"
                    );
                }
            }
            for (q, b) in QUERIES.iter().zip(bound) {
                let got = n.get(q).copied().unwrap_or(0);
                if got > b {
                    over.push(format!("{name} {edit}: {q} reran {got}, bound {b}"));
                }
            }
        }
    }
    assert!(over.is_empty(), "{}", over.join("\n"));
}

/// P2 (W3): checking reads no judge, so a build for another judge checks and lowers no body
/// again; only what is said of the answers (E0904) and the run's limits read the judge.
#[test]
fn a_build_for_another_judge_checks_no_body_again() {
    let (db, root) = alone(BASE, &Roots::std());
    let judge = |mb| cpl_base::build::Judge {
        name: format!("j{mb}"),
        memory_mb: mb,
    };
    let _ = crate::compile(
        &db,
        &root,
        false,
        &Build::program(Some(judge(256)), Checks::CHECKED),
        None,
    );
    let before = db.computed();
    let _ = crate::compile(
        &db,
        &root,
        false,
        &Build::program(Some(judge(1)), Checks::CHECKED),
        None,
    );
    let after = db.computed();
    let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
    assert_eq!((n("top"), n("body"), n("lowered")), (0, 0, 0));
}

/// W3: a body keeps its checks relative to the build and lowered IR keeps them tagged (W3c),
/// so a release build of a checked program checks and lowers nothing again.
#[test]
fn a_release_build_checks_no_body_again() {
    let (db, root) = alone(BASE, &Roots::std());
    let _ = crate::compile(
        &db,
        &root,
        false,
        &Build::program(None, Checks::CHECKED),
        None,
    );
    let before = db.computed();
    let _ = crate::compile(&db, &root, false, &Build::program(None, Checks::NONE), None);
    let after = db.computed();
    let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
    let again = (n("top"), n("body"), n("copy"), n("lowered"));
    assert_eq!(again, (0, 0, 0, 0));
}

/// W3: a std fn's body is std's own answer, so a second program that calls it, or a test build
/// of it, checks only its own bodies, and a program checks only the std bodies it reaches.
#[test]
fn a_second_program_checks_no_std_body_again() {
    let db = warm();
    use cpl_base::build::Entry;
    let compiled = |path: &str, src: &str, entry: Entry| {
        let root = FileId::new(path);
        db.set::<Source>(root.clone(), src.into()).unwrap();
        (db.set::<crate::front::items::Libraries>(root.clone(), Roots::std().libraries())).unwrap();
        let build = Build {
            entry,
            ..Build::program(None, Checks::CHECKED)
        };
        let before = db.computed();
        let _ = crate::compile(&db, &root, false, &build, None);
        let after = db.computed();
        after.get("body").copied().unwrap_or(0) - before.get("body").copied().unwrap_or(0)
    };
    let first = compiled(
        "a.cp",
        "var xs = [3, 1, 2]\nxs.sort()\nprint(xs[0])\n",
        Entry::Program,
    );
    assert!(
        first < 400,
        "a program reaching `sort` checked {first} bodies"
    );
    let src = "@test\nfn t(): assert(k(1) == 1)\n\nfn k(a: Int) -> Int:\n    a\n\nvar ys = [5, 4]\nys.sort()\nprint(k(ys[0]))\n";
    let second = compiled("b.cp", src, Entry::Program);
    assert!(second <= 3, "the second program checked {second} bodies");
    let test = compiled("b.cp", src, Entry::Test("t".into()));
    assert!(test <= 3, "its test build checked {test} bodies");
}

/// A body an edit leaves alone checks to the same typed body, with the lambdas and set calls
/// it makes keeping their ids: each is named by the body that makes it. The edit changes the
/// body's length; spans count from each item's start, and a blank line parts items.
#[test]
fn an_edit_to_one_body_leaves_the_others_typed_the_same() {
    let typed = |src: &str| {
        let (db, root) = alone(src, &Roots::std());
        let loaded = crate::front::load(&db, &root);
        let bodies =
            crate::check_cx::DbBodies::new(&db, &crate::linked::Scope::Program(root.clone()));
        let d = decls::collect(
            &db.get::<crate::front::StdDecls>(&()).unwrap().0,
            &loaded.modules,
            &loaded.seen,
            &loaded.prelude,
        );
        let build = Build::program(None, Checks::CHECKED);
        let keyed = crate::linked::DbKeyed::program(&db, &root, &build);
        let values = keyed.values();
        let t = checker(
            crate::CheckCx {
                d: &d,
                bodies: &bodies,
                consts: &values,
                keyed: &keyed,
            },
            build,
            Some(crate::Seed { top: &d.statements }),
        )
        .finish();
        assert!(t.msgs.is_empty(), "{:?}", t.msgs);
        let bodies: std::collections::HashMap<String, String> = (d.fns.ids())
            .filter(|id| ["apply_twice", "left", "edited", "right"].contains(&&*d.f(*id).name))
            .filter_map(|id| answered(&db, &root, id).map(|f| (id, f)))
            .map(|(id, f)| (d.f(id).name.clone(), format!("{:?}", (&f.body, &f.ret))))
            .collect();
        bodies
    };
    let program = |b: &str| {
        format!(
            "fn apply_twice(f: (Int) -> Int, x: Int) -> Int = f(f(x))\n\nfn left(n: Int) -> Int = apply_twice((y) => y + n, 1)\n\nfn edited(n: Int) -> Int:\n    let g = (y: Int) => y + 1\n{b}\n\nfn right(n: Int) -> Int = apply_twice((y) => y * n, 2)\n\nprint(left(1), edited(2), right(3))\n"
        )
    };
    let after = program("    g(n) * apply_twice((z) => z, 2) + 100");
    let was = typed(&program("    g(n) * 2"));
    let now = typed(&after);
    for f in ["apply_twice", "left", "right"] {
        assert_eq!(was[f], now[f], "{f}");
    }
    assert_ne!(was["edited"], now["edited"]);
}

/// Lowered generic IR keeps each check tagged by its name (W3c), so a checked and a release
/// build of one program share every lowered body: the release build lowers none again.
#[test]
fn a_checked_and_a_release_build_share_every_lowered_body() {
    let src = "fn f(a: Int, b: Int) -> Int:\n    -(a / b) + a * b\n\nprint(f(7, 2))\n";
    let (db, root) = alone(src, &Roots::std());
    let lowered = || db.answers::<crate::linked::Lowered>().len();
    let checked = Build::program(None, Checks::CHECKED);
    let _ = crate::compile(&db, &root, false, &checked, None);
    let after_checked = lowered();
    let release = Build::program(None, Checks::NONE);
    let _ = crate::compile(&db, &root, false, &release, None);
    assert!(after_checked > 0);
    assert_eq!(lowered(), after_checked);
}
/// A fn reading no top-level value is checked and lowered without the top level, so a program
/// and its constants' run share its answers; one reading a top-level `let` keeps its own.
#[test]
fn a_program_and_its_constants_share_a_body_reading_no_top_value() {
    let src = "fn sq(x: Int) -> Int = x * x

let n = 3

fn plus(x: Int) -> Int = x + n

const A = sq(3)
print(A + sq(4) + plus(1))
";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    assert!(crate::compile(&db, &root, false, &build, None).is_ok());
    let names = crate::db_items::DbItems::new(&db, &crate::front::queries::Scope::Program(root));
    let tops = |name: &str| -> Vec<bool> {
        let mut t: Vec<bool> = (db.answers::<crate::linked::Lowered>().into_iter())
            .filter(|(k, _, _)| matches!(k.0, crate::front::queries::Scope::Program(_)))
            .filter(|(k, _, _)| cpl_items::views::Items::f(&names, k.3).name == name)
            .map(|(k, _, _)| k.2)
            .collect();
        t.sort();
        t
    };
    assert_eq!(tops("sq"), [false]);
    assert_eq!(tops("plus"), [true]);
    let homes = |name: &str| -> Vec<bool> {
        let mut h: Vec<bool> = (db.answers::<crate::linked::InstanceOf>().into_iter())
            .filter(|(k, _, _)| match &k.1.func {
                cpl_ir::ir::FuncKey::Decl(g) => cpl_items::views::Items::f(&names, *g).name == name,
                _ => false,
            })
            .map(|(k, _, _)| matches!(k.0, crate::linked::LinkCtx::Shared(..)))
            .collect();
        h.sort();
        h
    };
    // `sq` is made once, in the home its program and its constants' run share; `plus` reads
    // `n`, so the shared home only finds that out and the program makes it.
    assert_eq!(homes("sq"), [true]);
    assert_eq!(homes("plus"), [false, true]);
}

/// Force separate runs, not just two calls in a batch. Each gets a fresh main, but
/// changing where the expression was written does not change the instance it calls.
#[test]
fn equal_constant_slices_share_their_instances() {
    // Both expressions name a later constant, so neither is admitted to the batch.
    let src = "fn sq(x: Int) -> Int = x * x\n\nconst A = sq(N)\nconst B = sq(N)\nconst N = 3\nprint(A, B)\n";
    let (db, root) = alone(src, &Roots::std());
    let scope = crate::linked::Scope::Program(root.clone());
    let build = Build::program(None, Checks::CHECKED);
    let c = crate::compile(&db, &root, false, &build, None).unwrap();
    assert_eq!(c.run("").output, "9 9\n");
    let runs = db
        .answers::<crate::linked::RunTop>()
        .into_iter()
        .filter(|(k, _, _)| {
            k.scope == scope && !k.within.batch && k.values.len() == 1 && !k.main.is_empty()
        })
        .count();
    assert_eq!(runs, 2);
    let names = crate::db_items::DbItems::new(&db, &scope);
    let count = db
        .answers::<crate::linked::InstanceOf>()
        .into_iter()
        .filter(|(k, _, _)| {
            matches!(k.1.func, cpl_ir::ir::FuncKey::Decl(g)
            if cpl_items::views::Items::f(&names,g).name == "sq")
        })
        .count();
    assert_eq!(count, 1);
}

/// The changed instance still lends and views the same parameters. No caller lowers again.
#[test]
fn one_body_edit_rethreads_and_owns_only_one_instance() {
    let changes = reran(BASE, &BASE.replace("f(y) * 2", "f(y) * 20 + 1"));
    for q in [
        "threaded",
        "instance_lends",
        "owned",
        "canonical_instance",
        "optimized_instance",
    ] {
        assert_eq!(changes.get(q), Some(&1), "{q}: {changes:?}");
    }
}
