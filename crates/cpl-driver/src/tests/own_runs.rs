//! Ownership on the runners: a pattern's payload, a param nothing writes, and every release
//! ownership places, made by the engine and the C++ alike.
use super::*;

/// A plain payload a pattern binds is its copy (R05.3.5): writing the scrutinee in the arm,
/// directly or as a `mut` param, leaves it as it was, the same on every runner. A heap payload
/// is a lend of the scrutinee, so the write is E0602; one of a lent param returned still
/// borrows it (E0603).
#[test]
fn a_payload_a_pattern_binds_outlives_a_write_of_its_scrutinee() {
    let src = "enum Q = Ask(n: Int) | Skip\nvar q = Q.Ask(3)\nlet u = match q:\n    Ask(n) =>\n        q = Q.Skip\n        n\n    Skip => 0\nfn go(mut r: Q) -> Int:\n    match r:\n        Ask(n) =>\n            r = Q.Skip\n            print(n)\n            1\n        Skip => 0\nvar g = Q.Ask(4)\nprint(u, go(mut g), match g: Skip => \"skip\", Ask(_) => \"ask\")\n";
    let heap = src.replace("n: Int", "n: Str").replace("(3)", "(\"c\")");
    let said: Vec<String> = diags(&heap).iter().map(|d| d.to_string()).collect();
    assert!(said.iter().any(|d| d.contains("E0602")), "{said:?}");
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let want = "4\n3 1 skip\n";
    assert_eq!(raw(&c).output, want);
    assert_eq!(c.run("").output, want);
    let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
    let (bin, _) = cxx::build(c.cpp().unwrap().as_bytes(), &flags).expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), want);

    let lent = "enum Q = Ask(s: Str) | Skip\nfn get(x: Q) -> Str:\n    match x:\n        Ask(s) => s\n        Skip => \"none\"\nprint(get(Q.Ask(\"ab\")))\n";
    let diags = Opened::new(lent).program().err().expect("refused");
    assert!(
        (diags.iter()).any(|d| matches!(
            d.kind,
            crate::Kind::Verdict(c) if c == cpl_diag::codes::LENT_ESCAPES
        )),
        "{diags:?}"
    );
}

/// Ownership marks a heap param nothing writes as read where the caller has it; a plain
/// one is copied, and a `var` one the body writes is its own.
#[test]
fn a_param_nothing_writes_is_a_view() {
    let src = "fn pick(xs: List<Int>, n: Int, var ys: List<Int>) -> Int:\n    ys.push(n)\n    xs[0] + ys.len\n\nprint(pick([1, 2], 3, [4]))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let f = c
        .prog
        .insts
        .iter()
        .find(|f| f.name == "pick")
        .expect("pick");
    assert_eq!(f.views, [true, false, false]);
}

/// Ownership places every release (R1): the frame releases its heap locals, a discarded heap
/// value goes to a temporary it drops, and an overwrite drops the old value: first, or once
/// the new value is computed when computing it reads the old one.
#[test]
fn ownership_places_every_release() {
    let src = "fn grow(xs: List<Int>) -> List<Int>:\n    var ys = xs.clone()\n    ys.push(1)\n    ys\n\nfn f(n: Int) -> Int:\n    var xs = [n]\n    xs = grow(xs)\n    grow(xs)\n    var g = [[n]]\n    g[0] = grow(xs)\n    xs.len + g[0].len\n\nprint(f(3))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let f = c.prog.insts.iter().find(|f| f.name == "f").expect("f");
    assert!(
        !f.drops.contains(&0),
        "the Int param holds nothing: {:?}",
        f.drops
    );
    let drop_of = |s: &Stmt<CTy>| match s {
        Stmt::Drop(Place::Local(l)) => Some(*l),
        _ => None,
    };
    // `g[0] = ..` sets the cell `g` lends out, in the region's body.
    let mut bodies = vec![&f.body];
    let mut cells = 0;
    while let Some(b) = bodies.pop() {
        for (i, s) in b.iter().enumerate() {
            if let Stmt::Region { body, .. } = s {
                bodies.push(body);
                cells += 1;
            }
            if let Stmt::Let(l, _) | Stmt::Assign(Place::Local(l), _) = s {
                if f.drops.contains(l) {
                    assert_eq!(drop_of(&b[i - 1]), Some(*l), "overwrite {i}: {b:?}");
                }
            }
        }
    }
    assert!(cells > 0, "{:#?}", f.body);
    for g in &c.prog.insts {
        let heap = |e: &cpl_ir::ir::Expr<CTy>| c.prog.stores(&e.ty);
        let discards = g.body.iter().any(|s| matches!(s, Stmt::Expr(e) if heap(e)));
        assert!(!discards, "{} discards a heap value", g.name);
    }
}

