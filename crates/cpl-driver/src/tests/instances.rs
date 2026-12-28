//! Instances: what link reaches, how each is lowered and checked once.

use super::*;

/// The type arguments of each instance of `name` link made for `src`, and its copy.
fn linked(src: &str, name: &str) -> Vec<(Vec<cpl_ty::ty::Ty>, u64)> {
    let (db, root) = alone(src, &Roots::std());
    let f = crate::front(
        &db,
        &root,
        &Build::program(None, Checks::CHECKED),
        Some(false),
    )
    .unwrap();
    let prog = f.linked.expect("linked");
    let mut out: Vec<_> = (prog.index.keys())
        .filter_map(|k| match k.func {
            cpl_ir::ir::FuncKey::Ctx(g, c) if f.d.f(g).name == name => Some((
                k.targs
                    .iter()
                    .map(|t| t.to_ty().unwrap())
                    .collect::<Vec<_>>(),
                c,
            )),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(ts, c)| (format!("{ts:?}"), *c));
    out.dedup();
    out
}

/// A copy check answers once the program is checked (R08.2.13) sees the program's globals and
/// lambdas, and its answer brings the ones its own body makes, each a new id.
#[test]
fn an_instance_answer_brings_the_lambdas_its_body_makes() {
    let walk = "let step = 1\nfn n<Ss>(..xs: Ss) -> Int:\n    let up = (a: Int) => a + step\n    var k = 0\n    for f in fields(xs): k += up(f.len)\n    k\n";
    let run = |main: &str, ask: Option<Vec<cpl_ty::ty::Ty>>| {
        let (db, root) = alone(&format!("{walk}\n{main}\n"), &Roots::std());
        let loaded = crate::front::load(&db, &root);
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
                bodies: &*loaded,
                consts: &values,
                keyed: &keyed,
            },
            Build::program(None, Checks::CHECKED),
            &check::Ids::default(),
            Some(crate::Seed { top: &d.statements }),
        )
        .finish();
        assert!(t.msgs.is_empty(), "{:?}", t.msgs);
        let n = (d.fns.ids())
            .find(|id| d.f(*id).name == "n" && d.of_program(d.f(*id).module))
            .expect("n");
        let key = check::body_key(d.f(n));
        let made: Vec<_> = linked(&format!("{walk}\n{main}\n"), "n")
            .into_iter()
            .map(|(ts, _)| ts)
            .collect();
        let Some(ts) = ask else {
            return (made, Vec::new(), Vec::new());
        };
        let a = checker(
            crate::CheckCx {
                d: &d,
                bodies: &*loaded,
                consts: &values,
                keyed: &keyed,
            },
            Build::program(None, Checks::CHECKED),
            &check::Ids::default(),
            Some(crate::Seed { top: &[] }),
        )
        .finish_instance(&key, &ts, &[]);
        assert!(a.msgs.is_empty(), "{:?}", a.msgs);
        assert!(a.typed.is_some(), "{:?}", a.copy);
        let had: Vec<_> = t.lambdas.iter().map(|(id, _)| *id).collect();
        (made, had, a.lambdas.iter().map(|(id, _)| *id).collect())
    };
    let (made, _, _) = run("print(n([4], [5, 6]))", None);
    let [ts] = &made[..] else { panic!("{made:?}") };
    let (_, had, brought) = run("let id = (x: Int) => x\nprint(id(1))", Some(ts.clone()));
    assert!(!had.is_empty());
    assert!(!brought.is_empty());
    assert!(
        brought.iter().all(|l| !had.contains(l)),
        "{had:?} {brought:?}"
    );
}

