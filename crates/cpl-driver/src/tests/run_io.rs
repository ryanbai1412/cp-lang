//! Running on streamed input and output (R10.4).

use super::*;

/// Input streamed as the program reads gives what the same bytes given whole give, on the
/// reference interpreter and the engine.
#[test]
fn streamed_input_reads_as_fixed_input_does() {
    use cpl_engine::{Io, Limits, RunInput};
    struct Trickle(Vec<u8>, usize);
    impl std::io::Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some(&b) = self.0.get(self.1) else {
                return Ok(0);
            };
            buf[0] = b;
            self.1 += 1;
            Ok(1)
        }
    }
    let src = "let n: 1..=100 = read()\nlet xs: [n]Int = read()\nprint(n, xs)\n";
    let text = b"3\n1 2  3\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    let fixed = || RunInput {
        io: Io::Fixed(text.to_vec()),
        limits: Limits::default(),
        out: None,
        log: None,
    };
    let streamed = || RunInput {
        io: Io::Stream(Box::new(Trickle(text.to_vec(), 0))),
        limits: Limits::default(),
        out: None,
        log: None,
    };
    let want = cpl_interp::run(p, fs, fixed()).expect("within the oracle\'s depth");
    assert!(
        want.trap.is_none() && !want.output.is_empty(),
        "{}",
        want.output
    );
    let runs = [
        cpl_interp::run(p, fs, streamed()).expect("within the oracle\'s depth"),
        cpl_engine::run(&c.prog, &c.opt, streamed()),
        cpl_engine::run(&c.prog, &c.opt, fixed()),
    ];
    for o in runs {
        assert!(o.trap.is_none());
        assert_eq!(o.output, want.output);
    }
}

/// A judge that answers each query only once the run has handed it over: each `(query, reply)`
/// of its script sends `reply` when what it has seen so far ends with `query`.
#[derive(Clone)]
struct Peer {
    seen: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    script: std::sync::Arc<std::sync::Mutex<Vec<(&'static str, &'static str)>>>,
    asked: std::sync::Arc<std::sync::Mutex<usize>>,
}
impl Peer {
    fn new(script: &[(&'static str, &'static str)]) -> Peer {
        Peer {
            seen: Default::default(),
            script: std::sync::Arc::new(std::sync::Mutex::new(
                script.iter().rev().copied().collect(),
            )),
            asked: Default::default(),
        }
    }
    fn seen(&self) -> String {
        String::from_utf8_lossy(&self.seen.lock().expect("seen")).into_owned()
    }
}
impl std::io::Write for Peer {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.seen.lock().expect("seen").extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl std::io::Read for Peer {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        *self.asked.lock().expect("asked") += 1;
        let Some((query, reply)) = self.script.lock().expect("script").pop() else {
            return Ok(0);
        };
        let seen = self.seen();
        assert!(
            seen.ends_with(query),
            "waited for an answer to {query:?} before handing it over: {seen:?}"
        );
        buf[..reply.len()].copy_from_slice(reply.as_bytes());
        Ok(reply.len())
    }
}

/// A read that must wait for more input hands the judge the output first, in every mode
/// (R10.4): `wire.ask`'s query and a plain `print` before a `read` alike, while a read the
/// buffer already holds waits for nothing; the rest goes at exit. The same on the reference
/// interpreter, the engine and the C++.
#[test]
fn a_read_that_waits_hands_the_judge_the_output_first() {
    let src = "let wire = Wire()\nlet a: Int = wire.ask(\"? 1\")\nlet b: Int = read()\n\
print(\"? {a + b}\")\nlet c: Int = read()\nprint(\"! {c}\")\n";
    let script = [("? 1\n", "5\n7\n"), ("? 12\n", "3\n")];
    let want = "? 1\n? 12\n! 3\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    for engine in [false, true] {
        let peer = Peer::new(&script);
        let input = c.streamed(Box::new(peer.clone()), Box::new(peer.clone()));
        let o = match engine {
            true => c.run_on(input),
            false => cpl_interp::run(p, fs, input).expect("within the oracle\'s depth"),
        };
        assert!(o.trap.is_none(), "{engine}");
        assert_eq!(
            (peer.seen().as_str(), o.output.as_str()),
            (want, want),
            "{engine}"
        );
        assert_eq!(
            *peer.asked.lock().expect("asked"),
            2,
            "{engine}: one wait per query"
        );
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let mut ch = std::process::Command::new(bin)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("runs");
    let mut out = ch.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0; 256];
        while let Ok(n @ 1..) = std::io::Read::read(&mut out, &mut b) {
            drop(tx.send(b[..n].to_vec()));
        }
    });
    let mut seen = Vec::new();
    let mut to = ch.stdin.take().expect("stdin");
    for (query, reply) in script {
        while !seen.ends_with(query.as_bytes()) {
            let got = rx.recv_timeout(std::time::Duration::from_secs(20));
            seen.extend(got.unwrap_or_else(|_| panic!("C++ never handed over {query:?}")));
        }
        std::io::Write::write_all(&mut to, reply.as_bytes()).expect("answers");
    }
    drop(to);
    seen.extend(rx.iter().flatten());
    assert!(ch.wait().expect("ends").success());
    assert_eq!(String::from_utf8_lossy(&seen), want);
}