/// The engine and the C++ release, at run time, every value ownership made, each at the drops
/// it placed (contract 07): an overwrite, a discard, a temporary given to a view, a global
/// with storage, a closure's captures, a closure a call made, and a frame left by `return`
/// from a loop. The engine ends holding nothing, and
/// the C++ under AddressSanitizer leaks nothing, frees nothing twice and reads nothing freed.
/// Without the drops own placed in a body the engine holds storage: the count sees a missing one.
#[test]
fn the_engine_and_the_cpp_release_every_value_ownership_made() {
    let srcs = [
        "fn f(n: Int) -> Int:\n    var r: 0..=10 = 3\n    var xs = [n]\n    xs = [n, r]\n    [r]\n    xs.len\n\nprint(f(3))\n",
        "fn made(n: Int) -> List<Int> = [k for k in 0..n]\nfn total(n: Int, xs: List<Int>) -> Int = n + xs.len\nlet ys = made(2)\nprint(total(1, made(3)), total(ys.len, ys))\n",
        "var g = [1, 2, 3]\nfn go() -> Int = g.len + 1\nprint(go())\n",
        "var g = [1, 2, 3]\nfn go() -> Int:\n    let xs = [4, 5]\n    let h = (k: Int) => k + xs.len + g.len\n    let h2 = h\n    h(1) + h2(2)\nprint(go())\n",
        "fn adder(n: Int) -> (Int) -> Int = (k: Int) => k + n\nprint(adder(2)(3) + adder(4)(g()))\nfn g() -> Int:\n    print(\"g\")\n    1\n",
        "fn first(n: Int) -> Int:\n    for i in 0..n:\n        let xs = [i, i]\n        if i == 3:\n            return xs.len + i\n    0\nprint(first(10))\n",
        "fn trade<T>(mut a: T, mut b: T):
    (a, b) = (b, a)
var rows = [[[1, 2], [3]], [[4]]]
trade(mut rows[0], mut rows[1])
rows[1][0].push(5)
assert rows[0] == [[4]] and rows[1] == [[1, 2, 5], [3]]
",
        "var row = [1]\nfor i in 1..5:\n    for j in 0..i:\n        let next = [row[0] + j]\n        row = next\nprint(row[0])\n",
        "fn take(b: List<Int>, var a: List<Int>) -> Int:\n    a.push(1)\n    a.len + b.len\nlet xs = [1, 2]\nfor i in 1..5:\n    let ys = [i]\n    print(take(xs, ys))\nprint(take(xs, xs))\n",
    ];
    let flags = [
        "-std=c++17",
        "-O1",
        "-g",
        "-fsanitize=address,undefined",
        "-fno-sanitize-recover=undefined",
        "-w",
        "-x",
        "c++",
    ];
    for src in srcs {
        let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        let (run, held) =
            cpl_engine::Engine::new(&c.prog, &c.opt).run_held(cpl_engine::RunInput::fixed(""));
        assert!(run.trap.is_none(), "{src}");
        assert_eq!(held, 0, "{src}");
        let (bin, _) = cxx::build(c.cpp().unwrap().as_bytes(), &flags).expect("g++ builds it");
        let ran = std::process::Command::new(bin)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .output()
            .expect("runs");
        let err = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success() && err.is_empty(), "{src}{err}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), run.output, "{src}");
    }
    fn unplaced(b: &mut Vec<Stmt<CTy>>) {
        b.retain(|s| !matches!(s, Stmt::Drop(_)));
        for s in b {
            match s {
                Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                    unplaced(a);
                    unplaced(b);
                }
                Stmt::Switch(_, arms) => arms.iter_mut().for_each(unplaced),
                Stmt::Region { body, .. } => unplaced(body),
                _ => {}
            }
        }
    }
    let mut c = compile(srcs[0], &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    (std::sync::Arc::make_mut(&mut c.opt)
        .iter_mut()
        .filter(|f| f.name == "f"))
    .for_each(|f| unplaced(&mut f.body));
    let (_, held) =
        cpl_engine::Engine::new(&c.prog, &c.opt).run_held(cpl_engine::RunInput::fixed(""));
    assert!(held > 0, "a missing release is seen");
}