/// Each instance link reaches of a fn walking a type parameter's fields is checked and lowered
/// when link first reaches it, with the lambdas its body makes.
#[test]
fn each_instance_link_reaches_is_lowered_with_its_lambdas() {
    let src = "fn n<Ss>(..xs: Ss) -> Int:\n    let up = (a: Int) => a + 1\n    var k = 0\n    for f in fields(xs): k += up(f.len)\n    k\n\nprint(n([4], [5, 6]), n([1]))\n";
    let (db, root) = alone(src, &Roots::std());
    let f = crate::front(
        &db,
        &root,
        &Build::program(None, Checks::CHECKED),
        Some(false),
    )
    .unwrap();
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let made = linked(src, "n");
    assert_eq!(made.len(), 2, "{made:?}");
    for (_, c) in &made {
        let copy = (f.top.funcs.iter().chain(&f.written).map(|g| &g.key))
            .find(|k| matches!(k, cpl_ir::ir::FuncKey::Ctx(_, k) if k == c))
            .expect("the copy is lowered");
        let lambda = (f.top.funcs.iter().chain(&f.written)).any(|l| l.maker.as_ref() == Some(copy));
        assert!(lambda, "{copy:?} has no lambda");
    }
}

/// An instance copy (R08.2.13) is numbered by where its body is written and its type
/// arguments, never the `FnId` naming it in one compile: a fn added before it leaves its copy.
#[test]
fn an_instance_copy_is_kept_under_its_body_and_type_arguments() {
    let keys = |src: &str| -> Vec<(String, u64)> {
        (linked(src, "n").into_iter())
            .map(|(ts, c)| (format!("{ts:?}"), c))
            .collect()
    };
    let walk =
        "fn n<Ss>(..xs: Ss) -> Int:\n    var k = 0\n    for f in fields(xs): k += f.len\n    k\n";
    let run = "print(n([4], [5, 6]))\n";
    let was = keys(&format!("{walk}\n{run}"));
    assert!(!was.is_empty(), "{was:?}");
    let now = keys(&format!("fn before() -> Int = 1\n\n{walk}\n{run}"));
    assert_eq!(was, now);
}

/// An instance link asks for once the program is checked is checked once: asked again, it is
/// the first answer, and one the program's own check made is that copy, with no body again.
#[test]
fn an_instance_asked_twice_is_checked_once() {
    let walk =
        "fn n<Ss>(..xs: Ss) -> Int:\n    var k = 0\n    for f in fields(xs): k += f.len\n    k\n";
    let check = |src: &str, ask: Option<Vec<cpl_ty::ty::Ty>>| {
        let (db, root) = alone(src, &Roots::std());
        let loaded = crate::front::load(&db, &root);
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
                bodies: &*loaded,
                consts: &values,
                keyed: &keyed,
            },
            Build::program(None, Checks::CHECKED),
            &check::Ids::default(),
            Some(crate::Seed { top: &d.statements }),
        )
        .finish();
        assert!(t.msgs.is_empty(), "{:?}", t.msgs);
        let n = (d.fns.ids())
            .find(|id| d.f(*id).name == "n" && d.of_program(d.f(*id).module))
            .expect("n");
        let key = check::body_key(d.f(n));
        let build = Build::program(None, Checks::CHECKED);
        let body = db.get::<crate::linked::Body>(&(
            crate::linked::Scope::Program(root.clone()),
            build,
            true,
            n,
        ));
        let body = body.unwrap().expect("n has a body");
        assert!(body.0.per_instance, "n walks a type parameter's fields");
        let made = linked(src, "n");
        let Some(ts) = ask else {
            return (made, Vec::new());
        };
        let answers: Vec<_> = (0..2)
            .map(|_| {
                let a = checker(
                    crate::CheckCx {
                        d: &d,
                        bodies: &*loaded,
                        consts: &values,
                        keyed: &keyed,
                    },
                    Build::program(None, Checks::CHECKED),
                    &check::Ids::default(),
                    Some(crate::Seed { top: &[] }),
                )
                .finish_instance(&key, &ts, &[]);
                (a.copy, a.typed.is_some(), a.msgs.len())
            })
            .collect();
        (made, answers)
    };
    let (made, _) = check(&format!("{walk}\nprint(n([4], [5, 6]))\n"), None);
    let [(ts, k)] = &made[..] else {
        panic!("{made:?}")
    };
    let (_, again) = check(
        &format!("{walk}\nprint(n([4], [5, 6]))\n"),
        Some(ts.clone()),
    );
    // The program's check made no copy: link asked for it, and each fresh answer is the same
    // copy link made.
    assert_eq!(again, vec![(Some(*k), true, 0); 2]);
    let (none, fresh) = check(&format!("{walk}\nprint(1)\n"), Some(ts.clone()));
    assert!(none.is_empty(), "{none:?}");
    let [(Some(c), true, 0), (Some(d), true, 0)] = &fresh[..] else {
        panic!("{fresh:?}")
    };
    assert_eq!(c, d);
}

