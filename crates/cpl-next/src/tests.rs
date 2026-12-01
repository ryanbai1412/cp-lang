use super::*;
use cpl_next_ir::ir::{Place, Stmt};
use cpl_next_ir::prog::CTy;
use modules::PROGRAM;

/// `src` as the program, alone in a database with the libraries `roots` names.
/// Fn `f`'s body as its keyed answer checks it alone in the program at `root`.
fn answered(db: &Db, root: &FileId, f: ty::FnId) -> Option<check::TypedFn> {
    let key = (
        crate::linked::Scope::Program(root.clone()),
        Build::program(None, Checks::CHECKED),
        true,
        f,
    );
    db.get::<crate::linked::Body>(&key)
        .ok()
        .flatten()
        .map(|a| a.0.typed.clone())
}

/// A database with std set and a small program's std answers made once per test process; each test gets its own fork
/// (handbook/design/v2/09: a test that checks std itself is a bug).
pub(crate) fn warm() -> Db {
    static WARM: std::sync::OnceLock<Db> = std::sync::OnceLock::new();
    let db = WARM.get_or_init(|| {
        let db = Db::default();
        crate::linked::set_std(&db, &crate::front::host::std_texts(None)).unwrap();
        let root = program(&db, "print(1)\n", &Roots::std());
        let _ = crate::compile(&db, &root, false, &Build::program(None, Checks::CHECKED));
        db
    });
    db.fork()
}

fn alone(src: &str, roots: &Roots) -> (Db, FileId) {
    let db = warm();
    let root = program(&db, src, roots);
    (db, root)
}

/// `src` as the program in `db`, with the libraries `roots` names: std's answers stay.
fn program(db: &Db, src: &str, roots: &Roots) -> FileId {
    let root = FileId::new(PROGRAM);
    db.set::<Source>(root.clone(), src.into()).unwrap();
    (db.set::<crate::front::items::Libraries>(root.clone(), roots.libraries())).unwrap();
    let lacks = || crate::front::load(db, &root).missing.into_iter();
    read_missing(db, || lacks().map(|(_, p)| p).collect()).unwrap();
    root
}

fn front(src: &str, roots: &Roots, judge: Option<&Judge>, checks: Checks) -> Front {
    let (db, root) = alone(src, roots);
    crate::front(&db, &root, &Build::program(judge.cloned(), checks), None).unwrap()
}

fn compile(
    src: &str,
    roots: &Roots,
    events: bool,
    judge: Option<&Judge>,
    checks: Checks,
) -> Result<Compiled, Vec<Diag>> {
    let (db, root) = alone(src, roots);
    crate::compile(&db, &root, events, &Build::program(judge.cloned(), checks))
}

mod decls_impls;
mod decls_query;
mod events;
mod global_query;
mod libraries;
mod reach;
mod run_io;
mod stack;
mod std_bodies;
mod std_groups;
mod std_roles;

#[path = "../../cpl-cli/tests/support/cxx.rs"]
mod cxx;

/// The reference interpreter's run of `c`'s linked instances: the oracle the engine is held to.
fn raw(c: &Compiled) -> Outcome {
    let (p, fs) = c.form(Form::Raw);
    cpl_next_interp::run(p, fs, cpl_next_ir::run::RunInput::fixed(""))
        .expect("within the oracle\'s depth")
}

/// A method found in a std module the program does not load is called without loading it
/// (R11.3.4), so the modules loaded stay the ones the text names.
#[test]
fn a_method_call_loads_no_module() {
    let seen = |src: &str| {
        let f = front(src, &Roots::std(), None, Checks::CHECKED);
        assert!(f.diags.is_empty(), "{:?}", f.diags);
        f.d.seen.clone()
    };
    let g = "domain R = 0..2\ndomain C = 0..3\nlet g: [R, C]Int = [R, C] (r, c) => 10 * Int(r) + Int(c)\n";
    let called = seen(&format!("{g}print(g.transposed()[C(2), R(1)])\n"));
    assert_eq!(called, seen(&format!("{g}print(g[R(1), C(2)])\n")));
}

/// A payload a pattern binds is its copy (R05.3.2): writing the scrutinee in the arm, directly
/// or as a `mut` param, leaves it as it was, the same on every runner. One of a lent param
/// returned still borrows it (E0603).
#[test]
fn a_payload_a_pattern_binds_outlives_a_write_of_its_scrutinee() {
    let src = "enum Q = Ask(s: Str) | Skip\nvar q = Q.Ask(\"ab\")\nlet u = match q:\n    Ask(s) =>\n        q = Q.Skip\n        s\n    Skip => \"none\"\nfn go(mut r: Q) -> Int:\n    match r:\n        Ask(s) =>\n            r = Q.Skip\n            print(s)\n            1\n        Skip => 0\nvar g = Q.Ask(\"cd\")\nprint(u, go(mut g), match g: Skip => \"skip\", Ask(_) => \"ask\")\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let want = "cd\nab 1 skip\n";
    assert_eq!(raw(&c).output, want);
    assert_eq!(c.run("").output, want);
    let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
    let (bin, _) = cxx::build(c.cpp().as_bytes(), &flags).expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), want);

    use crate::facade::{Session, Snapshot};
    let lent = "enum Q = Ask(s: Str) | Skip\nfn get(x: Q) -> Str:\n    match x:\n        Ask(s) => s\n        Skip => \"none\"\nprint(get(Q.Ask(\"ab\")))\n";
    let s =
        Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", lent));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    assert!(
        (diags.iter()).any(|d| matches!(
            d.kind,
            crate::Kind::Verdict(c) if c == cpl_diag::codes::LENT_ESCAPES
        )),
        "{diags:?}"
    );
}

/// Ownership marks a heap param nothing writes as read where the caller has it; a plain
/// one is copied, and one the body writes is its own.
#[test]
fn a_param_nothing_writes_is_a_view() {
    let src = "fn pick(xs: List<Int>, n: Int, ys: List<Int>) -> Int:\n    var zs = ys\n    zs.push(n)\n    xs[0] + zs.len\n\nprint(pick([1, 2], 3, [4]))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let f = c
        .prog
        .insts
        .iter()
        .find(|f| f.name == "pick")
        .expect("pick");
    assert_eq!(f.views, [true, false, true]);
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
        let heap = |e: &cpl_next_ir::ir::Expr<CTy>| c.prog.stores(&e.ty);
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
            cpl_next_engine::run_held(&c.prog, &c.opt, cpl_next_engine::RunInput::fixed(""));
        assert!(run.trap.is_none(), "{src}");
        assert_eq!(held, 0, "{src}");
        let (bin, _) = cxx::build(c.cpp().as_bytes(), &flags).expect("g++ builds it");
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
    (c.opt.iter_mut().filter(|f| f.name == "f")).for_each(|f| unplaced(&mut f.body));
    let (_, held) =
        cpl_next_engine::run_held(&c.prog, &c.opt, cpl_next_engine::RunInput::fixed(""));
    assert!(held > 0, "a missing release is seen");
}

/// A fn's sites are its own: one written above it leaves its sites and their places as
/// they were.
#[test]
fn a_fn_above_leaves_the_sites_of_those_below() {
    let below = "fn widget(xs: List<Int>) -> Int:\n    xs[0] + xs[1]\n\nprint(widget([1, 2]))\n";
    let above = format!("fn f() -> Int: 1\n\n{below}");
    let g = |src: &str| {
        let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        let insts = &c.prog.insts;
        let g = insts.iter().find(|f| f.name == "widget").expect("widget");
        // An instance is named by what it instantiates: a fn above adds instances before it.
        let body = (insts.iter().enumerate().rev()).fold(format!("{:?}", g.body), |b, (k, f)| {
            b.replace(&format!("Inst({k})"), &format!("Inst({})", f.name))
        });
        (
            body,
            g.sites.clone(),
            g.origins.iter().map(|&o| c.line(o)).collect::<Vec<_>>(),
        )
    };
    let ((body, sites, lines), (body2, sites2, lines2)) = (g(below), g(&above));
    assert!(sites.len() > 1);
    assert_eq!((body, sites), (body2, sites2));
    assert_eq!(
        lines
            .iter()
            .map(|l| l + 2 * (*l != 0) as u32)
            .collect::<Vec<_>>(),
        lines2
    );
}

fn diags(src: &str) -> Vec<Diag> {
    compile(src, &Roots::std(), false, None, Checks::CHECKED)
        .err()
        .expect("rejected")
}

/// What compiling `src` gives: its diagnostics, or its C++ and what its run prints.
fn outcome(src: &str) -> String {
    shown(compile(src, &Roots::std(), true, None, Checks::CHECKED))
}

/// A compile's diagnostics, or its C++ and what its run prints.
fn shown(compiled: Result<Compiled, Vec<Diag>>) -> String {
    match compiled {
        Ok(c) => {
            let o = raw(&c);
            let funcs = c.form(Form::Raw).1;
            let events: String = o.events.iter().map(|e| e.line(funcs) + "\n").collect();
            format!("{}\n{}{events}{}", c.cpp(), o.output, o.trap.is_some())
        }
        Err(ds) => ds.iter().map(|d| format!("{d}\n")).collect(),
    }
}