/// The last token reads the same with or without a newline after it, on every runner: the C++
/// finds the token again after the fill that meets the input's end, which moved the buffer.
#[test]
fn the_last_token_reads_with_no_newline_after_it() {
    let src = "let t = read<(Int, Int, Int)>()\nlet a: Int = read()\nprint(t, a)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let want = "7 8 9 16\n";
    for input in ["7 8 9 16", "7 8 9 16\n", "7\n8 9  16"] {
        let fixed = cpl_ir::run::RunInput::fixed(input);
        assert_eq!(
            cpl_interp::run(p, fs, fixed)
                .expect("within the oracle's depth")
                .output,
            want,
            "{input:?}"
        );
        assert_eq!(c.run(input).output, want, "{input:?}");
        let mut ch = std::process::Command::new(&bin)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("runs");
        let mut to = ch.stdin.take().expect("stdin");
        std::io::Write::write_all(&mut to, input.as_bytes()).expect("feeds it");
        drop(to);
        let ran = ch.wait_with_output().expect("ends");
        assert!(ran.status.success(), "{input:?}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), want, "{input:?}");
    }
}

/// An event whose value traps while it is shown is not written, on the engine and in the C++:
/// the trap starts its own line, after the whole events before it. `q`'s own `Show` traps; a
/// map view would not do, since a trace shows no value that holds a fn (Rtrace.9).
#[test]
fn an_event_whose_value_traps_is_not_written() {
    let src = "struct Q(d: Int)\nimpl Show for Q:\n    fn show(self) -> Str = \"{10 / d}\"\n\
let a = 1\nlet q = Q(0)\nprint(a)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let o = c.run("");
    assert_eq!(o.trap.as_ref().map(|t| t.code()), Some("R0203"));
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    let err = String::from_utf8_lossy(&ran.stderr);
    let lines: Vec<_> = err
        .lines()
        .filter(|l| !l.starts_with("call stack: "))
        .collect();
    let (trap, evs) = lines.split_last().expect("a trap line");
    assert!(trap.starts_with("trap: R0203: line 3:"), "{err}");
    assert!(
        evs.iter()
            .all(|l| l.starts_with("ev ") && !l.contains("trap:")),
        "{err}"
    );
    assert_eq!(evs.len(), o.events.len(), "{err}");
}

/// A part the checker left untyped lowers to a trap and a value of the part's own type, so the
/// C++ builds and runs as the engine does wherever that part is not reached.
#[test]
fn an_untyped_part_is_a_value_of_its_type() {
    let src = "use std.graph.{johnson}\ndomain V = 0..2\ndomain E = 0..0\nlet es: [E](u: V, v: V, w: Int) = []\nlet d = johnson(Graph.directed(es))!\nprint(yes(d[0, 0] == Some(0)), yes(d[0, 1] == None))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let o = c.run("");
    assert_eq!((o.output.as_str(), o.trap.is_none()), ("YES YES\n", true));
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), o.output);
}

/// The code a generator hands a value lent from a place binds it with the generator's marks, so
/// the calls on it are the instances the C++ passes it to.
#[test]
fn a_walk_binds_what_its_generator_yields_lent() {
    let src = "let a = [1, 1, 2, 2, 2, 1]\nfor r in a[1..].runs(): print(r.keys.first!, r.len, r[r.keys.first!])\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let o = c.run("");
    assert_eq!(o.output, "1 1 1\n2 3 2\n5 1 1\n");
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), o.output);
}

/// A binding that starts as `None` and is later given a view keeps one form: its first value
/// takes the view's marks, so the C++ builds and runs as the engine does (R05.7.6).
#[test]
fn an_optional_view_starts_as_the_views_none() {
    let src = "domain V = 1..=4\nvar a: [V]Int = 0\nvar c = 0\nfor v in V:\n    c += 1\n    a[v] = c\nlet queries = [(V.first!, V.first!), (V.first!, V.last!)]\nvar best: ?Slice<[V]Int> = None\nfor (l, r) in queries:\n    best = a[l..r]\nfn kept() -> Int:\n    var mine: ?Slice<[V]Int> = None\n    for (l, r) in queries:\n        mine = a[l..r]\n    mine!.sum()\nprint(best!.sum(), kept())\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let o = c.run("");
    assert_eq!((o.output.as_str(), o.trap.is_none()), ("6 6\n", true));
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), o.output);
}

