//! The run's stack: R0601 at its counted words, whatever the host's (R13.1.2).

use super::*;

/// The stack runs out at the run's limit (contract 0's `Limits`), on the reference interpreter
/// and the engine alike.
#[test]
fn the_stack_runs_out_at_the_runs_limit() {
    use cpl_engine::{Io, Limits, RunInput};
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nprint(f(100))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    for (stack, out) in [(1 << 10, true), (64 << 10, false)] {
        let input = || RunInput {
            io: Io::Fixed(Vec::new()),
            limits: Limits {
                stack,
                ..Limits::default()
            },
            out: None,
            log: None,
        };
        let raw = cpl_interp::run(p, fs, input()).expect("within the oracle\'s depth");
        let fast = cpl_engine::run(&c.prog, &c.opt, input());
        for o in [&raw, &fast] {
            assert_eq!(
                o.trap.as_ref().map(|t| t.code()),
                out.then_some("R0601"),
                "{stack}"
            );
            assert_eq!(o.output, if out { "" } else { "100\n" }, "{stack}");
        }
    }
}

/// A recursion past the host's stack traps R0601 in the C++ built with the sanitizers too, as it
/// does in a plain build and on the engine, with nothing else on stderr: the sanitizer leaves the
/// stack's guard to the runtime.
#[test]
fn the_sanitized_cpp_runs_out_of_stack_with_r0601() {
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nprint(f(100_000_000))\n";
    let mut c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    // Half a million calls still go well past a normal host stack. Using the
    // default 256 MiB here took over 1.5 GiB of resident memory in this test.
    // The deep-recursion test below also exercises the full default limit.
    c.limits.stack = 32 << 20;
    assert_eq!(c.run("").trap.as_ref().map(|t| t.code()), Some("R0601"));
    let flags = [
        "-std=c++17",
        "-O1",
        "-g",
        "-fsanitize=address,undefined",
        "-w",
        "-pthread",
    ];
    for sanitized in [false, true] {
        let flags = [
            &flags[..2],
            if sanitized { &flags[2..4] } else { &[] },
            &flags[4..],
            &["-x", "c++"],
        ]
        .concat();
        let (bin, _) = cxx::build(c.cpp().unwrap().as_bytes(), &flags).expect("g++ builds it");
        let ran = std::process::Command::new(bin).output().expect("runs");
        let err = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(3), "{sanitized}: {err}");
        assert_eq!(
            err, "trap: R0601: line 1: the stack ran out\n",
            "{sanitized}"
        );
    }
}

/// A run that ends normally exits 0 in the C++ built with the sanitizers, with nothing on
/// stderr: the sanitizer keeps no signal stack of its own beside the runtime's guard.
#[test]
fn the_sanitized_cpp_ends_cleanly() {
    let c = compile(
        "print(1 + 2)\n",
        &Roots::std(),
        false,
        None,
        Checks::CHECKED,
    )
    .expect("compiles");
    let flags = [
        "-std=c++17",
        "-O1",
        "-g",
        "-fsanitize=address,undefined",
        "-w",
        "-pthread",
        "-x",
        "c++",
    ];
    let (bin, _) = cxx::build(c.cpp().unwrap().as_bytes(), &flags).expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    let err = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
    assert!(err.is_empty(), "{err}");
}