/// std.math's float fns and roundings run alike in the interpreter and the engine, and a
/// rounding past `Int` traps in both.
#[test]
fn float_intrinsics_agree_across_engines() {
    let src = "print(sqrt(16), sin(0), cos(0.0), atan2(1, 1), hypot(3, 4), exp(0), ln(1.0))\n\
print((-2.5).floor, (-2.5).ceil, (-2.5).round, (2.5).round, (-2.5).trunc)\n\
print(1e300.floor)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let (raw, engine) = (raw(&c), c.run(""));
    let want = "4.0000000000 0.0000000000 1.0000000000 0.7853981634 5.0000000000 \
1.0000000000 0.0000000000\n-3 -2 -3 3 -2\n";
    assert_eq!(raw.output, want);
    assert_eq!(engine.output, want);
    let fault = |o: &Outcome| o.trap.as_ref().map(|t| t.fault);
    assert_eq!(fault(&raw), Some(cpl_next_ir::ops::Fault::F64PastInt));
    assert_eq!(fault(&raw), fault(&engine));
}

/// std's CP `Show` for `F64` writes what C's `%.*f` writes (`ops::f64_text`), on both
/// engines: fractions, halves, values past `Int`, subnormals, zero and the infinity.
#[test]
fn f64_show_agrees_with_printf() {
    let src = "var x = 0.0\nvar step = 1.0\nvar big = 1.0 / 3.0\nvar small = 2.0 / 3.0\n\
for i in 0..120:\n    x = x * -1.37 + step\n    step = step * 0.71\n    big = big * 1024.0\n    \
small = small * 0.0009765625\n    print(x, precision: i % 18)\n    print(big, precision: i % 4)\n    \
print(small, precision: 100)\n";
    let (mut x, mut step, mut big, mut small) = (0.0f64, 1.0f64, 1.0f64 / 3.0, 2.0f64 / 3.0);
    let mut want = String::new();
    for i in 0..120 {
        x = x * -1.37 + step;
        step *= 0.71;
        big *= 1024.0;
        small *= 0.0009765625;
        for (v, d) in [(x, i % 18), (big, i % 4), (small, 100)] {
            want.push_str(&cpl_next_ir::ops::f64_text(v, d));
            want.push('\n');
        }
    }
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, want);
    assert_eq!(c.run("").output, want);
}

/// A struct's derived `Eq` and `Ord` declare every parameter, so one named by more than a
/// letter (`Elem`, std.tree's `Pre`) is no unknown type.
#[test]
fn derived_impls_declare_parameters_of_any_name() {
    let src = "struct Bx<Elem>:\n    x: Elem\nif Bx(x: 1) == Bx(x: 1) and Bx(x: 1) < Bx(x: 2):\n    print(1)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "1\n");
    assert_eq!(c.run("").output, "1\n");
}

/// An impl `let`'s value is read for the domain parameters its fn needs, as a written body is:
/// `let count = 1 << B.count` makes `B` a domain parameter, so `B.count` needs no written bound.
#[test]
fn an_impl_lets_value_gives_its_parameter_an_implied_domain() {
    let src = "struct Sub<B>(bits: Int)\nimpl Index for Sub<B>:\n    let count = 1 << B.count\n    @get fn ord(self) -> Int = bits\n    fn nth(k: Int) -> Sub<B> = Sub(k)\ndomain V = 0..3\nprint(Sub<V>.count)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "8\n");
}

/// Std read once is a value no program changes: programs compiled one after another
/// against it each get what they get against a std of their own.
#[test]
fn programs_against_one_std_are_as_if_each_were_alone() {
    let programs = [
        include_str!("../tests/programs/n_bound_02_for_walks_through_the_bound.cp"),
        include_str!("../tests/programs/a_check_08_wrong_arg_count.cp"),
        include_str!("../tests/programs/n_assoc_type.cp"),
        "let xs = [3, 1, 2]\nprint(xs.sorted())\n",
        "let a = 1\nlet = 2\n",
    ];
    let shared: Vec<String> = programs.iter().map(|p| outcome(p)).collect();
    for (p, got) in programs.iter().zip(&shared) {
        assert_eq!(got, &outcome(p), "{p}");
    }
}

/// The checks optimized IR leaves out in the program's own code, by kind and line.
fn proved(src: &str) -> Vec<(cpl_next_ty::intr::CheckKind, u32)> {
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let main = c.prog.main;
    (c.proved().iter())
        .filter(|p| p.func == main)
        .map(|p| {
            (
                p.kind,
                c.line(c.prog.insts[p.func].origins[p.site as usize]),
            )
        })
        .collect()
}

/// A check is left out only where a fact proves it: `i` from `0..n` is a position of
/// `[0..n]` and `n - i` is in `1..=n`, but past the end of either it stays.
#[test]
fn facts_leave_out_only_the_checks_they_prove() {
    use cpl_next_ty::intr::CheckKind::{Key, RangeStore};
    let head = "let n: 1..=10 = read()\nvar walk: List<1..=n> = []\nvar nxt: [0..n]0..=n = 0\n";
    let at = |body: &str| proved(&format!("{head}{body}\n"));
    assert_eq!(
        at("for i in 0..n: walk.push(n - i)"),
        [(RangeStore, 4), (RangeStore, 4)]
    );
    assert_eq!(at("for i in 0..=n: walk.push(n - i)"), [(RangeStore, 4)]);
    assert_eq!(
        at("for i in 0..n: nxt[i] = i + 1"),
        [
            (Key, 4),
            (Key, 4),
            (Key, 4),
            (RangeStore, 4),
            (RangeStore, 4)
        ]
    );
    assert_eq!(
        at("for i in 0..n: nxt[i + 1] = i"),
        [(Key, 4), (Key, 4), (RangeStore, 4), (RangeStore, 4)]
    );
}

/// The prover gives up after its steps run out, and giving up only keeps a check: `r = a` needs
/// `a >= 0`, and asserts on `width` other values tried first, `width` wide and 5 deep, leave
/// that fact last. Narrow, both ends of the store's check go; wide, `a <= 100` still goes but
/// `a >= 0` stays, and the program still compiles and runs the same.
#[test]
fn a_proof_past_the_provers_steps_keeps_its_check() {
    use cpl_next_ty::intr::CheckKind::RangeStore;
    let program = |width: usize| {
        let names: Vec<Vec<String>> = (0..5)
            .map(|d| (0..width).map(|k| format!("x{d}_{k}")).collect())
            .collect();
        let mut src = String::from("let a: Int = read()\n");
        for n in names.iter().flatten() {
            src += &format!("let {n}: Int = read()\n");
        }
        for b in &names[0] {
            src += &format!("assert a >= {b}\n");
        }
        for w in names.windows(2) {
            for (hi, lo) in w[0].iter().flat_map(|h| w[1].iter().map(move |l| (h, l))) {
                src += &format!("assert {hi} >= {lo}\n");
            }
        }
        src += "assert a >= 0\nassert a <= 100\nvar r: 0..=100 = 0\nr = a\nprint(r)\n";
        let line = src.lines().count() as u32 - 1;
        (src, line, 1 + 5 * width)
    };
    for (width, dropped) in [(1, 2), (8, 1)] {
        let (src, line, reads) = program(width);
        let at_store = (proved(&src).iter())
            .filter(|p| **p == (RangeStore, line))
            .count();
        assert_eq!(at_store, dropped, "width {width}");
        let c = compile(&src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        let input = vec!["7"; reads].join(" ");
        assert_eq!(c.run(&input).output, "7\n", "width {width}");
    }
}

/// A diagnostic's span is in the user's file, past the modules placed before it.
/// Link stops at an instantiation that does not end, leaving a partial program; ownership
/// walks none of it, so link's error is the program's one diagnostic. Growth through a
/// trait's fn is the one check's R08.2.10 edges do not follow yet (decision 722).
#[test]
fn an_instantiation_that_does_not_end_is_links_one_error() {
    let src = "trait Foo:\n    fn f(self) -> Int\nstruct Box<T>:\n    v: T\n\
               fn go<T: Foo>(x: T) -> Int = x.f()\nimpl Foo for Box<T>:\n    \
               fn f(self) -> Int = go(Box(v: self))\nimpl Foo for Int:\n    \
               fn f(self) -> Int = self\nprint(go(Box(v: 1)))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].starts_with("link: program:5:1: E0319"), "{ds:#?}");
}

/// A fn passing itself a closure that holds its own function argument grows without end:
/// check's R08.2.10 edges find it before link instantiates anything (decision 722).
#[test]
fn a_closure_wrapped_on_every_call_is_checks_one_error() {
    let src = include_str!("../tests/programs/t05_recursive_closure.cp");
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].starts_with("check: program:12:5: E0319"), "{ds:#?}");
}

#[test]
fn diagnostic_is_placed_in_the_program() {
    let src = "let a = 1\nlet b = 2\nprint(a +  zz)\n";
    let d = &diags(src)[0];
    let at = d.at.as_ref().expect("placed");
    assert_eq!((at.file.as_str(), at.line, at.col), (PROGRAM, 3, 12));
    assert_eq!(&src[at.span.start as usize..at.span.end as usize], "zz");
    assert_eq!(
        d.to_string(),
        "check: program:3:12: E0201: no `zz` in scope, and not in the stdlib (yet)\n  = help: declare it first: `let zz = todo`"
    );
}

