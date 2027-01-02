//! What a traced run's events carry: their sites, the user's writes, and each value as `write`
//! shows it (contract 8).

use super::*;
use cpl_base::log::{Level, Topic};

#[test]
fn a_bounded_engine_session_keeps_only_complete_events() {
    use cpl_ir::run::RunInput;
    use cpl_ir::session::Session;
    let src = "var x = 1\nprint(x)\nx = 12345\nx = 2\nprint(x)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).unwrap();
    let engine = c.engine();
    let all = c.run("");
    assert_eq!(all.events.len(), 3);
    // Each event has two names (main and x), one value slot and its shown digits.
    let first = 4 + 1 + 24 + 1;
    let second = 4 + 1 + 24 + 5;
    for (count, bytes, kept) in [
        (0, usize::MAX, 0),
        (2, usize::MAX, 2),
        (3, first + second - 1, 1),
        (3, first + second, 2),
        (3, first + second + first, 3),
    ] {
        let mut run = engine.session(RunInput::fixed(""));
        run.limit_events(count, bytes);
        let before = run.snapshot();
        run.run();
        assert_eq!(run.events_truncated(), kept < 3);
        run.restore(&before).unwrap();
        assert!(!run.events_truncated());
        run.run();
        let outcome = run.outcome();
        assert!(outcome.trap.is_none());
        assert_eq!(outcome.output, "1\n2\n");
        assert_eq!(outcome.events, all.events[..kept]);
    }
}

/// Events name their statement by its fn and site, the same on the interpreter and the engine,
/// and `At` lines two runs up by call path and visit, not by position in the stream.
#[test]
fn events_carry_sites_and_line_up_by_at() {
    use cpl_ir::ir::EventKind;
    use cpl_ir::run::{at, RunInput};
    let src = "var total = 0\nfn add(x: Int) -> Int = x + 1\nfn bump(k: Int):\n    \
total = total + add(k)\nlet n: Int = read()\nfor i in 0..n:\n    bump(i)\nprint(total)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let funcs = c.form(Form::Raw).1;
    let (p, fs) = c.form(Form::Raw);
    let (two, three) = (
        cpl_interp::run(p, fs, RunInput::fixed("2")).expect("within the oracle\'s depth"),
        cpl_interp::run(p, fs, RunInput::fixed("3")).expect("within the oracle\'s depth"),
    );
    assert_eq!(two.events, c.run("2").events);
    let ats = |o: &Outcome| at(&o.events, funcs);
    let (a2, a3) = (ats(&two), ats(&three));
    assert!(
        a3.starts_with(&a2[..a2.len() - 1]),
        "a longer run shares the shorter one's start"
    );
    let adds: Vec<_> = (two.events.iter().zip(&a2))
        .filter(|(e, _)| e.kind == EventKind::Enter && funcs[e.func as usize].name == "add")
        .map(|(_, a)| a)
        .collect();
    assert_eq!(adds.len(), 2);
    assert_ne!(
        adds[0].call, adds[1].call,
        "each call of `bump` is its own call path"
    );
    assert_eq!((adds[0].nth, adds[0].site.item.name.as_ref()), (0, "add"));
    let writes = (two.events.iter().zip(&a2)).filter(
        |(e, _)| matches!(&e.kind, EventKind::Write { shown, .. } if shown.as_ref() == "total"),
    );
    let sites: Vec<_> = writes.map(|(_, a)| a.site.clone()).collect();
    assert_eq!(sites.len(), 3);
    assert_eq!(
        sites[1], sites[2],
        "both writes in `bump` are one statement"
    );
    assert_ne!(sites[0], sites[1]);
}

/// A trace shows the writes the user's file makes to its top-level bindings, and none of
/// std's, though std's are set in the same top level.
#[test]
fn a_trace_shows_only_the_users_writes() {
    use cpl_ir::ir::EventKind;
    let src = "var t = 1\nt = t + 1\nprint(t)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let o = c.run("");
    let written: Vec<_> = (o.events.iter())
        .filter_map(|e| match &e.kind {
            EventKind::Write { shown, .. } => Some(format!("{shown} {}", e.vals.join(" "))),
            _ => None,
        })
        .collect();
    assert_eq!(written, ["t 1", "t 2"]);
}

/// An event shows a `Bool` and a `?T`, which are not `Show` (R10.3), through std's other trace
/// fns: `true` or `false`, and `none` or the value held (Rtrace.7), alike on the interpreter,
/// the engine and the C++.
/// Two `@role(trace)` fns whose parameters take one type are E0202: an event's value has one
/// text (§11.6).
#[test]
fn two_trace_fns_taking_one_type_are_said() {
    let src =
        "@role(trace)\nfn mine(x: Bool) uses io = write(\"b\")\nvar b = false\nprint(yes(b))\n";
    let got = compile(src, &Roots::std(), true, None, Checks::CHECKED);
    let said: Vec<_> = (got.err().expect("rejected").iter())
        .map(|d| d.code())
        .collect();
    assert_eq!(said, [Some("E0202")]);
}

