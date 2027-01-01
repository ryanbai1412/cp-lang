//! A run's stack is its judge's limit (`Limits::stack`, spec 9.6) on every backend: recursion
//! past it traps R0601 on the engine and the C++, never crashing the host; the reference
//! interpreter gives no run past its depth cap; and a stack the machine will not give is an
//! error saying so. A step limit stops a run on every backend, each counting its own steps.

use cpl_cases::run::cxx;

use cpl_ir::run::{HostFailure, EXIT_HOST_OVERFLOW, EXIT_REFUSED};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const DEEP: &str = "fn d(n: Int) -> Int = if n == 0: 0 else: (d(n - 1) * 31 + n) % 1000000007\nlet n: Int = read()\nprint(d(n))\n";
/// A judge small enough that the recursion below passes its stack quickly.
const JUDGE: &str = "small=16";
/// Past the 16 MB on every backend: the run's count runs out near 300,000 calls, the C++'s
/// native frames, smaller than the count, near 600,000.
const PAST: &str = "1000000";
const WITHIN: &str = "100000";
/// Within the reference interpreter's depth cap at this judge's stack (16 MB over 16 KB a call).
const WITHIN_CAP: &str = "500";

/// Printing after recursion keeps enough values live for the native frame to exceed
/// the counted frame. Its exact size depends on the C++ compiler's inlining.
const PRINTS: &str = "fn d(n: Int) -> Int:\n    if n == 0:\n        return 0\n    let r = d(n - 1)\n    print(\"{n} {r}\")\n    return r + 1\nlet n: Int = read()\nprint(d(n))\n";

fn case() -> PathBuf {
    case_of("deep", DEEP)
}

fn case_of(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cpl-run-stack-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.cp"));
    std::fs::write(&path, source).unwrap();
    path
}