/// The engine runs a CP call on its own frame stack, not the host's: on a 256 KB host thread a
/// recursion runs out at the run's counted words (R0601), at exactly the depth it did when it
/// grew the host's. The C++ gives the same output at that depth and R0601 one call past it,
/// checked against f(n) = n. The reference interpreter also uses explicit frames for
/// direct calls and must agree at the boundary.
#[test]
fn a_deep_recursion_runs_out_at_its_count_not_the_hosts_stack() {
    use cpl_engine::{Io, Limits, RunInput};
    let src =
        "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nlet n: Int = read()\nprint(f(n))\n";
    let mut c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    c.limits.stack = 64 << 20;
    let c = &c;
    let input = |n: u64, stack: u64| RunInput {
        io: Io::Fixed(format!("{n}\n").into_bytes()),
        limits: Limits {
            stack,
            ..Limits::default()
        },
        out: None,
        log: None,
    };
    let on = |host: usize, n: u64, stack: u64, engine: bool| {
        std::thread::scope(|s| {
            let (p, fs) = c.form(Form::Raw);
            let run = move || match engine {
                true => Ok(cpl_engine::run(&c.prog, &c.opt, input(n, stack))),
                false => cpl_interp::run(p, fs, input(n, stack)),
            };
            (std::thread::Builder::new().stack_size(host))
                .spawn_scoped(s, run)
                .expect("a thread")
                .join()
                .expect("keeps to its host stack")
        })
    };
    let said = |o: &crate::Outcome| (o.output.clone(), o.trap.as_ref().map(|t| t.code()));
    let r0601 = (String::new(), Some("R0601"));
    // The deepest f(n) the engine ran under a 64 MB run stack before it kept its own frame stack
    // (55b5db13f, host stack grown by `stacker`), less the one call the deepest f's `+` takes now
    // that an inlined call charges its words as the C++'s does (decision 703): its counted
    // words, not the host, run out; plus 6 calls, the words of the 17 locals std's constants'
    // initializers took in main's frame before each constant ran as its own body (b0ec71b3d).
    let most = 1_048_566;
    let fits = on(256 << 10, most, 64 << 20, true).expect("ran");
    assert_eq!(said(&fits), (format!("{most}\n"), None));
    let over = on(256 << 10, most + 1, 64 << 20, true).expect("ran");
    assert_eq!(said(&over), r0601);
    // The reference walk charges the same frame words even past its host depth cap.
    let small = on(2 << 20, most, 2 << 10, false).expect("within the oracle's depth");
    assert_eq!(said(&small), r0601);
    let deep = on(64 << 20, most, 64 << 20, false);
    assert_eq!(said(&deep.expect("explicit frames")), said(&fits));
    let over = on(64 << 20, most + 1, 64 << 20, false);
    assert_eq!(said(&over.expect("counted stack trap")), r0601);
    let n = 1u64 << 40;
    let o = on(256 << 10, n, Limits::default().stack, true).expect("ran");
    assert_eq!(said(&o), r0601);
    // The C++ under the same 64 MB count: f(n) is n, worked out here and not by either
    // backend, at the deepest n; one call more traps R0601 on both.
    let (bin, _) = cxx::build(
        c.cpp().unwrap().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"],
    )
    .expect("g++ builds it");
    for (n, want) in [
        (most, (format!("{most}\n"), None)),
        (most + 1, r0601.clone()),
    ] {
        let ran = std::process::Command::new(&bin)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut ch| {
                use std::io::Write;
                ch.stdin
                    .take()
                    .expect("stdin")
                    .write_all(format!("{n}\n").as_bytes())?;
                ch.wait_with_output()
            })
            .expect("runs");
        let err = String::from_utf8_lossy(&ran.stderr);
        let trap = err.strip_prefix("trap: ").map(|t| &t[..5]);
        let got = (String::from_utf8_lossy(&ran.stdout).into_owned(), trap);
        assert_eq!(got, want, "{n}: {err}");
        assert_eq!(
            ran.status.code(),
            Some(if want.1.is_some() { 3 } else { 0 }),
            "{n}"
        );
    }
}