/// Link refuses a fn given its own domain once and makes no instance after the refusal, so the
/// growth only a later instance reaches is not reported beside it.
#[test]
fn fn_given_its_own_domain_is_refused_once() {
    let path = "../../spec/conformance/core-08/fn-given-its-own-domain-is-refused.cp";
    let src = std::fs::read_to_string(path).unwrap();
    let (db, root) = alone(&src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let f = crate::front(&db, &root, &build, Some(false)).unwrap();
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let errors = f.linked.expect("linked").errors;
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let own = Unbuilt::DomainTypeArg {
        func: "f".into(),
        domain: Some("D".into()),
    };
    assert_eq!(errors[0].refusal, Some(own), "{errors:#?}");
}

/// A key with no lowered fn is link's internal error, said once: link makes nothing after it.
#[test]
fn unlowered_key_is_reported_once() {
    struct Without<'r>(&'r dyn inst::Reachable, ir::FuncKey);
    impl inst::Reachable for Without<'_> {
        fn body(&self, k: &ir::FuncKey) -> Option<Arc<inst::Reached>> {
            (*k != self.1).then(|| self.0.body(k)).flatten()
        }
        fn instance(&self, g: ty::FnId, ts: &[ty::Ty]) -> Option<(u64, Arc<inst::Reached>)> {
            self.0.instance(g, ts)
        }
        fn impl_copy(&self, copy: &ir::FuncKey, g: ty::FnId) -> Option<ir::FuncKey> {
            self.0.impl_copy(copy, g)
        }
        fn lent_copy(
            &self,
            g: ty::FnId,
            shapes: &[Option<ty::Ty>],
        ) -> Option<(u64, Arc<inst::Reached>)> {
            self.0.lent_copy(g, shapes)
        }
    }
    let (db, root) = alone("fn g() -> Int = 1\nprint(g())\n", &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let d = db.get::<crate::linked::Declared>(&root).unwrap().0;
    let keyed = crate::linked::DbKeyed::program(&db, &root, &build);
    let values = keyed.values();
    let reached = Reached::program(&keyed, &build, &*d, &root).unwrap();
    let g = (d.fns.ids())
        .find(|&id| d.of_program(d.f(id).module) && d.f(id).name == "g")
        .unwrap();
    let gone = ir::FuncKey::Decl(g);
    let mut given = crate::inputs::Given::of(&reached.top.funcs);
    given.0.remove(&gone);
    let rows = Default::default();
    let v = inst::Inputs {
        decls: &crate::inputs::LinkView::new(reached.items, reached.names, &rows, Some(&values)),
        trace: &[],
        fns: &given,
        bodies: &Without(&reached, gone.clone()),
        structs: &|s| lower::fields(reached.items, &values, s),
    };
    let fns: Vec<ir::FuncKey> = (reached.top.funcs.iter())
        .map(|f| f.key.clone())
        .filter(|k| *k != gone)
        .collect();
    let (p, _) = inst::link(v, &roots(&fns, reached.top.globals.len()), false);
    let said: Vec<&str> = p.errors.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(said.len(), 1, "{said:#?}");
    assert!(said[0].contains("which has no lowered fn"), "{said:#?}");
}