#[test]
fn an_event_shows_a_bool_and_an_option() {
    let src = "var b = false\nb = true\nvar o: ?Int = None\no = Some(3)\nprint(yes(b), o ?? 0)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let want = [["false"], ["true"], ["none"], ["3"]];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "YES 3\n");
        assert_eq!(
            o.events.iter().map(|e| e.vals.clone()).collect::<Vec<_>>(),
            want
        );
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "YES 3\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "ev set b false\nev set b true\nev set o none\nev set o 3\n"
    );
}

/// An event shows a `HashMap` and a `HashSet`, which are not `Show` (R10.3.8), through std.hash's
/// trace fns: as a `Map` and a `Set` write, in table order (Rtrace.7), alike on the interpreter,
/// the engine and the C++.
#[test]
fn an_event_shows_a_hash_map_and_set() {
    let src = "var h = HashMap([(1, 10), (2, 20)])\nvar s = HashSet([3, 4])\nprint(h.len, s.len)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let want = [["1 10\n2 20"], ["3 4"]];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "2 2\n");
        assert_eq!(
            o.events.iter().map(|e| e.vals.clone()).collect::<Vec<_>>(),
            want
        );
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2 2\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "ev set h 1 10\n2 20\nev set s 3 4\n"
    );
}

/// An event shows a value as `write` gives it, through std's `traced`: a struct by its own
/// `Show`, a list by std's, and a `Bool`, which is not `Show` (R10.3), by `traced_bool`. The `Show`
/// it runs places no events, alike on the interpreter, the engine and the C++.
#[test]
fn an_event_shows_a_value_as_write_does() {
    use cpl_ir::ir::EventKind;
    let src = "struct P:\n    x: Int\nimpl Show for P:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        \
out.push('P')\nvar best = [1, 2]\nfn f(n: Int, p: P, ok: Bool) -> List<Int>:\n    \
return [n, p.x]\nbest = f(3, P(x: 4), true)\nprint(best.len)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let shown = |o: &Outcome| -> Vec<String> {
        (o.events.iter())
            .map(|e| match &e.kind {
                EventKind::Enter => format!("enter {:?}", e.vals),
                EventKind::Exit => format!("exit {:?}", e.vals),
                EventKind::Write { shown, .. } => format!("set {shown} {:?}", e.vals),
                EventKind::Bind { shown, .. } => format!("let {shown} {:?}", e.vals),
            })
            .collect()
    };
    let want = [
        r#"set best ["1 2"]"#,
        r#"enter ["3", "P", "true"]"#,
        r#"let n ["3"]"#,
        r#"let p ["P"]"#,
        r#"let ok ["true"]"#,
        r#"exit ["3 4"]"#,
        r#"set best ["3 4"]"#,
    ];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "2\n");
        assert_eq!(shown(&o), want);
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "ev set best 1 2\nev enter f 3 P true\nev set n 3\nev set p P\nev set ok true\nev exit f 3 4\nev set best 3 4\n"
    );
}

/// An event shows a value whose type has a domain its fn neither declares nor reads: link hands
/// `traced` the domain's size as it hands any call, so the size reaches it from the fn's caller,
/// alike on the interpreter, the engine and the C++.
#[test]
fn an_event_shows_a_value_of_a_domain_its_fn_does_not_read() {
    use cpl_ir::ir::EventKind;
    let src = "fn keep<D>(a: [D]Int) -> Int = 7\nfn go(n: Int) -> Int:\n    domain V = 0..n\n    \
let a: [V]Int = 2\n    keep(a)\nprint(go(3))\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let shown = |o: &Outcome| -> Vec<String> {
        (o.events.iter())
            .map(|e| match &e.kind {
                EventKind::Enter => format!("enter {:?}", e.vals),
                EventKind::Exit => format!("exit {:?}", e.vals),
                EventKind::Write { shown, .. } => format!("set {shown} {:?}", e.vals),
                EventKind::Bind { shown, .. } => format!("let {shown} {:?}", e.vals),
            })
            .collect()
    };
    let want = [
        r#"enter ["3"]"#,
        r#"let n ["3"]"#,
        r#"let a ["2 2 2"]"#,
        r#"enter ["2 2 2"]"#,
        r#"let a ["2 2 2"]"#,
        r#"exit ["7"]"#,
        r#"exit ["7"]"#,
    ];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "7\n");
        assert_eq!(shown(&o), want);
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "7\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "ev enter go 3\nev set n 3\nev set a 2 2 2\nev enter keep 2 2 2\nev set a 2 2 2\nev exit keep 7\nev exit go 7\n"
    );
}