/// A bound a default's expression leaves is placed in the default, not by the caller's item
/// (R06.1.5).
#[test]
fn a_defaults_bound_is_placed_in_the_default() {
    let src = "fn g<T>(xs: List<T>, of: T -> F64 = x => F64(x)) -> F64 = 0.0\nprint(g([\"a\"]))\n";
    let d = &diags(src)[0];
    let at = d.at.as_ref().expect("placed");
    assert_eq!((at.file.as_str(), at.line, at.col), (PROGRAM, 1, 42), "{d}");
}

/// A fn refused as declared is that one refusal: its body and its calls say nothing more.
#[test]
fn a_refused_fn_is_one_refusal() {
    let src = "@cache\nfn f(n: Int) -> Int = n + nope\nprint(f(3) + 1, f(true).len)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["decls: program:1:1: slice: decorator `@cache`"]);
}

/// A diagnostic is data: its code, its place in its file and, for a refusal, the feature.
#[test]
fn a_diagnostic_is_its_code_place_and_feature() {
    let json = |src: &str| (diags(src).iter().map(|d| d.json())).collect::<Vec<_>>();
    let verdict = &json("print(1)\nlet x: Int = \"a\"\n")[0];
    for part in [
        r#""code":"E0302""#,
        r#""file":"program""#,
        r#""line":2"#,
        r#""refusal":null"#,
    ] {
        assert!(verdict.contains(part), "{part} in {verdict}");
    }
    let refusal = &json("let x = 1.5\nprint(x % 2.0)\n")[0];
    for part in [
        r#""code":"E0501""#,
        r#""refusal":"FloatOperator""#,
        r#""text":"check: program:2:7: slice: "#,
    ] {
        assert!(refusal.contains(part), "{part} in {refusal}");
    }
}

/// A refusal under a written type, on a `let` or a lambda's parameter, prints its feature
/// text: a refusal re-reported by its text alone was an empty E9999 (core-01/mod-pow).
#[test]
fn a_refusal_prints_its_feature_text() {
    let src = "type Z = Str of \"01\"\nlet x: Z = \"0\"\nlet f = (y: Z) => y\nprint(x)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert!(ds.iter().all(|d| !d.contains("E9999")), "{ds:?}");
    let typed = |line: u32| format!("check: program:{line}:");
    for line in [2, 3] {
        let at = ds.iter().find(|d| d.starts_with(&typed(line)));
        assert!(
            at.is_some_and(|d| d.contains("slice: type Alphabet")),
            "line {line}: {ds:?}"
        );
    }
}

/// A `let .. else` of an error binds its name to the error: its uses say nothing more.
#[test]
fn a_let_else_of_an_error_binds_the_error() {
    let src = "let order = nope(3) else:\n    return\nprint(order[0], order.len)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:1:13: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: declare it first: `let nope = todo`"]);
}

/// A `let` of a refused value leaves its name the error, so its uses say nothing more.
#[test]
fn a_refused_value_leaves_its_name_the_error() {
    let only_refusals = |src: &str| {
        let ds = diags(src);
        assert!(
            ds.iter().all(Diag::is_refusal),
            "{:?}",
            ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
        );
    };
    only_refusals("struct P<T>:\n    a: T\nlet v = P<Int>\nlet q = v + 1\nprint(q.nope)\n");
}

/// `x = v` with no `x` declared says so once, as old does: the later use says nothing more.
#[test]
fn a_name_assigned_before_it_is_declared_is_one_error() {
    let ds: Vec<String> = diags("x = 5\nprint(x)\n")
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds, ["check: program:1:1: E0201: `x` is assigned before it is declared\n  = help: a name is declared where it first gets a value: `let x = ...`"]);
}

/// A spelling from another language gets the habit table's help, as old gives it.
#[test]
fn a_foreign_name_gets_its_habit_help() {
    use cpl_diag::habits::{help, Kind};
    for (src, name, kind) in [
        ("print(stoi(\"3\"))\n", "stoi", Kind::Call),
        ("print(True)\n", "True", Kind::Value),
    ] {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        let want = format!(
            "no `{name}` in scope\n  = help: {}",
            help(kind, name).unwrap()
        );
        assert!(ds.len() == 1 && ds[0].ends_with(&want), "{src}: {ds:?}");
    }
}

/// `None` beside an operand that is the error is the error, and so is the comparison.
#[test]
fn none_beside_an_error_says_nothing_more() {
    let src = "print(nope(3) == None)\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:1:7: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: declare it first: `let nope = todo`"]);
}

/// A missing impl is named at its root, in the spelling the program writes: `print(xs)` on a
/// `List<?Int>` is `?Int` lacking `Show`, not the pack of arguments lacking `ShowAll` (R10.3.7).
#[test]
fn a_missing_impl_names_the_part_that_lacks_it() {
    for (src, at) in [
        ("let xs: List<?Int> = [None]\nprint(xs)\n", "2:1"),
        ("let x: ?Int = None\nprint(1, x, sep: \",\")\n", "2:1"),
        (
            "let xs: List<List<?Int>> = [[None]]\nprint(\"{xs}\")\n",
            "2:7",
        ),
    ] {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        assert_eq!(
            ds,
            [format!(
                "check: program:{at}: E0606: `?Int` does not implement `Show`"
            )]
        );
    }
}

/// A refused local item shadows the name outside (std.geometry's `Pt`): its uses are the error.
#[test]
fn a_refused_local_item_shadows_and_says_nothing_more() {
    let src = "use std.geometry.{Pt}\nfn f() -> Int:\n    struct Pt: v: Int, w: Int\n    let p = Pt(1, 4)\n    p.w\nprint(f())\n";
    let ds = diags(src);
    assert!(
        ds.len() == 1 && ds[0].is_refusal(),
        "{:?}",
        ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

/// Type arguments on an unknown name report the unknown name, not a refusal.
#[test]
fn type_arguments_on_an_unknown_name_report_the_name() {
    let src = "fn f<K>() -> Int:\n    var m = HashMop<K, Int>()\n    0\nprint(f<Int>())\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(
        ds,
        ["check: program:2:13: E0201: no `HashMop` in scope\n  = help: did you mean `HashMap`?"]
    );
}

/// A refused domain is the error: its uses give no verdict of their own.
#[test]
fn uses_of_a_refused_domain_say_nothing_more() {
    let src = "domain R = 0..2\ndomain P = R | R\nlet q = P(1)\nprint(P.count + q)\n";
    let verdicts: Vec<String> = (diags(src).iter())
        .map(|d| d.to_string())
        .filter(|d| !d.contains("slice:"))
        .collect();
    assert_eq!(verdicts, Vec::<String>::new());
}

/// Assigning, or lending `mut`, a place that is the error says nothing more.
#[test]
fn writing_an_error_place_says_nothing_more() {
    let only_refusals = |src: &str| {
        let ds = diags(src);
        assert!(
            ds.len() == 1 && ds[0].is_refusal(),
            "{:?}",
            ds.iter().map(|d| d.to_string()).collect::<Vec<_>>()
        );
    };
    only_refusals("struct P<T>:\n    a: T\nvar p = P<Int>\np += 10\nprint(p)\n");
    let lent: Vec<String> = (diags("var b = [3, 1, 2]\nreverse(mut nope(b))\nprint(b[0])\n"))
        .iter()
        .map(|d| d.to_string())
        .filter(|d| d.starts_with("check: program"))
        .collect();
    assert_eq!(lent, ["check: program:2:13: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: declare it first: `let nope = todo`"]);
}

/// A bound test that fails to check leaves the branch it narrows unchecked: it relies on
/// the bound.
#[test]
fn a_bound_test_in_error_says_nothing_of_its_branch() {
    let src = "trait Ch:\n    fn ch(self) -> Int\nfn f<M>(m: M) -> Int:\n    if M: Nope:\n        return m.ch()\n    0\nprint(f(3))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(ds, ["check: program:4:11: E0204: unknown trait `Nope`"]);
}

/// `in` with an operand that is the error is the error, as `binary` is.
#[test]
fn in_beside_an_error_says_nothing_more() {
    let ds: Vec<String> = (diags("let b = nope(3) in [1, 2]\nprint(b)\n").iter())
        .map(|d| d.to_string())
        .collect();
    assert_eq!(ds, ["check: program:1:9: E0201: no `nope` in scope, and not in the stdlib (yet)\n  = help: declare it first: `let nope = todo`"]);
}

/// A lowered fn's locals keep their source names, so what reads the IR can name them.
#[test]
fn a_lowered_local_keeps_its_name() {
    let src =
        "fn f(xs: List<Int>) -> Int:\n    let total = xs[0] + xs[1]\n    total\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    assert_eq!(g.names.len(), g.locals.len());
    for n in ["xs", "total"] {
        assert!(g.names.iter().any(|m| m == n), "{n} in {:?}", g.names);
    }
}
/// A lowered expression keeps the node it came from, so what reads the IR can place it.
#[test]
fn a_lowered_expr_keeps_its_site() {
    let src = "fn f(xs: List<Int>) -> Int:\n    xs[0] + xs[1]\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let ret = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Return(Some(e)) => Some(e),
            _ => None,
        })
        .expect("f returns");
    let at = &g.sites[ret.site as usize];
    assert_ne!(ret.site, 0);
    assert_eq!(
        (at.item.name.as_ref(), at.span.end - at.span.start),
        ("f", "xs[0] + xs[1]".len() as u32)
    );
}
/// A lowered loop keeps the node of its body, where a message on the whole loop is placed.
#[test]
fn a_lowered_loop_keeps_its_body_site() {
    let src = "fn f(n: Int) -> Int:\n    var i = 0\n    while i < n:\n        i += 1\n    i\nprint(f(3))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let site = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Loop(_, _, s) => Some(*s),
            _ => None,
        })
        .expect("f loops");
    assert_ne!(site, 0);
    assert_eq!(g.sites[site as usize].item.name.as_ref(), "f");
}
/// A lowered walk keeps the node of its body, where a message on the whole walk is placed.
#[test]
fn a_lowered_walk_keeps_its_body_site() {
    let src = "fn f(xs: List<Int>) -> Int:\n    var s = 0\n    for x in xs:\n        s += x\n    s\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let (site, body) = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Region {
                site, body_site, ..
            } => Some((*site, *body_site)),
            _ => None,
        })
        .expect("f walks xs");
    assert!(body != 0 && body != site);
    assert_eq!(g.sites[body as usize].item.name.as_ref(), "f");
}
/// A cell of a type parameter is written through its `IndexedMut` bound, and the key's
/// domain comes through the bound's supertraits.
#[test]
fn a_cell_of_a_type_parameter_is_written_through_its_bound() {
    let src = "fn w<S: IndexedMut<D, T>, D: Domain, T>(mut s: S, i: Int, x: T):\n    s[s.keys.nth(i)] = x\nvar q = [1, 2, 3]\nw(mut q, 1, 9)\nprint(q[1])\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
}
#[test]
fn syntax_error_is_placed_in_the_program() {
    let d = &diags("let a = 1\nlet = 2\n")[0];
    let at = d.at.as_ref().expect("placed");
    assert_eq!(
        (d.stage, at.file.as_str(), at.line),
        (Stage::Syntax, PROGRAM, 2)
    );
    assert!(d.code().is_some(), "{d}");
}

