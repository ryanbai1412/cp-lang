//! What link reaches, and how each body is lowered and checked once.

use super::*;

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
        crate::compile(&db, &root, false, &build, None).expect("sort program must build");
        let after = db.computed();
        let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
        (n("body"), n("instance"), n("optimized_instance"))
    };
    let (first, _, _) = compiled(
        "a.cp",
        "var xs = [3, 1, 2]\nxs.sort()\nprint(xs[0])\n",
        Entry::Program,
    );
    assert!(
        first < 400,
        "a program reaching `sort` checked {first} bodies"
    );
    let src = "@test\nfn t(): assert(k(1) == 1)\n\nfn k(a: Int) -> Int:\n    a\n\nvar ys = [5, 4]\nys.sort()\nprint(k(ys[0]))\n";
    let (second, made, optimized) = compiled("b.cp", src, Entry::Program);
    assert!(second <= 3, "the second program checked {second} bodies");
    // The shared link context still carries the program root. Count the
    // repeated work until std instances can be shared across roots too.
    assert!(made <= 52, "the second program made {made} instances");
    assert!(
        optimized <= 48,
        "the second program optimized {optimized} instances"
    );
    let (test, _, _) = compiled("b.cp", src, Entry::Test("t".into()));
    assert!(test <= 3, "its test build checked {test} bodies");
}

/// A closure passed as X is a type argument of identity, even though
/// identity never calls it. Its empty capture list makes X plain.
#[test]
fn a_closure_type_argument_reads_its_captures() {
    let src = "fn identity<X>(var x: X) -> X = x\nprint(identity(n => n + 1)(5))\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let c = crate::compile(&db, &root, false, &build, None).unwrap();
    let f = c.prog.insts.iter().find(|f| f.name == "identity").unwrap();
    assert!(matches!(f.locals[0], CTy::Clo(_)));
    assert!(c.prog.plain(&f.locals[0]));
    assert!(f.drops.is_empty(), "plain closure dropped by identity");
}