/// A value that holds a fn shows nothing: showing the map view `m` would call `f`, so the
/// traced run would count other calls than the run itself (Rtrace.9), on every runner.
#[test]
fn events_never_call_a_value_s_fn_to_show_it() {
    let src = "var calls = 0\nfn f(x: Int) -> Int:\n    calls += 1\n    x * 10\n\
let m = [1, 2, 3, 4].map(f)\nlet n = m.drop(1).len\nprint(n, calls)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let want = [vec!["0".to_string()], vec![], vec!["3".to_string()]];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "3 0\n");
        assert_eq!(
            o.events.iter().map(|e| e.vals.clone()).collect::<Vec<_>>(),
            want
        );
    }
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3 0\n");
    assert_eq!(
        String::from_utf8_lossy(&ran.stderr),
        "ev set calls 0\nev set m\nev set n 3\n"
    );
}

/// A sink that keeps each `run.call` of one fn, indented by its sink scope depth.
pub(crate) struct Calls {
    item: &'static str,
    kept: std::sync::Mutex<(Vec<String>, usize)>,
}

impl Calls {
    pub(crate) fn of(item: &'static str) -> Calls {
        Calls {
            item,
            kept: Default::default(),
        }
    }

    /// How many calls it kept, after checking each sits one level inside the one before and
    /// every scope closed.
    pub(crate) fn nested(&self) -> usize {
        let k = self.kept.lock().unwrap();
        for (depth, line) in k.0.iter().enumerate() {
            assert_eq!(
                *line,
                format!("{}{} call", "  ".repeat(depth), self.item),
                "{:?}",
                k.0
            );
        }
        assert_eq!(k.1, 0, "every call's scope closes");
        k.0.len()
    }
}

impl cpl_base::log::Sink for Calls {
    fn on(&self, topic: Topic, _: Level, item: Option<&str>) -> bool {
        topic == Topic::Run && item == Some(self.item)
    }
    fn wants(&self, topic: Topic, _: Level) -> bool {
        topic == Topic::Run
    }
    fn emit(&self, e: &cpl_base::log::Event<'_>) {
        let mut k = self.kept.lock().unwrap();
        let line = format!("{}{} {}", "  ".repeat(k.1), e.item.unwrap_or(""), e.what);
        k.0.push(line);
    }
    fn scope(&self, open: bool) {
        let mut k = self.kept.lock().unwrap();
        k.1 = if open { k.1 + 1 } else { k.1 - 1 };
    }
}

/// The interpreter reports each call the same way the engine does: unoptimized, `f(2)` is
/// three calls, each inside the last (signals.md, automatic tracing).
#[test]
fn the_interpreter_reports_each_call_nested() {
    use cpl_ir::run::RunInput;
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nprint(f(2))\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    let calls = std::sync::Arc::new(Calls::of("f"));
    let mut input = RunInput::fixed("");
    input.log = Some(cpl_ir::run::RunLog::to(calls.clone()));
    let o = cpl_interp::run(p, fs, input).expect("within the oracle's depth");
    assert_eq!(o.output, "2\n");
    assert_eq!(calls.nested(), 3);
}

/// A binding made inside a lend and handed out past it (`let s = p + 1` read after `p`'s lend)
/// shows once, where it is bound: the binding declared before the lend holds nothing to show,
/// and the hand-off moves on a value already shown, alike on the interpreter and the engine.
#[test]
fn a_binding_handed_out_of_a_lend_shows_once() {
    use cpl_ir::ir::EventKind;
    let src = "fn f(mut a: List<Int>) -> Int:\n    let p = mut a[0]\n    let s = p + 1\n    \
p = 9\n    a.push(s)\n    s\nvar a = [1, 2]\nprint(f(mut a), a)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    let shown = |o: &Outcome| -> Vec<String> {
        (o.events.iter())
            .map(|e| match &e.kind {
                EventKind::Enter => format!("enter {:?}", e.vals),
                EventKind::Exit => format!("exit {:?}", e.vals),
                EventKind::Write { shown, .. } => format!("set {shown} {:?}", e.vals),
                EventKind::Bind { shown, .. } => format!("let {shown} {:?}", e.vals),
            })
            .collect()
    };
    let want = [
        r#"set a ["1 2"]"#,
        r#"enter ["1 2"]"#,
        r#"let a ["1 2"]"#,
        r#"let s ["2"]"#,
        r#"exit ["2"]"#,
    ];
    for o in [raw(&c), c.run("")] {
        assert_eq!(o.output, "2 9 2 2\n");
        assert_eq!(shown(&o), want);
    }
}