/// A tuple pattern reads a record's fields in order (R02.5.5).
#[test]
fn a_tuple_pattern_reads_a_record() {
    let src = "fn f(x: Int) -> (root: Int, size: Int) = (root: x, size: x * 2)\n\
let (r, s) = f(3)\n\
var t = 0\n\
for (a, b) in [f(1), f(2)]: t += a * b\n\
print(r, s, t)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "3 6 10\n");
    assert_eq!(c.run("").output, "3 6 10\n");
}

/// `trait HasW: w: Int` is a field requirement, the same as a bodiless `@get fn w(self) -> Int`:
/// a bound gives `x.w`, and a record or an impl'd struct meets it (R08.1.7).
#[test]
fn a_trait_field_is_a_field_requirement() {
    let src = "trait HasW: w: Int\n\
fn weight<T: HasW>(x: T) -> Int = x.w\n\
struct Road: w: Int, len: Int\n\
impl HasW for Road\n\
print(weight((w: 3, z: 1)), weight(Road(4, 9)))\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "3 4\n");
    assert_eq!(c.run("").output, "3 4\n");
}

/// `x == None` tests presence, as the pattern `None` does, so `T` needs no `Eq` (R02.4.5).
#[test]
fn comparing_with_none_needs_no_eq() {
    let src = "struct F(f: Int -> Int)\n\
let a: ?F = None\n\
let b: ?F = Some(F(x => x + 1))\n\
if a == None and b != None and not (None == b):\n    print(b!.f(1))\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "2\n");
    assert_eq!(c.run("").output, "2\n");
}

/// Types told apart only by which domain a position counts share one representation, which
/// link decides once: `S<P>` and `S<Q>` map to the same type for every backend.
/// A list of a ranged `Int` and a list of `Int` lie in memory alike, so they share one
/// representation: C++ names one struct for both and passes one where the other is wanted.
#[test]
fn a_ranged_int_shares_the_representation_of_an_int() {
    let src =
        "var x: 0..=10 = 5\nvar xs: List<0..=10> = List.new()\nxs.push(x)\nvar ys: List<Int> = List.new()\nys.push(x)\nprint(xs.get(0) + ys.get(0))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let list = |t: &CTy, ranged: bool| matches!(t, CTy::Struct(_, ts, _) if ts.len() == 1 && matches!(ts[0], CTy::Range(..)) == ranged && matches!(ts[0], CTy::Range(..) | CTy::Int));
    let all: Vec<&CTy> = (c.prog.insts.iter())
        .flat_map(|f| f.locals.iter().chain([&f.ret]))
        .collect();
    let ranged = all.iter().find(|t| list(t, true)).expect("a List<0..=10>");
    let plain = all
        .iter()
        .find(|t| list(t, false) && c.prog.rep(t) == c.prog.rep(ranged));
    assert!(
        plain.is_some(),
        "no List<Int> shares {ranged:?}: {:?}",
        c.prog.shares
    );
}

#[test]
fn types_told_apart_by_domains_share_a_representation() {
    let src = "struct S<P>:\n    at: [P]Int\nfn a(k: Int) -> S<_>:\n    domain P = 0..k\n    S<P>([P] _ => 1)\nfn b(k: Int) -> S<_>:\n    domain Q = 0..k\n    S<Q>([Q] _ => 2)\nlet s = a(3)\nlet t = b(2)\nprint(s.at.len, t.at.len)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let doms =
        |t: &CTy| matches!(t, CTy::Struct(_, ts, _) if ts.iter().any(|t| matches!(t, CTy::Dom(_))));
    let ss: Vec<&CTy> = (c.prog.insts.iter())
        .find(|f| f.name == "a")
        .into_iter()
        .chain(c.prog.insts.iter().filter(|f| f.name == "b"))
        .map(|f| &f.ret)
        .filter(|t| doms(t))
        .collect();
    assert_eq!(
        ss.len(),
        2,
        "a and b return S over their own domains: {ss:?}"
    );
    assert_ne!(ss[0], ss[1]);
    assert_eq!(c.prog.rep(ss[0]), c.prog.rep(ss[1]), "{:?}", c.prog.shares);
}