/// A `yields lends` walk's items stay its source's: the walker releases none, so the engine
/// ends holding nothing. Each item of `windows` is a view of `a`, which `collect` then clones.
#[test]
fn the_engine_releases_no_lent_item_a_walk_hands_it() {
    let src = "let a = [1, 2, 3]\nprint(a.windows(3).collect().len, a.windows(4).collect().len)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let (run, held) =
        cpl_engine::Engine::new(&c.prog, &c.opt).run_held(cpl_engine::RunInput::fixed(""));
    assert!(run.trap.is_none());
    assert_eq!((run.output.as_str(), held), ("1 0\n", 0));
}

#[test]
fn making_a_walked_global_mutable_invalidates_the_generators_view() {
    let base = "let xs = [2, 5, 8]\nfn values() -> yields Int:\n    for x in xs: yield x\nfor x in values():\n    print(x)\n";
    let (db, root) = alone(base, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let run = || {
        crate::compile(&db, &root, false, &build, None)
            .unwrap()
            .run("")
    };
    assert_eq!(run().output, "2\n5\n8\n");
    // Only the caller changes. The generator now needs its entry snapshot.
    let edited = base.replace("let xs", "var xs") + "    xs = [99]\nprint(xs[0])\n";
    program(&db, &edited, &Roots::std());
    assert_eq!(run().output, "2\n5\n8\n99\n");
}

/// Lowering reads another instance only through what its linked body says (`Callee`), so an
/// instance lowered alone from its callees' linked bodies, its `lends` settled one key at a
/// time, is the one `lower` makes of the whole program, and its params viewed are the ones
/// its linked body says.
#[test]
fn an_instance_lowers_alone_from_its_callees_linked_bodies() {
    struct T<'a>(&'a inst::Program);
    impl cpl_own::Types for T<'_> {
        fn parts(&self, t: &CTy) -> Vec<CTy> {
            self.0.parts(t)
        }
        fn captures(&self, k: &inst::InstKey) -> Option<Vec<CTy>> {
            self.0.index.get(k).map(|_| self.0.captures(k))
        }
    }
    let cases = [
        "core-05/generic-wrapper-of-a-plain-value-lends-nothing",
        "core-06/generator-steering-item-taken-whole",
        "core-07/suspended-global-walk",
        "std-dp/backtrack-prune-list-state",
    ];
    for case in cases {
        let path = format!("../../spec/conformance/{case}.cp");
        let (db, root) = alone(&std::fs::read_to_string(path).unwrap(), &Roots::std());
        let build = Build::program(None, Checks::CHECKED);
        let found = crate::found::found(&db, &root, &build, Some(false)).unwrap();
        let linked = found.linked.expect("linked");
        let mut whole = linked.clone();
        cpl_own::lower(&mut whole);
        let mut by_key = linked.clone();
        let ctx = crate::linked::LinkCtx::Program(root.clone(), build.checking());
        crate::linked::lower::lower(&db, &ctx, &mut by_key).unwrap();
        for (i, (one, all)) in by_key.insts.iter().zip(&whole.insts).enumerate() {
            assert_eq!(one, all, "{case}: keyed instance {i}");
        }
        let canon = crate::linked::canon::assemble(&db, &ctx, &mut by_key).unwrap();
        let expected = cpl_link::canonicalize(&mut whole, &cpl_own::expand_calls).unwrap();
        assert_eq!(canon, expected, "{case}: canonical");
        assert_eq!(by_key.shares, whole.shares);
        let label = |i: usize| i.to_string();
        let opt = crate::linked::opt::assemble(&db, &ctx, &by_key, &canon, &label, None).unwrap();
        assert_eq!(
            opt,
            cpl_opt::optimize(&expected, &whole, db.log(), &label, None),
            "{case}: optimized"
        );
        let t = T(&linked);
        let n = linked.insts.len();
        let mut lends = vec![false; n];
        loop {
            let next: Vec<bool> = (0..n)
                .rev()
                .map(|i| lends[i] || cpl_own::lends(&linked.insts[i], &t, &|j| lends[j]))
                .rev()
                .collect();
            if next == lends {
                break;
            }
            lends = next;
        }
        let callee = |j: usize| cpl_own::Callee::of(&linked.insts[j], &t, lends[j]);
        for i in (0..n).rev() {
            let mut f = linked.insts[i].clone();
            cpl_own::lower_one(
                &mut f,
                &t,
                &|g| linked.global_rows[g].fixed(),
                lends[i],
                &callee,
            );
            assert_eq!(f, whole.insts[i], "{case}: instance {i}");
            assert_eq!(cpl_own::views(&linked.insts[i], &t), f.views, "{case}: {i}");
        }
    }
}