/// `with checks(bounds: off)` reaches std's `get`, which `uses checks`, so the block's index
/// reads a copy with no key check; `sort` doesn't `uses checks`, so its own indexing keeps the
/// checked `get` (R09.1.3, R09.3.10).
#[test]
fn bounds_off_reaches_an_index_but_not_sorts_own() {
    let src = "var a = [3, 1, 2]\nlet i: Int = read()\nwith checks(bounds: off):\n    a.sort()\n    print(a[i])\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let keyed: Vec<bool> = (c.prog.insts.iter())
        .filter(|f| f.name == "get")
        .map(|f| format!("{:?}", f.body).contains("CheckKey"))
        .collect();
    assert!(keyed.contains(&true) && keyed.contains(&false), "{keyed:?}");
}

/// How many instances of `name` a build of `src` under `checks` makes.
fn made(src: &str, name: &str, checks: Checks) -> usize {
    let c = compile(src, &Roots::std(), false, None, checks).expect("compiles");
    c.prog.insts.iter().filter(|f| f.name == name).count()
}

/// The checks a release build keeps (R09.4).
fn release() -> Checks {
    use cpl_base::build::CheckName as N;
    Checks::NONE.with(N::Asserts, true).with(N::Unwrap, true)
}

/// `src`'s `pick`, a `uses checks` fn, called in `unchecked:` and outside it.
fn picked(body: &str) -> String {
    format!(
        "fn pick(a: List<Int>, i: Int) -> Int uses checks:\n{body}    return a[i]\n\nlet a = [1, 2, 3]\nlet i: Int = read()\nprint(pick(a, i))\nunchecked:\n    print(pick(a, i))\n"
    )
}

/// A `uses checks` fn whose body reaches only `bounds` is one copy across `unchecked:` and a
/// release build, whose checks differ only in what it can't reach; a checked build splits it.
#[test]
fn a_copy_keys_only_the_checks_its_body_reaches() {
    let src = picked("");
    assert_eq!(made(&src, "pick", release()), 1);
    assert_eq!(made(&src, "pick", Checks::CHECKED), 2);
}

/// A body that reaches `asserts`, which release keeps and `unchecked:` drops, still splits.
#[test]
fn a_copy_reaching_asserts_splits_under_release() {
    let src = picked("    assert i >= 0\n");
    assert_eq!(made(&src, "pick", release()), 2);
}

/// Mutually recursive `uses checks` fns settle on what both reach, `overflow` from `n - 1`:
/// release keeps it off everywhere, so one copy each; checked splits each.
#[test]
fn mutually_recursive_copies_reach_a_fixpoint() {
    let src = "fn even(n: Int) -> Int uses checks:\n    if n == 0:\n        return 1\n    return odd(n - 1)\n\nfn odd(n: Int) -> Int uses checks:\n    if n == 0:\n        return 0\n    return even(n - 1)\n\nlet n: Int = read()\nprint(even(n))\nunchecked:\n    print(even(n))\n";
    for f in ["even", "odd"] {
        assert_eq!(made(src, f, release()), 1, "{f}");
        assert_eq!(made(src, f, Checks::CHECKED), 2, "{f}");
    }
}

/// A check added to a `uses checks` callee joins its caller's reach, so the caller's copy key
/// under `unchecked:` changes from the release build's to its own.
#[test]
fn a_check_added_to_a_callee_changes_its_callers_key() {
    let program = |h: &str| {
        format!(
            "fn h(x: Int) -> Int uses checks:\n{h}    return x\n\nfn pick(x: Int) -> Int uses checks = h(x)\n\nlet x: Int = read()\nprint(pick(x))\nunchecked:\n    print(pick(x))\n"
        )
    };
    assert_eq!(made(&program(""), "pick", release()), 1);
    assert_eq!(made(&program("    assert x >= 0\n"), "pick", release()), 2);
}