/// A body an edit leaves alone checks to the same typed body, with the lambdas and set calls
/// it makes keeping their ids: each is named by the body that makes it. The edit changes the
/// body's length; spans count from each item's start, and a blank line parts items.
#[test]
fn an_edit_to_one_body_leaves_the_others_typed_the_same() {
    let typed = |src: &str| {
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
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            build,
            &check::Ids::default(),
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

/// A body's ranges keep the ids an earlier check gave them under where the body is written,
/// not its `FnId`: a fn added before them renumbers every `FnId` and moves none of them.
#[test]
fn a_fn_added_before_others_leaves_their_range_ids() {
    let ranges = |src: &str| {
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
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            build,
            &check::Ids::default(),
            Some(crate::Seed { top: &d.statements }),
        )
        .finish();
        assert!(t.msgs.is_empty(), "{:?}", t.msgs);
        let mut by: Vec<(String, Vec<String>)> = (d.fns.ids())
            .filter(|id| ["left", "right"].contains(&&*d.f(*id).name))
            .filter(|id| d.of_program(d.f(*id).module))
            .filter_map(|id| answered(&db, &root, id).map(|f| (id, f)))
            .map(|(id, f)| {
                let shown = format!("{:?}", f.locals);
                let ids = (shown.split("RangeOf(Body(").skip(1))
                    .map(|r| r.split(')').next().unwrap_or("").to_string())
                    .collect();
                (d.f(id).name.clone(), ids)
            })
            .collect();
        by.sort();
        by
    };
    let fns = "fn left(n: Int) -> Int:\n    let a: 0..n = 0\n    let b: 0..n = 0\n    a + b\n\nfn right(n: Int) -> Int:\n    let c: 0..n = 0\n    c\n\nprint(left(3), right(4))\n";
    let was = ranges(fns);
    assert!(was.iter().all(|(_, r)| !r.is_empty()), "{was:?}");
    let before = "fn before(n: Int) -> Int:\n    let z: 0..n = 0\n    z\n\n";
    let now = ranges(&format!("{before}{fns}"));
    assert_eq!(was, now);
}

/// The type arguments of each instance of `name` link made for `src`, and its copy.
fn linked(src: &str, name: &str) -> Vec<(Vec<cpl_next_ty::ty::Ty>, u64)> {
    let (db, root) = alone(src, &Roots::std());
    let f = crate::front(
        &db,
        &root,
        &Build::program(None, Checks::CHECKED),
        Some(false),
    )
    .unwrap();
    let (prog, _) = f.linked.expect("linked");
    let mut out: Vec<_> = (prog.index.keys())
        .filter_map(|k| match k.func {
            cpl_next_ir::ir::FuncKey::Ctx(g, c) if f.d.f(g).name == name => {
                Some((k.targs.iter().map(|t| t.to_ty()).collect::<Vec<_>>(), c))
            }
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
    let run = |main: &str, ask: Option<Vec<cpl_next_ty::ty::Ty>>| {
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
            &d,
            &loaded,
            crate::check::Answers {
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
            &d,
            &loaded,
            crate::check::Answers {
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
            .find(|k| matches!(k, cpl_next_ir::ir::FuncKey::Ctx(_, k) if k == c))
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
    let check = |src: &str, ask: Option<Vec<cpl_next_ty::ty::Ty>>| {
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
            &d,
            &loaded,
            crate::check::Answers {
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
                    &d,
                    &loaded,
                    crate::check::Answers {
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

/// A body that puts a function in a global's set leaves a body that reads the global typed the
/// same, whichever is checked first: the global's set is its own (`SetTy::Global`), and link
/// closes it from what the program puts in it.
#[test]
fn a_body_adding_to_a_global_set_leaves_its_readers_typed_the_same() {
    let program = |bump: &str| {
        format!(
            "var h = (x: Int) => x\nfn top(n: Int) -> Int = h(n)\n\nfn bump(a: Int, b: Int) -> Int:\n{bump}    max(a, b)\n\nlet g = (a: Int, b: Int) => bump(a, b)\nprint(g(1, 2), top(5))\n"
        )
    };
    let top = |src: &str| {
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
            &d,
            &loaded,
            crate::check::Answers {
                consts: &values,
                keyed: &keyed,
            },
            Build::program(None, Checks::CHECKED),
            &check::Ids::default(),
            Some(crate::Seed { top: &d.statements }),
        )
        .finish();
        let ours = |m: &&cpl_next_decls::diag::Msg| {
            m.at.as_ref()
                .is_some_and(|a| &*a.item.module == modules::PROGRAM)
        };
        let ours: Vec<_> = t.msgs.iter().filter(ours).collect();
        assert!(ours.is_empty(), "{ours:?}");
        let top = (d.fns.ids()).find(|id| d.f(*id).name == "top");
        let shown = top.and_then(|id| answered(&db, &root, id));
        shown.map(|f| format!("{:?}", (&f.body, &f.ret)))
    };
    let (adds, reads) = (program("    h = (x: Int) => x + 1\n"), program(""));
    assert!(top(&adds).is_some());
    assert_eq!(top(&adds), top(&reads));
    let printed = |src: &str| {
        let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
        (c.run("").output, raw(&c).output)
    };
    assert_eq!(printed(&adds), ("2 6\n".into(), "2 6\n".into()));
    assert_eq!(printed(&reads), ("2 5\n".into(), "2 5\n".into()));
}

/// A session answers from its snapshot alone: a changed program is a new snapshot sharing std,
/// and the old session's answers stay what they were.
#[test]
fn slow_a_session_answers_from_its_snapshot() {
    use crate::facade::{Layer, Session, Snapshot, Verdict};
    let ok = Snapshot::new(crate::facade::World::Closed).with_file("program.cp", "print(1 + 2)\n");
    let bad = ok.with_file("program.cp", "print(nope)\n");
    let (ok, bad) = (Session::open(ok), Session::open(bad));
    assert_eq!(ok.verdict("program.cp"), Verdict::Accepted);
    assert_eq!(
        ok.program("program.cp", &cpl_next_base::build::Entry::Program)
            .map(|p| p.run("").output)
            .ok(),
        Some("3\n".into())
    );
    assert_eq!(bad.verdict("program.cp"), Verdict::Rejected);
    let said: Vec<_> = (bad.diagnostics("program.cp", Layer::Typed).iter())
        .map(|d| d.code.0)
        .collect();
    assert_eq!(said, ["E0201"]);
    assert_eq!(ok.verdict("program.cp"), Verdict::Accepted);
}

#[test]
fn hover_and_definition_read_the_scope_and_signatures() {
    use crate::facade::{Session, Snapshot};
    use cpl_contract::Typed;
    let src = "/// Doubles `n`.\n///\n/// cost: O(1)\nfn twice(n: Int) -> Int:\n    n * 2\n\nprint(twice(3))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let call = src.rfind("twice").unwrap() as u32 + 2;
    let h = s.hover("program.cp", call).unwrap();
    assert_eq!(h.text, "fn twice(n: Int) -> Int");
    assert_eq!(&src[h.span.start as usize..h.span.end as usize], "twice");
    assert!(
        h.doc.as_deref().is_some_and(|d| d.contains("Doubles")),
        "{:?}",
        h.doc
    );
    assert_eq!(h.cost.as_deref(), Some("O(1)"));
    assert_eq!((h.typed, h.signature), (Some(Typed::Fn), true));
    let d = s.definition("program.cp", call).unwrap();
    assert_eq!(d.path, "program.cp");
    assert_eq!(&src[d.span.start as usize..][..2], "fn");
    let local = src.find("n * 2").unwrap() as u32;
    assert!(s.hover("program.cp", local).is_none());
    let print = s
        .definition("program.cp", src.find("print").unwrap() as u32)
        .unwrap();
    assert_eq!(print.path, "std/show.cp");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(&print.path)).unwrap();
    let declared = &text[print.span.start as usize..print.span.end as usize];
    assert!(declared.contains("pub fn print<"), "{declared}");
}

/// Calls `f` with each call to an instance in `b`: the callee and its arguments.
fn each_inst_call(b: &[Stmt<CTy>], f: &mut dyn FnMut(usize, &[cpl_next_ir::ir::Arg<CTy>])) {
    use cpl_next_ir::ir::{Arg, Expr, Target, EK};
    fn expr(e: &Expr<CTy>, f: &mut dyn FnMut(usize, &[Arg<CTy>])) {
        let args = |xs: &[Arg<CTy>], f: &mut dyn FnMut(usize, &[Arg<CTy>])| {
            for a in xs {
                if let Arg::Value(x) = a {
                    expr(x, f)
                }
            }
        };
        match &e.kind {
            EK::Call(t, xs, _) => {
                if let Target::Inst(g) = t {
                    f(*g, xs)
                }
                args(xs, f)
            }
            EK::Intr(_, xs, _) => args(xs, f),
            EK::CallValue(g, xs, _) => {
                expr(g, f);
                args(xs, f)
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| expr(x, f)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
            _ => {}
        }
    }
    for s in b {
        match s {
            Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Yield(e) => expr(e, f),
            Stmt::Fact(e) | Stmt::Check { cond: e, .. } | Stmt::Return(Some(e)) => expr(e, f),
            Stmt::If(c, x, y) => {
                expr(c, f);
                each_inst_call(x, f);
                each_inst_call(y, f);
            }
            Stmt::Loop(x, y, _) => {
                each_inst_call(x, f);
                each_inst_call(y, f);
            }
            Stmt::Switch(c, arms) => {
                expr(c, f);
                arms.iter().for_each(|a| each_inst_call(a, f));
            }
            Stmt::Region {
                args, body, target, ..
            } => {
                if let cpl_next_ir::ir::Target::Inst(g) = target {
                    f(*g, args)
                }
                each_inst_call(body, f)
            }
            Stmt::Event(cpl_next_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter().for_each(|x| expr(x, f))
            }
            _ => {}
        }
    }
}

/// An `Arg::View` goes only to a param its callee views (contract 07): a place viewed at the
/// call but given to a param the callee owns is copied in. `print` of several values recurses
/// through `Pack.write_all`, whose `self` a viewed `Pack.write_to` owns no longer.
#[test]
fn a_view_goes_only_to_a_viewed_param() {
    use cpl_next_ir::ir::Arg;
    let src = "struct P:\n    a: Int\n    b: Int = 2\nprint(P(a: 1).b, 3, 4)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    for fs in [&c.prog.insts, &c.canon, &c.opt] {
        let mut bad = Vec::new();
        for f in fs.iter() {
            each_inst_call(&f.body, &mut |g, xs| {
                for (k, a) in xs.iter().enumerate() {
                    if matches!(a, Arg::View(_)) && fs[g].views.get(k) != Some(&true) {
                        bad.push(format!("{} param {k}", fs[g].name));
                    }
                }
            });
        }
        assert!(bad.is_empty(), "views given to owned params: {bad:?}");
    }
}

/// A lambda's identity holds only the sets its IR names, read off the IR's structure: a string
/// in its body that reads like a set parameter names none, so the closure a recursive call
/// passes stays one instance.
#[test]
fn a_lambdas_identity_reads_its_ir_not_its_text() {
    let src = "fn walk(n: Int, f: Int -> ()):\n    f(n)\n    if n > 0:\n        walk(n - 1, x => print(\"SetParam(0)\", x))\n\nwalk(2, x => print(x))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.run("").output, "2\nSetParam(0) 1\nSetParam(0) 0\n");
}

/// A default lambda read in a generic caller is an instance per the caller's type arguments
/// (`by: T -> K = x => x` of `sort`), not one of an error type that sorts nothing.
#[test]
fn a_default_lambda_in_a_generic_fn_has_the_callers_types() {
    let src =
        "fn f<T: Ord>(mut xs: List<T>):\n    xs.sort()\nvar a = [3, 1, 2]\nf(mut a)\nprint(a)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.error_typed(), Vec::<String>::new());
    assert_eq!(c.run("").output, "1 2 3\n");
}

/// An operator's trait argument takes the marks of the argument that fills it, so `small +
/// large.rev` calls the `Add<Rev<lent List>>` instance; the verifier names an argument whose
/// type is not its param's.
#[test]
fn a_trait_argument_takes_the_marks_of_its_argument() {
    let src = "let small = [1, 2]\nlet large = [4, 3]\nprint(small + large.rev)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let g = c.prog.globals.len();
    let bad = cpl_next_ir::verify::instances(&c.prog.insts, cpl_next_ir::verify::Stage::Raw, g);
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(c.run("").output, "1 2 3 4\n");
}

#[test]
fn slow_type_at_reads_the_typed_tree() {
    use crate::facade::{Session, Snapshot};
    let src = "fn twice(n: Int) -> Int:\n    n * 2\n\nlet b = 3 < 4\nlet c = twice(3)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    assert!(s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .is_ok());
    let at = |text: &str| {
        s.type_at("program.cp", src.find(text).unwrap() as u32)
            .map(|t| t.text())
    };
    assert_eq!(at("n * 2").as_deref(), Some("Int"));
    assert_eq!(at("< 4").as_deref(), Some("Bool"));
    assert_eq!(at("twice(3)").as_deref(), Some("Int"));
    assert!(s.type_at("program.cp", src.len() as u32).is_none());
    let int = s
        .type_at("program.cp", src.find("twice(3)").unwrap() as u32)
        .unwrap();
    assert_eq!(
        (int.range(), int.decl(), int.args().len()),
        (Some((None, None)), None, 0)
    );
    let whole = cpl_diag::Span::new(0, src.len() as u32);
    let outermost: Vec<String> = (s.types_in("program.cp", whole).iter())
        .filter(|(span, _)| src[span.start as usize..].starts_with("3 < 4"))
        .map(|(_, t)| t.text())
        .collect();
    assert_eq!(outermost, ["Bool", "Int"]);
    let src = "struct P:\n    a: Int\nlet p = P(a: 1)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let p = s
        .type_at("program.cp", src.find("P(a").unwrap() as u32)
        .unwrap();
    let decl = p.decl().unwrap();
    assert_eq!(
        (p.text(), decl.line, decl.head.as_str()),
        ("P".into(), 1, "struct P")
    );
    let members: Vec<String> = p.members().into_iter().map(|(n, _)| n).collect();
    assert!(
        members.contains(&"a".into()) && members.contains(&"eq".into()),
        "{members:?}"
    );
    assert!(p.implements("Eq") && !p.implements("NoSuchTrait"));
}

#[test]
fn complete_lists_the_scope_names_a_prefix_starts() {
    use crate::facade::{Session, Snapshot};
    let src =
        "fn twice(n: Int) -> Int:\n    n * 2\n\nfn triple(n: Int) -> Int:\n    n * 3\n\nlet c = twi";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let names = |at: usize| -> Vec<String> {
        s.complete("program.cp", at as u32)
            .iter()
            .map(|(n, _)| n.to_string())
            .collect()
    };
    assert_eq!(names(src.len()), ["twice"]);
    let t = names(src.len() - 2);
    assert!(
        t.contains(&"triple".into())
            && t.contains(&"twice".into())
            && t.iter().all(|n| n.starts_with('t'))
    );
    let print = s.complete("program.cp", src.find("fn twice").unwrap() as u32);
    assert!(print
        .iter()
        .any(|(n, i)| *n == "print" && i.module == "std.show"));
}

#[test]
fn assigning_a_let_offers_var() {
    use crate::facade::{Session, Snapshot};
    let src = "let total = 1\nfn bump() -> Int:\n    total = 2\n    total\nprint(bump())\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::ASSIGN_TO_LET))
        .expect("E0405");
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "declare `total` with `var`");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(edits, [("let", "var")]);
    assert_eq!(d.labels.len(), 1);
}

#[test]
fn a_question_in_a_condition_offers_none_as_false() {
    use crate::facade::{Session, Snapshot};
    let src = "fn first(xs: List<Int>) -> ?Bool:\n    if xs.first()? > 0:\n        return true\n    false\nprint(first([1]))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::QUESTION_IN_CONDITION))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "treat `None` as false");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(edits, [("xs.first()? > 0", "(xs.first()? > 0) ?? false")]);
}

#[test]
fn an_unknown_std_name_offers_its_use_line() {
    use crate::facade::{Session, Snapshot};
    let src = "// mo\nprint(mo_order(3))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME),
        )
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    assert_eq!(fix.title, "add `use std.mo.{mo_order}`");
    let ((span, new), mut fixed) = (&fix.edits[0], src.to_string());
    fixed.replace_range(span.start as usize..span.end as usize, new);
    assert_eq!(fixed, "// mo\nuse std.mo.{mo_order}\nprint(mo_order(3))\n");
}

#[test]
fn an_unknown_name_offers_the_closest_in_scope() {
    use crate::facade::{Session, Snapshot};
    let src = "let total = 1\nprint(totl)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::UNRESOLVED_NAME),
        )
        .unwrap_or_else(|| panic!("{diags:?}"));
    assert_eq!(d.help.as_deref(), Some("did you mean `total`?"), "{d:?}");
    let fix = d.fixes.first().expect("a fix");
    let edits: Vec<_> = (fix.edits.iter())
        .map(|(span, new)| (&src[span.start as usize..span.end as usize], new.as_str()))
        .collect();
    assert_eq!(
        (fix.title.as_str(), edits),
        ("change to `total`", vec![("totl", "total")])
    );
}

#[test]
fn slow_dump_ir_prints_each_stage_and_a_rejections_diagnostics() {
    let open = |src: &str| {
        facade::Session::open(
            facade::Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src),
        )
    };
    let s = open("fn twice(n: Int) -> Int = n * 2\nprint(twice(3))\n");
    for stage in [
        IrStage::Raw,
        IrStage::Owned,
        IrStage::Canonical,
        IrStage::Optimized,
    ] {
        let text = s.ir("program.cp", stage).unwrap();
        assert!(text.contains("\"twice\""), "{stage:?}: {text}");
    }
    assert_ne!(
        s.ir("program.cp", IrStage::Raw).unwrap(),
        s.ir("program.cp", IrStage::Owned).unwrap()
    );
    assert!(open("print(nope)\n")
        .ir("program.cp", IrStage::Owned)
        .is_err());
    assert_eq!(IrStage::named("optimized"), Some(IrStage::Optimized));
    assert_eq!(IrStage::named("opt"), None);
}

#[test]
fn slow_dump_own_shows_what_each_binding_freezes_and_lends() {
    let open = |src: &str| {
        facade::Session::open(
            facade::Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src),
        )
    };
    let src = "fn f(n: Int) -> Int:\n    var xs = [n, 2]\n    let v = xs.rev\n    fn put(i: Int):\n        xs[i] = i\n    put(0)\n    xs.len\nprint(f(1))\n";
    let text = open(src).ir("program.cp", IrStage::Borrows).unwrap();
    // A view freezes and lends its source; a nested fn lends its captures but freezes none.
    assert!(text.contains(" v: frozen [xs] lent [xs]"), "{text}");
    assert!(text.contains(" put: frozen [] lent [xs]"), "{text}");
    // A file body's `let` is a global, shown where it is first written.
    let top = open("var xs = [1, 2]\nlet v = xs.rev\nprint(v.len)\n");
    let text = top.ir("program.cp", IrStage::Borrows).unwrap();
    assert!(text.contains(" v: frozen [xs] lent [xs]"), "{text}");
    assert!(open("print(nope)\n")
        .ir("program.cp", IrStage::Borrows)
        .is_err());
}

#[test]
fn a_lends_without_its_arrow_offers_to_insert_it() {
    use crate::facade::{Session, Snapshot};
    let src = "domain V = 1..=4\nvar a: [V]Int = 0\nfn get(xs: [V]Int, l: V) lends Int = xs[l]\nprint(get(a, 1))\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(|d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::REMOVED_SYNTAX))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let fix = d.fixes.first().expect("a fix");
    let ((span, new), mut fixed) = (&fix.edits[0], src.to_string());
    fixed.replace_range(span.start as usize..span.end as usize, new);
    assert_eq!(fix.title, "write `-> lends`");
    assert!(
        fixed.contains("fn get(xs: [V]Int, l: V) -> lends Int = xs[l]"),
        "{fixed}"
    );
}

/// A storage past the judge's memory fails, by one rule on the interpreter, the engine and the
/// C++: `n` cells of `Layouts::cell_bytes` each, a `Bool` taking one byte and an `Int` eight.
#[test]
fn a_storage_past_the_judges_memory_fails_alike_everywhere() {
    let judge = Judge {
        name: "test".into(),
        memory_mb: 1,
    };
    let past = cpl_next_ir::ops::Fault::PastMemoryLimit.code();
    for (fill, n, fails) in [
        ("0", 100_000, false),
        ("0", 200_000, true),
        ("false", 200_000, false),
    ] {
        let src = format!("let a = List.filled(read(), {fill})\nprint(a.len)\n");
        let c =
            compile(&src, &Roots::std(), false, Some(&judge), Checks::CHECKED).expect("compiles");
        let input = n.to_string();
        let (p, fs) = c.form(Form::Raw);
        for o in [
            cpl_next_interp::run(p, fs, c.input(&input)).expect("within the oracle\'s depth"),
            c.run(&input),
        ] {
            assert_eq!(
                o.trap.as_ref().map(|t| t.code()),
                fails.then_some(past),
                "{fill} {n}"
            );
        }
        let (bin, _) = cxx::build(
            c.cpp().as_bytes(),
            &["-std=c++17", "-O1", "-w", "-x", "c++"],
        )
        .expect("g++ builds it");
        let mut run = std::process::Command::new(bin);
        let ran = (run
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped()))
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut ch| {
            use std::io::Write;
            ch.stdin
                .take()
                .expect("stdin")
                .write_all(input.as_bytes())?;
            ch.wait_with_output()
        })
        .expect("runs");
        let err = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(
            err.starts_with(&format!("trap: {past}")),
            fails,
            "{fill} {n}: {err}"
        );
    }
}

#[test]
fn slow_the_memory_limit_is_the_judge_the_snapshot_is_built_for() {
    use crate::facade::{Session, Snapshot};
    let src =
        "let n: 1..=1e9 = read()\ndomain V = 0..n\nlet a: [V]Int = [V].filled(0)\nprint(a[V(0)])\n";
    let base = Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src);
    let over = |s: Snapshot| {
        (Session::open(s).units("program.cp").1.iter()).any(|d| d.json().contains("E0904"))
    };
    assert!(!over(base.clone()), "no judge, no memory limit");
    assert!(over(base.with_judge("test", 256)));
    assert!(!over(base.with_judge("test", 1 << 20)));
}