/// `cmd` run on `input`, under `ulimit -v kb` when given, as a CI runner refuses a mapping.
fn run(bin: &str, args: &[&str], input: &str, ulimit_kb: Option<u64>) -> Output {
    let mut cmd = match ulimit_kb {
        Some(kb) => {
            let mut c = Command::new("sh");
            c.args(["-c", &format!("ulimit -v {kb} && exec \"$0\" \"$@\""), bin]);
            c
        }
        None => Command::new(bin),
    };
    let mut child = (cmd.args(args))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    // A run that dies before reading its input (a stack overflow) closes the pipe: that is
    // its outcome to check, not the test's failure.
    let wrote = child.stdin.take().unwrap().write_all(input.as_bytes());
    if let Err(e) = wrote {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    child.wait_with_output().unwrap()
}

fn said(o: &Output) -> String {
    format!(
        "exit {:?}, stderr {}",
        o.status.code(),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// A loop of 10,000 turns, over 100 steps on every backend and well within 1,000,000.
const COUNT: &str = "var i = 0\nwhile i < 10000:\n    i += 1\nprint(i)\n";

#[test]
fn a_run_stops_at_its_step_limit_on_every_backend() {
    let path = case_of("count", COUNT);
    let file = path.to_str().unwrap();
    let oracle = env!("CARGO_BIN_EXE_cpl-harness");
    for backend in ["--raw", "--canonical", "--engine"] {
        let cut = run(oracle, &[file, backend, "--steps", "100"], "", None);
        assert_eq!(cut.status.code(), Some(3), "{backend}: {}", said(&cut));
        let stderr = String::from_utf8_lossy(&cut.stderr);
        assert!(
            stderr.contains("the run reached its limit of 100 steps"),
            "{backend}: {stderr}"
        );
        let whole = run(oracle, &[file, backend, "--steps", "1000000"], "", None);
        assert!(whole.status.success(), "{backend}: {}", said(&whole));
        assert_eq!(whole.stdout, b"10000\n", "{backend}");
    }
}

#[test]
fn recursion_past_the_judges_stack_traps_r0601_on_every_backend() {
    let path = case();
    let file = path.to_str().unwrap();
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    let oracle = env!("CARGO_BIN_EXE_cpl-harness");
    let cpp = run(next, &[file, "--cpp", "--judge", JUDGE], "", None);
    assert!(cpp.status.success(), "{}", said(&cpp));
    let flags = ["-std=c++17", "-O2", "-w", "-pthread", "-x", "c++"];
    let (bin, _) = cxx::build(&cpp.stdout, &flags).expect("g++ builds it");
    let bin = bin.to_str().unwrap().to_string();
    // Past its depth cap the reference interpreter gives no run (exit 5), never a pass: there
    // only the engine and the C++ are compared.
    let raw = [file, "--raw", "--judge", JUDGE];
    let o = run(oracle, &raw, WITHIN_CAP, None);
    assert!(o.status.success(), "raw within its cap: {}", said(&o));
    for input in [WITHIN, PAST] {
        let o = run(oracle, &raw, input, None);
        assert!(o.status.code() == Some(5), "raw past its cap: {}", said(&o));
    }
    let backends: [(&str, &str, Vec<&str>); 2] = [
        ("engine", next, vec![file, "--judge", JUDGE]),
        ("c++", &bin, vec![]),
    ];
    for (name, bin, args) in &backends {
        let o = run(bin, args, WITHIN, None);
        assert!(o.status.success(), "{name} within the stack: {}", said(&o));
        let o = run(bin, args, PAST, None);
        assert!(
            o.status.code() == Some(3) && String::from_utf8_lossy(&o.stderr).contains("R0601"),
            "{name} past the stack: {}",
            said(&o)
        );
    }
}

#[test]
fn a_stack_the_machine_will_not_give_is_an_error_not_a_crash() {
    let path = case();
    let file = path.to_str().unwrap();
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    // 8 GB of address space, as on a CI runner: the generic judge's stack fits, and the
    // recursion grows past the thread's stack until the run's count stops it.
    let limit = Some(8 << 20);
    let o = run(next, &[file, "--judge", JUDGE], PAST, limit);
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("R0601"),
        "{}",
        said(&o)
    );
    let o = run(next, &[file], WITHIN, limit);
    assert!(o.status.success(), "{}", said(&o));
    // A 16 GB judge's stack is more than that address space holds.
    let o = run(next, &[file, "--judge", "big=16384"], WITHIN, limit);
    assert!(
        o.status.code() == Some(2)
            && String::from_utf8_lossy(&o.stderr)
                .contains("will not give the run its host stack: 16384 MB"),
        "{}",
        said(&o)
    );
}

/// The stack's lines past `trap:`'s call stack and notes, which only the engines keep.
fn traced(o: &Output) -> (Option<i32>, Vec<String>) {
    let err = String::from_utf8_lossy(&o.stderr);
    let engines_only = |l: &&str| l.starts_with("call stack: ") || l.starts_with("note: ");
    let lines = err.lines().filter(|l| !engines_only(l));
    (o.status.code(), lines.map(str::to_string).collect())
}

#[test]
fn the_cpp_runs_out_of_stack_at_the_engines_call_under_every_build() {
    for path in [case(), case_of("prints", PRINTS)] {
        runs_out_at_the_engines_call(path.to_str().unwrap());
    }
}

/// With all of `Limits::host_stack` given, the count runs out first on every build: the C++
/// traps R0601 at the engine's call, its trace line for line the engine's.
fn runs_out_at_the_engines_call(file: &str) {
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    let cpp = run(
        next,
        &[file, "--cpp", "--trace", "--judge", JUDGE],
        "",
        None,
    );
    assert!(cpp.status.success(), "{}", said(&cpp));
    let engine = traced(&run(next, &[file, "--trace", "--judge", JUDGE], PAST, None));
    assert!(
        engine.0 == Some(3) && engine.1.last().is_some_and(|l| l.contains("R0601")),
        "engine: {:?}",
        engine.0
    );
    // ASan's frames are several times the count's: the host stack must still outlast it.
    let builds: [&[&str]; 2] = [
        &["-std=c++17", "-O2", "-w", "-pthread", "-x", "c++"],
        &[
            "-std=c++17",
            "-O1",
            "-fsanitize=address,undefined",
            "-w",
            "-pthread",
            "-x",
            "c++",
        ],
    ];
    for flags in builds {
        let (bin, _) = cxx::build(&cpp.stdout, flags).expect("g++ builds it");
        let got = traced(&run(bin.to_str().unwrap(), &[], PAST, None));
        assert!(
            got == engine,
            "{flags:?}: {:?}, {} lines against the engine's {}",
            got.0,
            got.1.len(),
            engine.1.len()
        );
    }
}

/// The C++ built from `file` at `JUDGE`, by g++ -O2.
fn built(file: &str) -> String {
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    let cpp = run(next, &[file, "--cpp", "--judge", JUDGE], "", None);
    assert!(cpp.status.success(), "{}", said(&cpp));
    let flags = ["-std=c++17", "-O2", "-w", "-pthread", "-x", "c++"];
    let (bin, _) = cxx::build(&cpp.stdout, &flags).expect("g++ builds it");
    bin.to_str().unwrap().to_string()
}

#[test]
fn a_host_stack_cut_short_overflows_by_name_never_at_another_call() {
    let path = case_of("prints", PRINTS);
    let file = path.to_str().unwrap();
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    let bin = built(file);
    // Leave room for the executable and the 16 MiB fallback, but not the 24 MiB
    // stack tried before it. GCC 15 fits this recursion in 24 MiB before R0601.
    let tight = Some(28_000);
    let judge = cpl_ir::run::Limits {
        stack: 16 << 20,
        memory: 16 << 20,
    };
    let wanted = judge.host_stack(false) >> 20;
    let shallow = "1000";
    let engine = run(next, &[file, "--judge", JUDGE], shallow, None);
    let cpp = run(&bin, &[], shallow, tight);
    assert!(
        cpp.status.success() && cpp.stdout == engine.stdout,
        "shallow: {}",
        said(&cpp)
    );
    let o = run(&bin, &[], PAST, tight);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        o.status.code() == Some(HostFailure::Overflow.exit())
            && err.contains("host stack overflow: the run got ")
            && err.contains(&format!(
                " MB of the {wanted} MB of host stack it wanted (not R0601)"
            ))
            && !err.contains("trap:"),
        "deep: {}",
        said(&o)
    );
    // A form the compiler refuses exits with its own code, never the overflow's.
    // A generic enum names a type, not a constructor (see the driver's one_error tests).
    let refused = case_of("refused", "enum P<T> = One(a: T) | Empty\nlet v = P<Int>\n");
    let r = run(next, &[refused.to_str().unwrap(), "--cpp"], "", None);
    assert!(
        r.status.code() == Some(EXIT_REFUSED)
            && o.status.code() == Some(EXIT_HOST_OVERFLOW)
            && EXIT_REFUSED != EXIT_HOST_OVERFLOW,
        "refused {:?} vs overflow {:?}",
        r.status.code(),
        o.status.code()
    );
    // Less address space than the judge's 16 MB stack: refused, as the engine refuses it.
    let o = run(&bin, &[], shallow, Some(16_000));
    assert!(
        o.status.code() == Some(HostFailure::Refused.exit())
            && String::from_utf8_lossy(&o.stderr).contains(HostFailure::Refused.line()),
        "refused: {}",
        said(&o)
    );
}

/// The recursive corpus cases whose C++ frames run furthest past their counts (decision 715).
const RECURSIVE: [&str; 6] = [
    "core-07/get-or-insert.cp",
    "core-07/map-index-set-needs-no-default.cp",
    "core-05/var-param-halves-move-into-the-recursion.cp",
    "core-05/global-copied-by-a-recursive-fn.cp",
    "core-13/deep-recursion.cp",
    "core-09/deep-recursion-trap.cp",
];

/// Each emitted fn on a call cycle, with the words its entry charges and the fns it calls.
fn cyclic_fns(cpp: &str) -> Vec<(String, u64)> {
    let mut fns: Vec<(String, u64, Vec<String>)> = Vec::new();
    let lines: Vec<&str> = cpp.lines().collect();
    let calls = |l: &str| -> Vec<String> {
        let b = l.as_bytes();
        let mut out = Vec::new();
        for i in 0..b.len() {
            let starts =
                b[i] == b'f' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'));
            let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            if starts && digits > 0 && b.get(i + 1 + digits) == Some(&b'(') {
                out.push(l[i..i + 1 + digits].to_string());
            }
        }
        out
    };
    for (i, w) in lines.iter().enumerate() {
        let Some(rest) = w
            .trim()
            .strip_prefix("cpl_frame cpl_fr { cpl_sp }; cpl_sp = cpl_stack_enter(cpl_sp, ")
        else {
            continue;
        };
        let words: u64 = rest.split(',').next().unwrap().parse().unwrap();
        let name = calls(lines[i - 1]).first().cloned().unwrap_or_default();
        let end = (i..lines.len())
            .find(|&j| lines[j] == "}")
            .unwrap_or(lines.len());
        let callees = lines[i..end].iter().flat_map(|l| calls(l)).collect();
        fns.push((name, words, callees));
    }
    let callees = |n: &str| {
        fns.iter()
            .find(|f| f.0 == n)
            .map(|f| f.2.clone())
            .unwrap_or_default()
    };
    fns.iter()
        .filter(|(name, _, first)| {
            let (mut seen, mut todo) = (std::collections::HashSet::new(), first.clone());
            while let Some(c) = todo.pop() {
                if &c == name {
                    return true;
                }
                if seen.insert(c.clone()) {
                    todo.extend(callees(&c));
                }
            }
            false
        })
        .map(|(n, w, _)| (n.clone(), *w))
        .collect()
}

#[test]
fn a_recursive_fns_host_frame_is_within_limits_share_of_its_count() {
    use cpl_ir::run::{HOST_PER_COUNTED, HOST_PER_COUNTED_ASAN};
    let next = env!("CARGO_BIN_EXE_cpl-dev");
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/conformance");
    let mut files: Vec<PathBuf> = RECURSIVE.iter().map(|c| corpus.join(c)).collect();
    files.extend([case(), case_of("prints", PRINTS)]);
    let builds: [(&[&str], u64); 2] = [
        (&["-O2"], HOST_PER_COUNTED),
        (
            &["-O1", "-fsanitize=address,undefined"],
            HOST_PER_COUNTED_ASAN,
        ),
    ];
    let dir = std::env::temp_dir().join(format!("cpl-run-stack-su-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut measured = 0;
    for file in &files {
        let cpp = run(next, &[file.to_str().unwrap(), "--cpp"], "", None);
        assert!(cpp.status.success(), "{}: {}", file.display(), said(&cpp));
        let text = String::from_utf8_lossy(&cpp.stdout).to_string();
        let cyclic = cyclic_fns(&text);
        std::fs::write(dir.join("a.cpp"), &text).unwrap();
        for (flags, per) in builds {
            let o = (Command::new("g++").current_dir(&dir))
                .args([
                    "-std=c++17",
                    "-w",
                    "-pthread",
                    "-fstack-usage",
                    "-c",
                    "a.cpp",
                    "-o",
                    "a.o",
                ])
                .args(flags)
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "g++: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            let su = std::fs::read_to_string(dir.join("a.su")).unwrap();
            for (name, words) in &cyclic {
                let pat = format!("{name}(");
                for line in su.lines().filter(|l| {
                    l.split('\t').next().is_some_and(|f| {
                        f.contains(&format!(" {pat}")) || f.contains(&format!(":{pat}"))
                    })
                }) {
                    // The call's own return address is the 8 bytes -fstack-usage leaves out.
                    let host: u64 = line.split('\t').nth(1).unwrap().parse::<u64>().unwrap() + 8;
                    measured += 1;
                    assert!(
                        host <= per * words * 8,
                        "{} {flags:?}: {name}'s frame is {host} B, over {per} times its {} counted",
                        file.display(),
                        words * 8
                    );
                }
            }
        }
    }
    assert!(measured >= files.len(), "measured {measured} frames");
}
