//! Running on streamed input and output (R10.4).

use super::*;

/// Input streamed as the program reads gives what the same bytes given whole give, on the
/// reference interpreter and the engine.
#[test]
fn streamed_input_reads_as_fixed_input_does() {
    use cpl_next_engine::{Io, Limits, RunInput};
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
    };
    let streamed = || RunInput {
        io: Io::Stream(Box::new(Trickle(text.to_vec(), 0))),
        limits: Limits::default(),
        out: None,
    };
    let want = cpl_next_interp::run(p, fs, fixed()).expect("within the oracle\'s depth");
    assert!(
        want.trap.is_none() && !want.output.is_empty(),
        "{}",
        want.output
    );
    let runs = [
        cpl_next_interp::run(p, fs, streamed()).expect("within the oracle\'s depth"),
        cpl_next_engine::run(&c.prog, &c.opt, streamed()),
        cpl_next_engine::run(&c.prog, &c.opt, fixed()),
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
            false => cpl_next_interp::run(p, fs, input).expect("within the oracle\'s depth"),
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
        c.cpp().as_bytes(),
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
        c.cpp().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let want = "7 8 9 16\n";
    for input in ["7 8 9 16", "7 8 9 16\n", "7\n8 9  16"] {
        let fixed = cpl_next_ir::run::RunInput::fixed(input);
        assert_eq!(
            cpl_next_interp::run(p, fs, fixed)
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

/// A trace never changes what a run does (Rtrace.9). A value whose `Show` traps, one whose
/// `Show` recurses past the stack and one that holds a fn each show in their event as what
/// stopped them, and the traced run writes, ends and exits as the untraced one does, on the
/// interpreter, the engine and the C++, built plain and under ASan and UBSan, whose unwinding
/// gives back every drop. A trap the run makes still starts its own line after the events,
/// past a partial line of output (063e2e4fa).
#[test]
fn a_traced_run_does_what_the_untraced_run_does() {
    let q = "struct Q(d: Int)\nimpl Show for Q:\n    fn show(self) -> Str = \"{10 / d}\"\n";
    let deep = "fn deep(k: Int) -> Int = if k == 0: 0 else: 1 + deep(k - 1)\nstruct D(n: Int)\nimpl Show for D:\n    fn show(self) -> Str = \"{deep(n)}\"\n";
    let held = "var calls = 0\nfn f(x: Int) -> Int:\n    calls += 1\n    x * 10\n";
    let cases = [
        (
            format!("{q}let a = 1\nlet q = Q(0)\nprint(a)\n"),
            "<traps R0203>",
        ),
        (
            format!("{deep}let d = D(1000000000)\nprint(1)\n"),
            "<traps R0601>",
        ),
        (
            format!("{held}let m = [1, 2, 3, 4].map(f)\nprint(m.drop(1).len, calls)\n"),
            "<holds a fn>",
        ),
        (
            format!("{q}let q = Q(0)\nwrite(\"part\")\nprint(10 / q.d)\n"),
            "<traps R0203>",
        ),
    ];
    let plain = ["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"];
    let sanitized = [
        "-std=c++17",
        "-O1",
        "-g",
        "-fsanitize=address,undefined",
        "-fno-sanitize-recover=undefined",
        "-w",
        "-pthread",
        "-x",
        "c++",
    ];
    let native = |c: &Compiled, flags: &[&str]| {
        let (bin, _) = cxx::build(c.cpp().as_bytes(), flags).expect("g++ builds it");
        std::process::Command::new(bin).output().expect("runs")
    };
    for (src, shown) in &cases {
        let mut traced =
            compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
        let mut untraced =
            compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        // The C++ runs under the same stack, so ASan's host stack stays small enough to clean as
        // a trap unwinds it (past 64 MB it warns instead).
        (traced.limits.stack, untraced.limits.stack) = (4 << 10, 4 << 10);
        let (p, fs) = traced.form(Form::Raw);
        // A stack of 4 KB: the recursing `Show` runs out before the oracle's 128 calls.
        let input = || RunInput {
            io: Io::Fixed(Vec::new()),
            limits: Limits {
                stack: 4 << 10,
                ..Limits::default()
            },
            out: None,
        };
        let oracle = cpl_next_interp::run(p, fs, input())
            .unwrap_or_else(|_| panic!("within the oracle's depth: {src}"));
        let (engine, held) = cpl_next_engine::run_held(&traced.prog, &traced.opt, input());
        let want = cpl_next_engine::run(&untraced.prog, &untraced.opt, input());
        let code = |o: &Outcome| o.trap.as_ref().map(|t| t.code());
        for o in [&oracle, &engine] {
            assert_eq!(
                (o.output.as_str(), code(o)),
                (want.output.as_str(), code(&want)),
                "{src}"
            );
        }
        if want.trap.is_none() {
            assert_eq!(
                held, 0,
                "showing a value that traps keeps no storage: {src}"
            );
        }
        let lines = |o: &Outcome| o.events.iter().map(|e| e.line(fs)).collect::<Vec<_>>();
        assert_eq!(lines(&oracle), lines(&engine), "{src}");
        assert!(
            lines(&engine).iter().any(|l| l.contains(shown)),
            "{src}: {:?}",
            lines(&engine)
        );
        let base = native(&untraced, &plain);
        for flags in [&plain[..], &sanitized[..]] {
            let ran = native(&traced, flags);
            let err = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(
                (ran.stdout.as_slice(), ran.status.code()),
                (base.stdout.as_slice(), base.status.code()),
                "{src}\n{err}"
            );
            let mut evs: Vec<_> = err
                .lines()
                .filter(|l| !l.starts_with("call stack: "))
                .collect();
            if let Some(c) = code(&want) {
                let trap = evs.pop().expect("a trap line");
                assert!(trap.starts_with(&format!("trap: {c}: ")), "{err}");
            }
            assert_eq!(evs, lines(&engine), "{src}\n{err}");
        }
    }
}

/// Each trace case writes, ends and exits the same traced as untraced, on the interpreter, the
/// engine and the C++ (Rtrace.9).
#[test]
fn a_trace_case_runs_alike_traced_and_untraced() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = here.join("../../spec/conformance/tools-trace");
    let mut cases: Vec<_> = (std::fs::read_dir(&dir).expect("the trace cases"))
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "cp"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "no trace cases");
    let flags = ["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"];
    for path in &cases {
        let src = std::fs::read_to_string(path).expect("reads");
        let built = |trace| compile(&src, &Roots::std(), trace, None, Checks::CHECKED).ok();
        let (Some(traced), Some(untraced)) = (built(true), built(false)) else {
            continue;
        };
        let said = |o: Outcome| (o.output, o.trap.map(|t| t.code()));
        let raw = |c: &Compiled| {
            let (p, fs) = c.form(Form::Raw);
            said(cpl_next_interp::run(p, fs, c.input("")).expect("within the oracle's depth"))
        };
        let native = |c: &Compiled| {
            let (bin, _) = cxx::build(c.cpp().as_bytes(), &flags).expect("g++ builds it");
            let ran = std::process::Command::new(bin).output().expect("runs");
            (ran.stdout, ran.status.code())
        };
        let name = path.display();
        assert_eq!(raw(&traced), raw(&untraced), "{name}: interpreter");
        assert_eq!(
            said(traced.run("")),
            said(untraced.run("")),
            "{name}: engine"
        );
        assert_eq!(native(&traced), native(&untraced), "{name}: C++");
    }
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
        c.cpp().as_bytes(),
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
        c.cpp().as_bytes(),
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
        c.cpp().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), o.output);
}