/// `<` is the `@operator("<")` trait's fn: a bound on another trait of the same name gives none.
#[test]
fn an_operator_is_its_operator_trait_not_a_trait_of_its_name() {
    let src = "trait Ord:\n    fn lt(self, other: Self) -> Bool\n\nfn less<T: Ord>(a: T, b: T) -> Bool = a < b\nprint(less(1, 2))\n";
    let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
    assert_eq!(
        ds,
        [
            "check: program:5:7: E0606: `Int` does not implement `Ord`",
            "check: program:4:39: E0606: `T` has no `impl Ord`, which `<` needs (R08.1.5)",
        ]
    );
}

/// A release build keeps only the checks a `with checks(..: on)` keeps (R09.4.1): division by
/// zero gives 0 and an `assert` is skipped, but one kept on still traps, alike on the
/// interpreter, the engine and the C++.
#[test]
fn release_keeps_only_the_checks_turned_on() {
    let src = "let z = 0\nprint(7 / z, 7 % z)\nassert z == 1, \"off in release\"\nprint(1)\n\
with checks(asserts: on):\n    assert z == 1, \"kept\"\nprint(2)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::NONE).expect("compiles");
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "0 0\n1\n");
        let assert = cpl_next_ir::ops::Fault::Check(cpl_next_ty::intr::CheckKind::Assert);
        assert_eq!(o.trap.map(|t| t.fault), Some(assert));
    }
    let (bin, _) = cxx::build(
        c.cpp().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert!(!ran.status.success());
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "0 0\n1\n");
    let checked = compile(src, &Roots::std(), false, None, Checks::CHECKED);
    let o = raw(&checked.expect("compiles"));
    assert_eq!(
        o.trap.map(|t| t.fault),
        Some(cpl_next_ir::ops::Fault::DivisionByZero)
    );
}