/// A call the engine inlines takes its words of the run's stack as a real call does, so a
/// recursion through an inline-eligible fn runs out at the same call on the reference
/// interpreter, the engine and the C++, built with the sanitizers too (decision 703).
#[test]
fn an_inlined_call_takes_its_words_of_the_stack() {
    use cpl_engine::{Io, RunInput};
    let src = "fn w(k: Int) -> Int = d(k + 1) + 1\nfn d(k: Int) -> Int:\n    print(k)\n    return w(k)\nprint(d(0))\n";
    let mut c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    c.limits.stack = 4 << 10;
    let input = || RunInput {
        io: Io::Fixed(Vec::new()),
        limits: c.limits,
        out: None,
        log: None,
    };
    let (p, fs) = c.form(Form::Raw);
    let raw = cpl_interp::run(p, fs, input()).expect("within the oracle's depth");
    let fast = cpl_engine::run(&c.prog, &c.opt, input());
    let said = |o: &crate::Outcome| (o.output.clone(), o.trap.as_ref().map(|t| t.code()));
    assert_eq!(said(&raw).1, Some("R0601"));
    assert_eq!(said(&fast), said(&raw));
    for sanitizers in [&[][..], &["-g", "-fsanitize=address,undefined"]] {
        let flags = [
            &["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"][..],
            sanitizers,
        ]
        .concat();
        let (bin, _) = cxx::build(c.cpp().unwrap().as_bytes(), &flags).expect("g++ builds it");
        let ran = std::process::Command::new(bin).output().expect("runs");
        let err = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(3), "{sanitizers:?}: {err}");
        assert!(err.starts_with("trap: R0601: "), "{sanitizers:?}: {err}");
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            raw.output,
            "{sanitizers:?}"
        );
    }
}

