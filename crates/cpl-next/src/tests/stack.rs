//! The run's stack: R0601 at its counted words, whatever the host's (R13.1.2).

use super::*;

/// The stack runs out at the run's limit (contract 0's `Limits`), on the reference interpreter
/// and the engine alike.
#[test]
fn the_stack_runs_out_at_the_runs_limit() {
    use cpl_next_engine::{Io, Limits, RunInput};
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nprint(f(100))\n";
    let c = compile(
        &Std::read(),
        src,
        &Roots::std(),
        false,
        None,
        Checks::CHECKED,
    )
    .expect("compiles");
    let (p, fs) = c.form(Form::Raw);
    for (stack, out) in [(1 << 10, true), (64 << 10, false)] {
        let input = || RunInput {
            io: Io::Fixed(Vec::new()),
            limits: Limits {
                stack,
                ..Limits::default()
            },
            out: None,
        };
        let raw = cpl_next_interp::run(p, fs, input()).expect("within the oracle\'s depth");
        let fast = cpl_next_engine::run(&c.prog, &c.opt, input());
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
    let c = compile(
        &Std::read(),
        src,
        &Roots::std(),
        false,
        None,
        Checks::CHECKED,
    )
    .expect("compiles");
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
        let (bin, _) = cxx::build(c.cpp().as_bytes(), &flags).expect("g++ builds it");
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
        &Std::read(),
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
    let (bin, _) = cxx::build(c.cpp().as_bytes(), &flags).expect("g++ builds it");
    let ran = std::process::Command::new(bin).output().expect("runs");
    let err = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(0), "{err}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "3\n");
    assert!(err.is_empty(), "{err}");
}

/// The engine runs a CP call on its own frame stack, not the host's: on a 256 KB host thread a
/// recursion runs out at the run's counted words (R0601), at exactly the depth it did when it
/// grew the host's. The C++ and the reference interpreter say R0601 too wherever they reach it; past the
/// interpreter's depth cap it says it is too deep to compare.
#[test]
fn a_deep_recursion_runs_out_at_its_count_not_the_hosts_stack() {
    use cpl_next_engine::{Io, Limits, RunInput};
    let src =
        "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nlet n: Int = read()\nprint(f(n))\n";
    let c = compile(
        &Std::read(),
        src,
        &Roots::std(),
        false,
        None,
        Checks::CHECKED,
    )
    .expect("compiles");
    let c = &c;
    let input = |n: u64, stack: u64| RunInput {
        io: Io::Fixed(format!("{n}\n").into_bytes()),
        limits: Limits {
            stack,
            ..Limits::default()
        },
        out: None,
    };
    let on = |host: usize, n: u64, stack: u64, engine: bool| {
        std::thread::scope(|s| {
            let (p, fs) = c.form(Form::Raw);
            let run = move || match engine {
                true => Ok(cpl_next_engine::run(&c.prog, &c.opt, input(n, stack))),
                false => cpl_next_interp::run(p, fs, input(n, stack)),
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
    // (55b5db13f, host stack grown by `stacker`): its counted words, not the host, run out.
    let most = 1_048_561;
    let fits = on(256 << 10, most, 64 << 20, true).expect("ran");
    assert_eq!(said(&fits), (format!("{most}\n"), None));
    let over = on(256 << 10, most + 1, 64 << 20, true).expect("ran");
    assert_eq!(said(&over), r0601);
    // The interpreter reaches R0601 under a small run stack. Under a large one, on a thread of
    // that size as a run's is, it says the depth is past its cap.
    let small = on(2 << 20, most, 2 << 10, false).expect("within the oracle's depth");
    assert_eq!(said(&small), r0601);
    let deep = on(64 << 20, most, 64 << 20, false);
    assert_eq!(deep.err(), Some(cpl_next_interp::TooDeep));
    let n = 1u64 << 40;
    let o = on(256 << 10, n, Limits::default().stack, true).expect("ran");
    assert_eq!(said(&o), r0601);
    let (bin, _) = cxx::build(
        c.cpp().as_bytes(),
        &["-std=c++17", "-O1", "-w", "-x", "c++"],
    )
    .expect("g++ builds it");
    let ran = std::process::Command::new(bin)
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
    assert_eq!(ran.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "");
    assert!(String::from_utf8_lossy(&ran.stderr).contains("trap: R0601"));
}