/// Each fn is listed under the item that writes it, a struct's methods under the struct's
/// item, so a per-item query finds an item's fns and each fn's item.
#[test]
fn each_item_lists_the_fns_it_writes() {
    let src = "struct P:\n    x: Int\n    fn get(self) -> Int = self.x\nfn twice(p: P) -> Int = p.get() * 2\nprint(twice(P(3)))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let d = &*f.d;
    let named = |n: &str| {
        let mut ids = d.fns.ids();
        ids.find(|&i| d.f(i).name == n && d.f(i).module == d.program)
            .unwrap()
    };
    let (get, twice) = (named("get"), named("twice"));
    assert!(d.fns_of(&d.f(get).item).contains(&get));
    assert!(d.fns_of(&d.f(twice).item).contains(&twice));
    assert_ne!(d.f(get).item, d.f(twice).item);
    for (item, fs) in &d.item_fns {
        fs.iter().for_each(|&i| assert_eq!(&d.f(i).item, item));
    }
}

/// A view, a lazy std seq and a closure stored past its frame each lend their source: writing
/// or escaping it is rejected (wrong-accepted after 12be3511f until fd3058663).
#[test]
fn a_lent_source_cannot_be_written_or_escaped() {
    let cases = [
        (
            "var xs = [3, 1, 2]\nlet w = xs[0..2]\nxs.push(4)\nprint(w.sum())\n",
            "program:3:",
            "E0602",
        ),
        (
            "use std.seq.{map}\nvar xs = [1, 2, 3]\nlet f = map(xs, x => x + 1)\nxs.push(9)\nvar n = 0\nfor _ in f:\n    n += 1\nprint(n)\n",
            "program:4:",
            "E0602",
        ),
        (
            "var fs: List<Int -> Int> = []\nfn mk(n: Int):\n    var k = n\n    fs.push(x => x + k)\n    k += 1\nmk(5)\nprint(fs[0](1))\n",
            "program:4:",
            "E0603",
        ),
    ];
    for (src, at, code) in cases {
        let ds: Vec<String> = diags(src).iter().map(|d| d.to_string()).collect();
        assert!(
            ds.iter().any(|d| d.contains(at) && d.contains(code)),
            "{code} at {at}: {ds:?}\n{src}"
        );
    }
}

/// A lambda names the copy it is written in as its maker: a `uses` fn's copy under a context
/// value makes its own lambda, and one at top level is made by it.
#[test]
fn a_lambda_names_the_copy_that_makes_it() {
    let src = "fn add(n: Int) -> Int uses io:\n    let h = (k: Int) => k + n + io.base\n    h(1)\nlet t = (k: Int) => k * 2\nprint(add(2), t(3))\nwith io(base: 1):\n    print(add(2))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let makers: Vec<ir::FuncKey> = (f.top.funcs.iter().chain(&f.written))
        .filter(|g| matches!(g.key, ir::FuncKey::Lambda(_)) && g.line != 0)
        .filter(|g| {
            let maker = g.maker.as_ref().expect("a lambda has a maker");
            f.top.funcs.iter().any(|w| &w.key == maker) || f.written.iter().any(|w| &w.key == maker)
        })
        .filter_map(|g| g.maker.clone())
        .collect();
    let add = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "add" && g.line != 0)
        .and_then(|g| g.key.decl())
        .expect("add is lowered");
    assert!(makers.contains(&ir::FuncKey::Main), "{makers:?}");
    assert!(makers.contains(&ir::FuncKey::Decl(add)), "{makers:?}");
    assert!(
        makers
            .iter()
            .any(|k| matches!(k, ir::FuncKey::Ctx(g, _) if *g == add)),
        "{makers:?}"
    );
}

/// The checks a program is built with come from its snapshot (contract 0): the same file is
/// a release build in one snapshot and a checked one in the other.
#[test]
fn slow_the_snapshot_says_which_checks_a_build_keeps() {
    use crate::facade::{Session, Snapshot};
    let src = "let z = 0\nprint(7 / z)\nprint(1)\n";
    let file = Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src);
    let ran = |s: &Snapshot| {
        Session::open(s.clone())
            .program("program.cp", &cpl_next_base::build::Entry::Program)
            .map(|p| p.run(""))
    };
    let release = ran(&file.with_checks(Checks::NONE)).expect("compiles");
    assert_eq!(
        (release.output.as_str(), release.trap.is_none()),
        ("0\n1\n", true)
    );
    let checked = ran(&file).expect("compiles");
    assert_eq!(
        (checked.output.as_str(), checked.trap.is_some()),
        ("", true)
    );
}

#[test]
fn a_struct_built_from_a_lent_field_points_at_it() {
    use crate::facade::{Session, Snapshot};
    let src = "struct W<T>:\n    pub var buf: List<T>\n    pub var n: Int\n\nimpl<T> W<T>:\n    pub fn take(mut self) -> W<T>:\n        let out = W(buf, n)\n        buf = []\n        out\n\nvar q = W([1, 2], 2)\nprint(q.take().n)\n";
    let s = Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
    let diags = s
        .program("program.cp", &cpl_next_base::build::Entry::Program)
        .err()
        .expect("refused");
    let d = (diags.iter())
        .find(
            |d| matches!(d.kind, crate::Kind::Verdict(c) if c == cpl_diag::codes::USED_WHILE_LENT),
        )
        .expect("E0602");
    let at: Vec<_> = (d.labels.iter())
        .map(|l| &src[l.span.start as usize..l.span.end as usize])
        .collect();
    assert_eq!(at, ["buf"], "{d:?}");
    assert!(
        d.help.as_deref().is_some_and(|h| h.contains("`.take()`")),
        "{d:?}"
    );
}