/// The C++ prints only what is named (cpp-size.md S2, S3): a program that reads nothing gets
/// none of the input runtime, a fn declares only the locals its body names, and a fn whose last
/// statement returns has no unreachable end. What is left still builds and runs.
#[test]
fn the_cpp_prints_only_what_the_program_names() {
    let src = "fn f(n: Int) -> Int:\n    let k = n + 1\n    return k * 2\n\nprint(f(2))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    // Inspect names and function boundaries before compact spelling removes them.
    let cpp = c.cpp_readable().unwrap();
    assert!(!cpp.contains("cpl_fill"), "{cpp}");
    let words = |s: &str| -> Vec<String> {
        (s.split(|c: char| !(c.is_alphanumeric() || c == '_')))
            .map(str::to_string)
            .collect()
    };
    let mut locals = 0;
    for f in cpp.split("\n// ").skip(1) {
        let named = words(f);
        for decl in f.lines().filter(|l| l.ends_with("{ };")) {
            for name in words(decl).iter().filter(|w| {
                w.strip_prefix('l')
                    .is_some_and(|n| n.parse::<usize>().is_ok())
            }) {
                locals += 1;
                assert!(named.iter().filter(|w| *w == name).count() > 1, "{f}");
            }
        }
        assert!(
            !f.contains("return l") || !f.contains("__builtin_unreachable"),
            "{f}"
        );
    }
    assert!(locals > 0, "expected local declarations in {cpp}");
    let compact = c.cpp().unwrap();
    let (bin, _) = cxx::build(
        compact.as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let out = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "6\n");
}

/// A read checks each token before widening the destination (R03.1.8). Its arguments
/// run once per array, even for zero cells. The sentinel detects extra token reads.
#[test]
fn a_fresh_array_read_checks_each_token_before_widening() {
    let src = "let n = read<0..=5>()\ndomain I = 0..n\n\
               var a: [I]Int = read<[I]0..=n>(base: read<Int>())\n\
               for i in a.keys: a[i] += 1000\nprint(a.sum(), read<Int>())\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.run("3 1 0 3 1 42").output, "3004 42\n");
    assert_eq!(c.run("0 1 42").output, "0 42\n");
    for input in ["3 0 1 4 2 42", "3 0 -1 1 2 42"] {
        assert_eq!(c.run(input).trap.expect("input range").code(), "R0502");
    }
}

#[test]
fn an_array_read_checks_runtime_bounds_even_without_an_annotation() {
    let src = "let n = read<Int>()\nlet a = read<[n]1..=n>()\nprint(a)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.run("2 1 3").trap.expect("input range").code(), "R0502");
}

/// The input marker alone promises nothing about how a producer builds its array.
#[test]
fn an_input_producer_runs_once_for_the_whole_array() {
    let src = "@input\nfn mine<T: Read>() -> T uses io:\n    print(42)\n    read<T>()\n\
               domain I = 0..3\nlet n = read<Int>()\nlet xs = mine<[I]1..=n>()\nprint(xs)\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.run("3 1 2 3").output, "42\n1 2 3\n");
}

/// A submission pass whose output the verifier refuses stops the C++ with an internal
/// diagnostic naming the pass and the function; it does not stop the compiler.
#[test]
fn a_refused_submission_pass_is_a_diagnostic() {
    use cpl_ir::ir::{Expr, Place, Stmt, EK};
    let mut c =
        compile("print(1)\n", &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert!(c.cpp().is_ok());
    let main = c.prog.main;
    let fs = Arc::make_mut(&mut c.opt);
    let unset = fs[main].locals.len();
    fs[main].locals.push(cpl_ir::prog::CTy::Int);
    let read = Expr {
        ty: cpl_ir::prog::CTy::Int,
        kind: EK::Copy(Place::Local(unset)),
        site: 0,
    };
    fs[main].body.insert(0, Stmt::Expr(read));
    let said = c
        .cpp()
        .expect_err("the verifier refuses a read before a set");
    assert!(!said.is_empty());
    for d in said.iter() {
        assert_eq!(d.code(), Some(cpl_diag::codes::INTERNAL.0), "{d}");
        assert_eq!(d.layer, Some("opt"), "{d}");
        assert!(d.message.starts_with("after opt."), "{d}");
    }
    assert!(c.cpp_readable().is_err() && c.cpp_parts().is_err() && c.emitted().is_err());
}