/// An inlined call that cannot recur makes no stack check of its own, as `Stack::enter` makes
/// none for it: its checked caller's check took its words. One that can recur keeps its check.
#[test]
fn only_an_inlined_call_that_can_recur_checks_the_stack() {
    let checks = |fns: &str, t: &str| {
        let src = format!("{fns}var t = 0\nfor i in 0..10: t += {t}\nprint(t)\n");
        let c = compile(&src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
        c.engine().inlined_checks()
    };
    let bare = checks("", "i");
    assert_eq!(checks("fn sq(x: Int) -> Int = x * x\n", "sq(i)"), bare);
    let rec = "fn tri(k: Int) -> Int = if k == 0: 0 else: k + tri(k - 1)\n";
    assert!(checks(rec, "tri(i)") > bare);
}

/// Only a call that can recur checks the stack: a leaf accessor such as `List.at` and `get`
/// enters with no guard, its words taken by its checked caller's check, while a recursive fn
/// keeps its own; and a cell is read in place, with no closure around its storage.
#[test]
fn a_leaf_accessor_enters_unchecked_and_reads_its_cell_in_place() {
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\n\
               let a = [3, 1, 2]\nprint(a[1] + f(a[2]))\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let cpp = c.cpp_readable().unwrap();
    let body = |name: &str| {
        let at =
            (cpp.find(&format!("\n// {name}\n"))).unwrap_or_else(|| panic!("no {name}:\n{cpp}"));
        let rest = &cpp[at + 1..];
        rest[..rest.find("\n}\n").expect("a body ends")].to_string()
    };
    // The unchecked `at` wrapper forwards its arguments unchanged to `get`.
    assert!(!cpp.contains("\n// at\n"));
    let b = body("get");
    assert!(!b.contains("cpl_stack_enter"), "{b}");
    assert!(!b.contains("[&]"), "{b}");
    let (_, functions) = cpp.split_once("namespace {").expect("internal linkage");
    let (definitions, _) = functions.split_once("int main(").expect("global main");
    assert!(definitions.contains("// get\n") && definitions.contains("// f\n"));
    assert!(
        body("f").contains("cpl_stack_enter(cpl_sp, "),
        "{}",
        body("f")
    );
    assert_eq!(c.run("").output, "3\n");
}

/// A call through a value calls its closure set's instances, so a closure value checks the stack
/// only when it can recur: `sort`'s comparator enters unchecked, its words taken by its caller's
/// check, while `rec`, called back through `twice`, keeps its guard and runs out at R0601 at the
/// same call on the reference interpreter, the engine and the C++.
#[test]
fn a_closure_value_checks_the_stack_only_when_it_can_recur() {
    use cpl_engine::{Io, RunInput};
    let src = "fn twice(f: Int -> Int, x: Int) -> Int = f(x)\n\
               fn rec(k: Int) -> Int = if k == 0: 0 else: twice(rec, k - 1) + 1\n\
               var a = [3, 1, 2]\na.sort(by: x => -x)\nlet n: Int = read()\nprint(a[0], rec(n))\n";
    let mut c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    c.limits.stack = 4 << 10;
    let cpp = c.cpp_readable().unwrap();
    let body = |name: &str| {
        let at =
            (cpp.find(&format!("\n// {name}\n"))).unwrap_or_else(|| panic!("no {name}:\n{cpp}"));
        let rest = &cpp[at + 1..];
        rest[..rest.find("\n}\n").expect("a body ends")].to_string()
    };
    let lambda = cpp.split("\n// ").find(|l| l.starts_with("lambda_t"));
    let lambda = lambda
        .and_then(|l| l.lines().next())
        .expect("a top-level lambda");
    for unchecked in [lambda, "sort"] {
        let b = body(unchecked);
        assert!(!b.contains("cpl_stack_enter"), "{b}");
    }
    for checked in ["rec", "twice"] {
        let b = body(checked);
        assert!(b.contains("cpl_stack_enter(cpl_sp, "), "{b}");
    }
    let input = |n: u64| RunInput {
        io: Io::Fixed(format!("{n}\n").into_bytes()),
        limits: c.limits,
        out: None,
        log: None,
    };
    let said = |o: &crate::Outcome| (o.output.clone(), o.trap.as_ref().map(|t| t.code()));
    let (p, fs) = c.form(Form::Raw);
    let run = cpp_run(&cpp);
    for n in [5, 100_000] {
        let raw = cpl_interp::run(p, fs, input(n)).expect("within the oracle's depth");
        let fast = cpl_engine::run(&c.prog, &c.opt, input(n));
        assert_eq!(said(&fast), said(&raw), "{n}");
        let (out, err) = run(&format!("{n}\n"));
        assert_eq!(out, raw.output, "{n}");
        match raw.trap.as_ref().map(|t| t.code()) {
            Some(code) => assert!(err.starts_with(&format!("trap: {code}: ")), "{n}: {err}"),
            None => assert_eq!(raw.output, "3 5\n"),
        }
    }
    let deep = cpl_interp::run(p, fs, input(100_000)).expect("within the oracle's depth");
    assert_eq!(said(&deep).1, Some("R0601"));
}

#[test]
fn recursive_callbacks_carry_a_return_through_each_active_call() {
    let src = r#"fn walk(n: Int) -> yields Int:
    yield n
    if n > 0:
        for x in walk(n - 1): yield x
fn first(n: Int) -> Int:
    for x in walk(n):
        if x == 2: return x
    -1
print(first(6), first(1))
"#;
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let cpp = c.cpp_readable().unwrap();
    assert!(cpp.contains("cpl_body<"), "{cpp}");
    assert!(!cpp.contains("auto code ="), "{cpp}");
    assert_eq!(cpp_run(&cpp)("").0, "2 -1\n");
}

/// A lender whose last act lends a cell of what its caller holds (`List.at` for a write)
/// returns the cell, and the caller's code stores into it in place: no closure, nothing whose
/// address is taken, and the key is still checked.
#[test]
fn a_cell_write_stores_in_place_with_no_closure() {
    let src =
        "var a = [3, 1, 2]\nlet i: Int = read()\na[i] = 7\na[0] += a[i]\nprint(a[0], a[1], a[2])\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let cpp = c.cpp_readable().unwrap();
    let main = &cpp[cpp.find("\n// main\n").expect("a main")..];
    let main = &main[..main.find("\n}\n").expect("a body ends")];
    assert!(!main.contains("[&]("), "{main}");
    assert!(
        cpp.contains("\nint64_t& f"),
        "a lender returning its cell: {cpp}"
    );
    let run = cpp_run(&cpp);
    assert_eq!(c.run("1\n").output, "10 7 2\n");
    assert_eq!(run("1\n").0, "10 7 2\n");
    let code = c
        .run("3\n")
        .trap
        .map(|t| t.code())
        .expect("a write outside the keys traps");
    let (out, err) = run("3\n");
    assert!(
        out.is_empty() && err.starts_with(&format!("trap: {code}: line 3:")),
        "{err}"
    );
}

#[test]
fn only_a_flag_fixed_at_every_call_can_remove_a_helper() {
    let src = "fn other() -> Int = 11
fn choose(first: Bool) -> Int = if first: 7 else: other()
print(choose(true))
";
    let build = |s| compile(s, &Roots::std(), false, None, Checks::NONE).expect("compiles");
    let fixed = build(src);
    assert!(fixed.opt.iter().any(|f| f.name == "other"));
    assert!(!fixed.cpp_readable().unwrap().contains("\n// other\n"));
    let varying = build(&format!("{src}print(choose(false))\n"));
    assert!(varying.cpp_readable().unwrap().contains("\n// other\n"));
    assert_eq!(
        cpp_run(&varying.cpp().unwrap())(""),
        ("7\n11\n".into(), String::new())
    );
}

/// The C++ built without the sanitizers, as a fn from a run's input to its stdout and stderr.
fn cpp_run(cpp: &str) -> impl Fn(&str) -> (String, String) {
    let flags = ["-std=c++17", "-O1", "-w", "-pthread", "-x", "c++"];
    cpp_run_with(cpp, &flags)
}

/// Exercise the judge's main-thread entry on Linux too. Poison the POSIX calls so
/// a regression fails even when the host's headers happen to provide them.
#[test]
fn windows_multitest_uses_the_linkers_stack() {
    let src = "@!multitest
var (a, d, l, r, k): (Int, Int, Int, Int, Int) = read()
for i in 0..k:
    if l <= a <= r:
        a = r + 1
    if i == k - 1:
        print(a)
    a += d
";
    let c = compile(src, &Roots::std(), false, None, Checks::NONE).expect("compiles");
    let flags = ["-std=c++17", "-D_WIN32", "-O1", "-x", "c++"];
    // Load libstdc++'s own threading and signal declarations before poisoning the names.
    let cpp = format!(
        "#include <string>\n#include <csignal>\n\
         #pragma GCC poison sigaltstack sigaction pthread_create\n{}",
        c.cpp().unwrap()
    );
    let run = cpp_run_with(&cpp, &flags);
    assert_eq!(
        run("2\n3 2 3 7 1\n1 2 3 7 3\n"),
        ("8\n10\n".into(), String::new())
    );
}

fn cpp_run_with(cpp: &str, flags: &[&str]) -> impl Fn(&str) -> (String, String) {
    let (bin, _) = cxx::build(cpp.as_bytes(), flags).expect("g++ builds it");
    move |input: &str| {
        use std::io::Write;
        let mut p = (std::process::Command::new(&bin))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("runs");
        (p.stdin.take().expect("a stdin"))
            .write_all(input.as_bytes())
            .expect("takes its input");
        let o = p.wait_with_output().expect("ends");
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (text(&o.stdout), text(&o.stderr))
    }
}

/// A Unit value has no bits, so it gets no local: a key check runs as a statement.
#[test]
fn a_unit_value_gets_no_local() {
    let src = "let a = [3, 1, 2]\nlet i: Int = read()\nprint(a[i])\n";
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    let cpp = c.cpp().unwrap();
    assert!(!cpp.contains(" cpl_unit l"), "{cpp}");
    let run = cpp_run(&cpp);
    assert_eq!(c.run("1\n").output, run("1\n").0);
    let code = (c.run("5\n").trap.map(|t| t.code())).expect("a read outside the keys traps");
    assert!(run("5\n").1.starts_with(&format!("trap: {code}: line 3:")));
}