/// An id's number orders nothing: with std's keys interned in reverse, so every std fn,
/// struct, trait, const and context has another number, programs compile to the same C++,
/// print the same and say the same (contracts/02-declarations.md, "Ids").
#[test]
fn slow_ids_numbered_in_reverse_change_no_output() {
    let renumbered = |src: &str| {
        let (db, root) = alone(src, &Roots::std());
        db.set::<crate::front::StdKeysSalt>((), 1).unwrap();
        shown(crate::compile(
            &db,
            &root,
            true,
            &Build::program(None, Checks::CHECKED),
        ))
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/conformance/");
    for case in [
        "core-13/struct-fn-field-one-closure-no-std-function.cp",
        "std-algebra/closure-op-keeps-std-self-fns.cp",
        "core-08/trait-bare-name-param-wins.cp",
        "core-08/fn-type-impl-has-trait-default-methods.cp",
        "core-04/library-domain-generic-members.cp",
        "core-08/getter-trait-param-through-seq-element.cp",
        "core-08/impl-choice-must-meet-the-associated-type-bound.cp",
    ] {
        let src = std::fs::read_to_string(format!("{root}{case}")).expect(case);
        assert_eq!(outcome(&src), renumbered(&src), "{case}");
    }
}

/// Closure sets reach their fixpoint without a read being noted once per path to it: an
/// argument's reads are a set, so nested callees whose arguments read each other's sets stay
/// linear (`SeqFold`'s monoid closures took minutes when they were not).
#[test]
fn closure_sets_settle_without_repeating_reads() {
    let src = "use std.lazy.{SeqFold}\nvar s = SeqFold<Int>(+, [1, 2, 3])\nprint(s)\ns.push(4)\nprint(s)\n";
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(outcome(src)));
    let out = (rx.recv_timeout(std::time::Duration::from_secs(60)))
        .expect("SeqFold's closure sets settle within a minute");
    assert!(out.contains("3 elements\n4 elements\n"), "{out}");
}

/// Where own copies a value only because its type is a type parameter's, at an instance where
/// it is a heap value (R05.2.2): a deep copy the program text doesn't show. The integrator's full
/// fresh run writes `tests/hidden-generic-copies.txt` from `--dump-own`, and debt-ratchet's
/// `next_hidden_generic_copies` counts it. This is the fast local guard, not the count: over
/// the std model cases and core-05's ownership cases, each site found must be listed.
#[test]
fn slow_hidden_generic_copies_are_listed() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let passing = std::fs::read_to_string(here.join("tests/passing.txt")).unwrap();
    let ids: Vec<&str> = (passing.lines())
        .filter(|l| l.starts_with("std-models/") || l.starts_with("core-05/"))
        .collect();
    let workers = 4;
    let found: std::collections::BTreeSet<String> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..workers)
            .map(|w| {
                let ids = &ids;
                s.spawn(move || {
                    let base = facade::Snapshot::new(facade::World::Closed);
                    let mut session = facade::Session::open(base.clone());
                    let mut found = std::collections::BTreeSet::new();
                    for id in ids.iter().skip(w).step_by(workers) {
                        let path = here.join("../../spec/conformance").join(id);
                        let Ok(src) = std::fs::read_to_string(&path) else {
                            continue;
                        };
                        session = session.at(base.with_file("program.cp", &src));
                        let Ok(text) = session.ir("program.cp", IrStage::Borrows) else {
                            continue;
                        };
                        found.extend(
                            (text.lines())
                                .filter_map(|l| l.strip_prefix("hidden copy "))
                                .map(str::to_string),
                        );
                    }
                    found
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    let listed =
        (std::fs::read_to_string(here.join("tests/hidden-generic-copies.txt"))).unwrap_or_default();
    let unlisted: Vec<&String> = (found.iter())
        .filter(|l| !listed.lines().any(|m| m == l.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "own copies hidden at sites tests/hidden-generic-copies.txt doesn't list (classify the \
         read for its instance's type, or `.clone()` it): {unlisted:?}"
    );
}

/// Own's answer is the program's alone: each fresh build of the cursor walk says the one E0602,
/// in the same words, and no E0603 for the `while let` binding, which is new each round (R05.5.3).
#[test]
fn owns_answer_is_the_same_on_every_build() {
    let src =
        include_str!("../../../spec/conformance/core-05/lent-var-cursor-loop-keeps-the-loan.cp");
    let said = || -> Vec<String> { diags(src).iter().map(|d| d.to_string()).collect() };
    let runs: Vec<Vec<String>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..4)
            .map(|_| s.spawn(|| (0..5).map(|_| said()).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(runs.len(), 20);
    let want = [
        "own: program:17:9: E0602: `b` is written here while `x`, which borrows it, is still used",
    ];
    for r in &runs {
        assert_eq!(r, &want);
    }
}

/// A `while let` binding is a new one each round, so its read in the step that makes the next
/// cursor is its last: the cursor stored in the `var` borrows the box, not the binding (R05.5.3).
#[test]
fn a_while_let_binding_is_new_each_round() {
    let src = "struct Box:\n    var xs: List<Int>\n    fn cur(self, i: Int) -> lends ?Cur = if i < xs.len: Some(Cur(self, i)) else: None\n    fn next_cursor(self, c: Cur) -> lends ?Cur = if c.id + 1 < xs.len: Some(Cur(self, c.id + 1)) else: None\npub struct Cur:\n    b: Box\n    id: Int\nfn f():\n    var b = Box([1, 2, 3])\n    var c = b.cur(0)\n    while let x = c:\n        print(x.id)\n        c = b.next_cursor(x)\nf()\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "0\n1\n2\n");
    assert_eq!(c.run("").output, "0\n1\n2\n");
}

/// S1 (structure.md): a fn's checked body is the same answered alone as in the whole program's
/// check, whatever else is checked with it. Each fn here reads another's answer: a callee's
/// result's fresh domain (`-> S<_>`), a top-level value a later statement types, a lambda, a
/// library constant.
#[test]
fn each_body_answered_alone_is_its_answer_in_the_whole_program() {
    let src = "use std.geometry.{PI}\nvar v = []\nv.push(3)\nfn a() -> Int = b() + 1\nfn b() -> Int = v[0] + 1\nfn c(n: Int) -> Int = a() * n\nfn d() -> F64 = PI * 2.0\nfn e() -> Int = [1, 2].map(x => x + 1)[0]\nfn f() -> Int = [3].map(y => y * a())[0]\nstruct S<P>:\n    pub at: [P]Int\nfn make(k: Int) -> S<_>:\n    domain P = 0..k\n    S<P>([P] p => p.ord * 2)\nfn g() -> Int = make(3).at.len\nprint(c(2), e(), f(), d(), g())\n";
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
    let mine: Vec<_> = (d.fns.ids())
        .filter(|f| d.of_program(d.f(*f).module) && d.f(*f).owner.is_none())
        .collect();
    let whole = checker(
        &d,
        &loaded,
        crate::check::Answers {
            consts: &values,
            keyed: &keyed,
        },
        Build::program(None, Checks::CHECKED),
        &check::Ids::default(),
        Some(crate::Seed { top: &d.statements }),
    )
    .finish();
    let ours = |m: &&cpl_next_decls::diag::Msg| {
        (m.at.as_ref()).is_some_and(|a| &*a.item.module == modules::PROGRAM)
    };
    let errors: Vec<_> = whole.msgs.iter().filter(ours).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(mine.len(), 8);
    let answer = |db: &Db, root: &FileId, f: ty::FnId| {
        answered(db, root, f).map(|tf| format!("{:?}", (&tf.body, &tf.ret)))
    };
    // Every body answered in declaration order, then each asked first of a fresh database, and
    // all asked in reverse: a body's answer is the same whichever is asked first.
    let forward: Vec<_> = mine.iter().map(|&f| answer(&db, &root, f)).collect();
    for (&f, a) in mine.iter().zip(&forward) {
        assert!(a.is_some(), "{}", d.f(f).name);
        let (first, at) = alone(src, &Roots::std());
        assert_eq!(&answer(&first, &at, f), a, "{}", d.f(f).name);
    }
    let (back, at) = alone(src, &Roots::std());
    for (&f, a) in mine.iter().zip(&forward).rev() {
        assert_eq!(&answer(&back, &at, f), a, "{}", d.f(f).name);
    }
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let out = "10 2 15 6.2831853072 3\n";
    assert_eq!((c.run("").output, raw(&c).output), (out.into(), out.into()));
}

#[test]
fn slow_a_constant_cycle_is_said_once_whatever_its_order() {
    use crate::facade::{Layer, Session, Snapshot};
    for src in [
        "const A = B + 1\nconst B = A + 1\nprint(A)\n",
        "const B = A + 1\nconst A = B + 1\nprint(B)\n",
    ] {
        let s =
            Session::open(Snapshot::new(crate::facade::World::Closed).with_file("program.cp", src));
        let said: Vec<_> = (s.diagnostics("program.cp", Layer::Typed).iter())
            .map(|d| d.code.0)
            .collect();
        assert_eq!(said, ["E0209", "E0209"], "{src}");
    }
}
