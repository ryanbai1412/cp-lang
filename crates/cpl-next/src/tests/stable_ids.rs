//! The ids a check gives what it makes name what makes each, never the order bodies are
//! checked in: an edit to one body, or another order, leaves every other body typed the same.

use super::*;

/// A body an edit leaves alone checks to the same typed body, with the lambdas, set calls and
/// context copies it makes keeping their ids: each is named by the body and context values that
/// make it, never by the order bodies are checked in, so two separate checks agree. The edit changes
/// the body's length; spans count from each item's start, and a blank line parts items.
#[test]
fn an_edit_to_one_body_leaves_the_others_typed_the_same() {
    let std = Std::read();
    let typed = |src: &str| {
        let (db, root) = alone(&std, src, &Roots::std());
        let loaded = modules::load(&db, &std, &root);
        let d = decls::collect(std.decls(), &loaded.modules, &loaded.seen, &loaded.prelude);
        let values = consts::Evaluator::new(&d, &loaded);
        let t = checker(
            &d,
            &loaded,
            &values,
            Build {
                judge: None,
                checks: Checks::CHECKED,
            },
            None,
            &d.statements,
        )
        .finish();
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        let bodies: std::collections::HashMap<String, String> = (t.fns.iter())
            .filter(|(id, _)| {
                ["apply_twice", "left", "edited", "right"].contains(&&*d.f(**id).name)
            })
            .map(|(id, f)| (d.f(*id).name.clone(), format!("{:?}", (&f.body, &f.ret))))
            .collect();
        bodies
    };
    let program = |b: &str| {
        format!(
            "fn apply_twice(f: (Int) -> Int, x: Int) -> Int = f(f(x))\n\nfn left(n: Int) -> Int = apply_twice((y) => y + n, 1)\n\nfn edited(n: Int) -> Int:\n    let g = (y: Int) => y + 1\n{b}\n\nfn right(n: Int) -> Int = apply_twice((y) => y * n, 2)\n\nprint(left(1), edited(2), right(3))\n"
        )
    };
    let after = program("    g(n) * apply_twice((z) => z, 2) + 100");
    let (was, now) = (typed(&program("    g(n) * 2")), typed(&after));
    for f in ["apply_twice", "left", "right"] {
        assert_eq!(was[f], now[f], "{f}");
    }
    assert_ne!(was["edited"], now["edited"]);
}

/// The order bodies are checked in changes no body's types or the globals: a const is the
/// global its `ConstId` names and its initializer runs in `ConstId` order, whichever body reads
/// it first, so calling `f` before `g` or after it types both, and the consts, the same.
#[test]
fn the_order_bodies_are_checked_in_changes_no_body_or_global() {
    let std = Std::read();
    let typed = |src: &str| {
        let (db, root) = alone(&std, src, &Roots::std());
        let loaded = modules::load(&db, &std, &root);
        let d = decls::collect(std.decls(), &loaded.modules, &loaded.seen, &loaded.prelude);
        let values = consts::Evaluator::new(&d, &loaded);
        let t = checker(
            &d,
            &loaded,
            &values,
            Build {
                judge: None,
                checks: Checks::CHECKED,
            },
            None,
            &d.statements,
        )
        .finish();
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        let bodies: std::collections::BTreeMap<String, String> = (t.fns.iter())
            .filter(|(id, _)| ["f", "g"].contains(&&*d.f(**id).name))
            .map(|(id, f)| (d.f(*id).name.clone(), format!("{:?}", (&f.body, &f.ret))))
            .collect();
        let consts: Vec<String> = (t.globals.iter())
            .filter(|(g, _)| matches!(g, cpl_next_ir::whole::GlobalId::Const(_)))
            .map(|(g, l)| format!("{g:?} {} {:?}", l.name, l.ty))
            .collect();
        let inits: Vec<String> = (t.main.iter())
            .map(|s| format!("{s:?}"))
            .filter(|s| s.contains("Global(Const("))
            .collect();
        (bodies, consts, inits)
    };
    let program = |calls: &str| {
        format!(
            "use std.geometry.{{PI}}\nuse std.math.{{inf}}\n\nfn f() -> F64 = PI\n\nfn g() -> Int = inf\n\nprint({calls})\n"
        )
    };
    let (fg, gf) = (typed(&program("f(), g()")), typed(&program("g(), f()")));
    assert_eq!(fg.0.len(), 2);
    assert!(fg.1.len() >= 2 && fg.2.len() >= 2, "{:?}", fg);
    assert_eq!(fg, gf);
}

/// A body that puts a function in a global's set leaves a body that reads the global typed the
/// same, whichever is checked first: the global's set is its own (`SetTy::Global`), and link
/// closes it from what the program puts in it.
#[test]
fn a_body_adding_to_a_global_set_leaves_its_readers_typed_the_same() {
    let std = Std::read();
    let program = |bump: &str| {
        format!(
            "var h = (x: Int) => x\nfn top(n: Int) -> Int = h(n)\n\nfn bump(a: Int, b: Int) -> Int:\n{bump}    max(a, b)\n\nlet g = (a: Int, b: Int) => bump(a, b)\nprint(g(1, 2), top(5))\n"
        )
    };
    let top = |src: &str| {
        let (db, root) = alone(&std, src, &Roots::std());
        let loaded = modules::load(&db, &std, &root);
        let d = decls::collect(std.decls(), &loaded.modules, &loaded.seen, &loaded.prelude);
        let values = consts::Evaluator::new(&d, &loaded);
        let t = checker(
            &d,
            &loaded,
            &values,
            Build {
                judge: None,
                checks: Checks::CHECKED,
            },
            None,
            &d.statements,
        )
        .finish();
        let ours = |m: &&cpl_next_decls::diag::Msg| {
            m.at.as_ref()
                .is_some_and(|a| &*a.item.module == modules::PROGRAM)
        };
        let ours: Vec<_> = t.errors.iter().filter(ours).collect();
        assert!(ours.is_empty(), "{ours:?}");
        (t.fns.iter())
            .find(|(id, _)| d.f(**id).name == "top")
            .map(|(_, f)| format!("{:?}", (&f.body, &f.ret)))
    };
    let (adds, reads) = (program("    h = (x: Int) => x + 1\n"), program(""));
    assert!(top(&adds).is_some());
    assert_eq!(top(&adds), top(&reads));
    let printed = |src: &str| {
        let c = compile(&std, src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
        (c.run("").output, raw(&c).output)
    };
    assert_eq!(printed(&adds), ("2 6\n".into(), "2 6\n".into()));
    assert_eq!(printed(&reads), ("2 5\n".into(), "2 5\n".into()));
}