/// Link refuses a fn given its own domain once and makes no instance after the refusal, so the
/// growth only a later instance reaches is not reported beside it.
#[test]
fn fn_given_its_own_domain_is_refused_once() {
    let path = "../../spec/conformance/core-08/fn-given-its-own-domain-is-refused.cp";
    let src = std::fs::read_to_string(path).unwrap();
    let (db, root) = alone(&src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let f = crate::found::found(&db, &root, &build, Some(false)).unwrap();
    assert!(f.said.iter().all(|(_, es)| es.is_empty()), "{:?}", f.said);
    let errors = f.linked.expect("linked").errors;
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = &errors[0];
    assert_eq!(error.code, cpl_diag::codes::GROWING_INSTANTIATION);
    assert!(
        error.text.contains("`f` is called with its own domain `D`"),
        "{error:?}"
    );
    assert!(error.at.is_some());
}

/// A key with no lowered fn is link's internal error, said once: link makes nothing after it.
#[test]
fn unlowered_key_is_reported_once() {
    struct Without<'r>(&'r dyn inst::Reachable, ir::FuncKey);
    impl inst::Reachable for Without<'_> {
        fn body(&self, k: &ir::FuncKey) -> Option<Arc<inst::Reached>> {
            (*k != self.1).then(|| self.0.body(k)).flatten()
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
        fn threaded(
            &self,
            key: &inst::InstKey,
            trace: Option<&Arc<inst::Trace>>,
        ) -> Result<Arc<inst::Threaded>, Box<cpl_base::msg::Msg>> {
            self.0.threaded(key, trace)
        }
        fn grown(&self, at: &inst::Pend) -> inst::Grown {
            self.0.grown(at)
        }
        fn instance(&self, key: &inst::InstKey) -> Arc<inst::Made> {
            self.0.instance(key)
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
    let (rows, puts) = Default::default();
    let v = inst::Inputs {
        globals: &puts,
        decls: &crate::inputs::LinkView::new(reached.items, reached.names, &rows, Some(&values)),
        trace: &[],
        fns: &given,
        bodies: &Without(&reached, gone.clone()),
        structs: &|s| lower::fields(reached.items, &values, s),
        checks: reached.build.checks,
    };
    let fns: Vec<ir::FuncKey> = (reached.top.funcs.iter())
        .map(|f| f.key.clone())
        .filter(|k| *k != gone)
        .collect();
    let (p, _) = inst::link(
        v,
        &crate::found::roots(&fns, reached.top.globals.len(), RootSet::Main),
        false,
    );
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

/// A run links only what main reaches: a closed fn nothing calls has no instance. A session's
/// build links it, since `Session::call` may name it (contract 7).
#[test]
fn a_regular_build_links_no_uncalled_closed_fn() {
    let linked = |roots: RootSet| {
        let (db, root) = alone(
            "fn unused(k: Int) -> Int = k + 1\nprint(2)\n",
            &Roots::std(),
        );
        let build = Build {
            roots,
            ..Build::program(None, Checks::CHECKED)
        };
        let c = crate::compile(&db, &root, false, &build, None).expect("compiles");
        let fs = c.form(Form::Raw).1;
        fs.iter().any(|f| f.name == "unused")
    };
    assert!(!linked(RootSet::Main), "a run links no uncalled fn");
    assert!(linked(RootSet::Callable), "a session links every closed fn");
}

/// A global's fn-value set is what every body of the program puts there, reached or not, so it
/// is the same in each job: a run that never calls `swap` still holds `swap`'s closure, as a
/// session that may call it does, and both key the global's members alike.
#[test]
fn a_globals_set_is_what_every_body_puts_there_in_each_job() {
    let src = "var h: Int -> Int = x => x + 1\n\nfn swap():\n    h = x => x * 2\n\nprint(h(3))\n";
    let (db, root) = alone(src, &Roots::std());
    let lambdas = |roots| {
        let build = Build {
            roots,
            ..Build::program(None, Checks::CHECKED)
        };
        let f = crate::found::found(&db, &root, &build, Some(false)).unwrap();
        let p = f.linked.expect("linked");
        let keys = p.index.into_keys();
        let lambdas = keys.filter(|k| matches!(k.func, ir::FuncKey::Lambda(_)));
        lambdas.collect::<Vec<_>>()
    };
    let run = lambdas(cpl_base::build::RootSet::Main);
    assert_eq!(run.len(), 2, "{run:?}");
    assert_eq!(run, lambdas(cpl_base::build::RootSet::Callable));
}

/// A context copy's result set is what its own body adds there, as the body group it is checked
/// in says, not a join of every copy of its fn the job reached: `ap` is linked once for each
/// copy of `adder`, each holding only the lambda that copy makes.
#[test]
fn a_context_copys_sets_are_its_own_bodys() {
    let src = "fn adder(n: Int) -> Int -> Int uses checks:\n    (y: Int) => y + n\n\nfn ap(f: Int -> Int) -> Int:\n    f(1)\n\nlet a = adder(1)\nprint(ap(a))\nwith checks(bounds: off):\n    let b = adder(2)\n    print(ap(b))\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let f = crate::found::found(&db, &root, &build, Some(false)).unwrap();
    let p = f.linked.expect("linked");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let copy = |k: &cpl_ir::prog::InstKey| match &k.func {
        ir::FuncKey::Lambda(id) => Some(id.copy),
        _ => None,
    };
    let held = |k: &cpl_ir::prog::InstKey| {
        let copies = k.sets.iter().flatten().filter_map(copy);
        copies.collect::<std::collections::BTreeSet<_>>()
    };
    let aps: Vec<_> = (p.index.keys())
        .filter(|k| matches!(k.func, ir::FuncKey::Decl(_)) && !k.sets.is_empty())
        .map(held)
        .collect();
    assert!(aps.iter().all(|h| h.len() == 1), "{aps:?}");
    assert_eq!(
        aps.iter()
            .flatten()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
}

/// Each body link reaches is lowered and marked once per build and top level: a second link of
/// the same program, with events, reads every `link_body` answer the first one made.
#[test]
fn a_second_link_of_a_build_marks_no_body_again() {
    let src = "fn twice(f: Int -> Int, x: Int) -> Int:\n    f(f(x))\n\nprint(twice((y: Int) => y + 1, 1))\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let _ = crate::found::found(&db, &root, &build, Some(false)).unwrap();
    let before = db.computed();
    let f = crate::found::found(&db, &root, &build, Some(true)).unwrap();
    assert!(f.linked.is_some_and(|p| p.errors.is_empty()));
    let after = db.computed();
    let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
    assert!(before.get("link_body").copied().unwrap_or(0) > 0);
    assert_eq!(n("link_body"), 0);
}

/// A recursive call that only forwards its callback never adds a member.
#[test]
fn forwarding_a_callback_needs_no_growth_query() {
    let src = "fn pick(n: Int, f: Int -> Int) -> Int:\n    if n == 0: return f(0)\n    pick(n - 1, f)\n\nprint(pick(3, (y: Int) => y + 1))\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let f = crate::found::found(&db, &root, &build, Some(false)).unwrap();
    let p = f.linked.expect("linked");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(p.index.keys().any(|k| !k.sets.is_empty()));
    assert_eq!(db.computed().get("grown").copied().unwrap_or(0), 0);
}

/// A closure set is a `grown` answer: a second link of the same build grows none again.
#[test]
fn a_second_link_of_a_build_grows_no_closure_set_again() {
    let src = "fn adder(k: Int) -> Int -> Int:\n    (y: Int) => y + k\n\nfn twice(f: Int -> Int, x: Int) -> Int:\n    f(f(x))\n\nprint(twice(adder(3), 1))\n";
    let (db, root) = alone(src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let first = crate::found::found(&db, &root, &build, Some(false)).unwrap();
    let p = first.linked.expect("linked");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    // The set passed to twice must include the lambda returned by adder.
    let mut members = p.index.keys().flat_map(|k| k.sets.iter().flatten());
    assert!(members.any(|m| matches!(m.func, ir::FuncKey::Lambda(_))));
    let before = db.computed();
    let f = crate::found::found(&db, &root, &build, Some(true)).unwrap();
    assert!(f.linked.is_some_and(|p| p.errors.is_empty()));
    let after = db.computed();
    let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
    assert!(before.get("grown").copied().unwrap_or(0) > 0);
    assert_eq!(n("grown"), 0);
}

/// An instance is keyed by no job: a session build, whose roots are every callable fn, reads
/// the `instance` answer of each instance a run build of the same program made, and makes only
/// those of the roots the run did not reach.
#[test]
fn a_session_build_makes_no_instance_a_run_build_made() {
    let src = "fn twice(f: Int -> Int, x: Int) -> Int:\n    f(f(x))\n\nprint(twice((y: Int) => y + 1, 1))\n";
    let (db, root) = alone(src, &Roots::std());
    let run = Build::program(None, Checks::CHECKED);
    let ran = crate::found::found(&db, &root, &run, Some(false)).unwrap();
    let ran = ran.linked.expect("linked").insts.len();
    let before = db.computed();
    let session = Build {
        roots: RootSet::Callable,
        ..run
    };
    let f = crate::found::found(&db, &root, &session, Some(false)).unwrap();
    let p = f.linked.expect("linked");
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let after = db.computed();
    let n = |q: &str| after.get(q).copied().unwrap_or(0) - before.get(q).copied().unwrap_or(0);
    assert!(before.get("instance").copied().unwrap_or(0) >= ran);
    assert_eq!(n("instance"), p.insts.len() - ran);
    assert!(before.get("threaded").copied().unwrap_or(0) >= ran);
    assert_eq!(n("threaded"), p.insts.len() - ran);
}

/// Count extra arguments per specialization, independent of link order.
fn hidden_counts(c: &Compiled, name: &str) -> Vec<usize> {
    let (p, fs) = c.form(Form::Raw);
    let mut counts: Vec<_> = fs
        .iter()
        .enumerate()
        .filter(|(_, f)| f.name == name)
        .map(|(i, _)| p.hidden[i].len())
        .collect();
    counts.sort_unstable();
    counts
}

/// Only a count that varies at run time needs to travel into a generic function.
#[test]
fn a_literal_domain_count_needs_no_hidden_parameter() {
    let src = "fn size<D: Domain>() -> Int = D.count
fn sizes(n: Int) -> Int:
    domain Fixed = 3..=7
    domain Empty = 4..2
    domain Dynamic = 3..n
    size<Fixed>() * 100 + size<Empty>() * 10 + size<Dynamic>()
print(sizes(6), sizes(4))
";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(hidden_counts(&c, "size"), [0, 0, 1]);
    assert_eq!(raw(&c).output, "503 501\n");
}

#[test]
fn a_literal_start_needs_no_hidden_parameter_even_for_a_dynamic_count() {
    let src = "fn position<D: Ordered>(x: Int) -> Int = if let i = D.at(x): i.ord else: -1
fn check(n: 1..=9):
    domain Fixed = 3..=7
    domain FromLiteral = 3..n
    domain FromInput = n..10
    print(position<Fixed>(3), position<FromLiteral>(4), position<FromInput>(5))
check(6)
check(4)
";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(hidden_counts(&c, "position"), [0, 1, 2]);
    assert_eq!(raw(&c).output, "0 1 -1\n0 -1 1\n");
}

/// Threading a domain's size reads another instance only through its key's needs, so needs
/// settled one key at a time from each instance's own answer are the hidden params the whole
/// program hands it, and each body is threaded alone with a source for every size it reads.
#[test]
fn an_instances_sizes_are_threaded_alone_from_its_callees_needs() {
    use cpl_ir::whole::DomValue;
    use std::collections::{BTreeMap, BTreeSet};
    let cases = [
        "core-02/fresh-slot-recursion",
        "core-02/existential-return",
        "core-04/value-domain-has-domain-members",
        "core-03/domain-width-roundtrip",
        "std-grid/step-on-a-cell-tuple",
        "core-04/char-domain-named-in-a-fn-body",
    ];
    for case in cases {
        let path = format!("../../spec/conformance/{case}.cp");
        let (db, root) = alone(&std::fs::read_to_string(path).unwrap(), &Roots::std());
        let build = Build::program(None, Checks::CHECKED);
        let found = crate::found::found(&db, &root, &build, Some(false)).unwrap();
        let p = (found.linked).unwrap_or_else(|| panic!("{case} links"));
        let ctx = crate::linked::LinkCtx::Program(root.clone(), build.checking(), None);
        let made: BTreeMap<_, _> = (p.index.keys())
            .map(|k| (k.clone(), crate::linked::instance(&db, &ctx, k)))
            .collect();
        let mut needs: BTreeMap<inst::InstKey, BTreeSet<DomValue>> = BTreeMap::new();
        loop {
            let get = |k: &inst::InstKey| needs.get(k).cloned().unwrap_or_default();
            let next: BTreeMap<_, _> = (made.iter())
                .map(|(k, m)| {
                    let n = cpl_link::needs_one(m, &p.global_rows, None, &get).expect("domains");
                    (k.clone(), n)
                })
                .collect();
            if next == needs {
                break;
            }
            needs = next;
        }
        let get = |k: &inst::InstKey| needs.get(k).cloned().unwrap_or_default();
        for (k, &i) in &p.index {
            let want: BTreeSet<DomValue> = p.hidden[i].iter().map(|(d, _)| d.clone()).collect();
            assert_eq!(needs[k], want, "{case}: instance {i}");
            let f = cpl_link::thread_one(&made[k], &p.global_rows, &needs[k], &get);
            let f = f.expect("made").expect("every size has a source");
            assert_eq!(
                f.func.params.len(),
                p.insts[i].params.len(),
                "{case}: instance {i}"
            );
        }
    }
}

#[test]
fn removing_a_recursive_capture_clears_the_link_error() {
    let recursive = include_str!("../../tests/programs/t24_dual_reassign.cp");
    let finite = recursive.replace("m.op(b, a)", "b * 10 + a");
    let (db, root) = alone(recursive, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let compile = || crate::compile(&db, &root, false, &build, None);
    for _ in 0..2 {
        let errors = compile().err().unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code(), Some(cpl_diag::codes::RECURSIVE_FIELD.0));
        assert_eq!(errors[0].at.as_ref().unwrap().line, 8);
        program(&db, &finite, &Roots::std());
        compile().unwrap();
        program(&db, recursive, &Roots::std());
    }
}
