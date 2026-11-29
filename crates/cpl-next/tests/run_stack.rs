//! A run's stack is its judge's limit (`Limits::stack`, spec 9.6) on every backend: recursion
//! past it traps R0601 on the engine and the C++, never crashing the host; the reference
//! interpreter gives no run past its depth cap; and a stack the machine will not give is an
//! error saying so.

#[path = "../../cpl-cli/tests/support/cxx.rs"]
mod cxx;

use cpl_next_ir::run::{HostFailure, EXIT_HOST_OVERFLOW, EXIT_REFUSED};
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

/// A recursion whose C++ frame is about 4 times what its call counts (the `print` inlined into
/// it): on a host stack cut short, its host runs out before its count does.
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
    // A run refused before it reads closes its input first.
    let wrote = child.stdin.take().unwrap().write_all(input.as_bytes());
    assert!(wrote.is_ok() || wrote.is_err_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe));
    let o = child.wait_with_output().unwrap();
    // Decision 747: no run here passes a host frame bound the emitter wrote (0 guard trips).
    assert!(
        o.status.code() != Some(cpl_next_ir::run::EXIT_HOST_BOUND),
        "a host frame bound tripped: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o
}

fn said(o: &Output) -> String {
    format!(
        "exit {:?}, stderr {}",
        o.status.code(),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn recursion_past_the_judges_stack_traps_r0601_on_every_backend() {
    let path = case();
    let file = path.to_str().unwrap();
    let next = env!("CARGO_BIN_EXE_cpl-next");
    let oracle = env!("CARGO_BIN_EXE_cpl-next-oracle");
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
    let next = env!("CARGO_BIN_EXE_cpl-next");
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

/// The stack's lines past `trap:`'s call stack, which only the engines keep.
fn traced(o: &Output) -> (Option<i32>, Vec<String>) {
    let err = String::from_utf8_lossy(&o.stderr);
    let lines = err.lines().filter(|l| !l.starts_with("call stack: "));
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
    let next = env!("CARGO_BIN_EXE_cpl-next");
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
    // Decision 747: the host-frame bound is for the judge build; sanitizer builds check memory,
    // not depth, so the depth is held on -O2 and -O2 with UBSan.
    let builds: [&[&str]; 2] = [
        &["-std=c++17", "-O2", "-w", "-pthread", "-x", "c++"],
        &[
            "-std=c++17",
            "-O2",
            "-fsanitize=undefined",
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
    let next = env!("CARGO_BIN_EXE_cpl-next");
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
    let next = env!("CARGO_BIN_EXE_cpl-next");
    let bin = built(file);
    // 40 MB of address space: more than the judge's 16 MB, less than the host stack the
    // emitted bounds ask for this recursion, so every try is refused and the run overflows.
    let tight = Some(40_000);
    let cpp = run(next, &[file, "--judge", JUDGE, "--cpp"], "", None);
    let cpp = String::from_utf8_lossy(&cpp.stdout).to_string();
    let plain = &cpp[cpp.find("#else\nstatic const int CPL_HOST_TRIED").unwrap()..];
    let tries = &plain[plain.find("CPL_HOST_TRIES[] = {").unwrap() + 20..];
    let first: u64 = tries.split("ULL").next().unwrap().parse().unwrap();
    let wanted = first >> 20;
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
    let refused = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/conformance/core-02/product-union-domains.cp");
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

/// Each emitted fn on a call cycle, with the host frame bounds the emitter wrote it: -O2, ASan.
fn cyclic_fns(cpp: &str) -> Vec<(String, [u64; 2])> {
    let lines: Vec<&str> = cpp.lines().collect();
    (lines.windows(2))
        .filter_map(|w| {
            let rest = w[0].strip_prefix("// host frame bound: -O2 ")?;
            let (o2, asan) = rest.strip_suffix(" B")?.split_once(" B, ASan ")?;
            let name = w[1]
                .split(' ')
                .find(|t| t.starts_with('f') && t.contains('('))?;
            let name = name.split('(').next()?.to_string();
            Some((name, [o2.parse().ok()?, asan.parse().ok()?]))
        })
        .collect()
}

#[test]
fn a_recursive_fns_host_frame_is_within_its_emitted_bound() {
    let next = env!("CARGO_BIN_EXE_cpl-next");
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/conformance");
    let mut files: Vec<PathBuf> = RECURSIVE.iter().map(|c| corpus.join(c)).collect();
    files.extend([case(), case_of("prints", PRINTS)]);
    let builds: [(&[&str], usize); 2] = [(&["-O2"], 0), (&["-O2", "-fsanitize=undefined"], 0)];
    let dir = std::env::temp_dir().join(format!("cpl-run-stack-su-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut measured = 0;
    for file in &files {
        let cpp = run(next, &[file.to_str().unwrap(), "--cpp"], "", None);
        assert!(cpp.status.success(), "{}: {}", file.display(), said(&cpp));
        let text = String::from_utf8_lossy(&cpp.stdout).to_string();
        let cyclic = cyclic_fns(&text);
        std::fs::write(dir.join("a.cpp"), &text).unwrap();
        for (flags, k) in builds {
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
            for (name, bound) in &cyclic {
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
                        host <= bound[k],
                        "{} {flags:?}: {name}'s frame is {host} B, over its bound of {} B",
                        file.display(),
                        bound[k]
                    );
                }
            }
        }
    }
    assert!(measured >= files.len(), "measured {measured} frames");
}

/// Decision 747: with the emitted bounds, the generic judge's host stack fits an 8 GB address
/// space (a CI runner's), so a deep run stops at R0601, as the engine's does, on -O2 and UBSan.
#[test]
fn a_deep_run_reaches_r0601_under_an_8_gb_address_space() {
    let path = case();
    let next = env!("CARGO_BIN_EXE_cpl-next");
    let cpp = run(next, &[path.to_str().unwrap(), "--cpp"], "", None);
    assert!(cpp.status.success(), "{}", said(&cpp));
    let dir = std::env::temp_dir().join(format!("cpl-run-stack-8g-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.cpp"), &cpp.stdout).unwrap();
    let deep = "100000000";
    let engine = run(next, &[path.to_str().unwrap()], deep, None);
    for (i, flags) in [&["-O2"][..], &["-O2", "-fsanitize=undefined"]]
        .iter()
        .enumerate()
    {
        let bin = dir.join(format!("a{i}"));
        let o = (Command::new("g++").current_dir(&dir))
            .args(["-std=c++17", "-w", "-pthread", "a.cpp", "-o"])
            .arg(&bin)
            .args(*flags)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "g++: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        let o = run(bin.to_str().unwrap(), &[], deep, Some(8 << 20));
        assert!(
            o.status.code() == Some(cpl_next_ir::run::EXIT_TRAPPED)
                && String::from_utf8_lossy(&o.stderr).contains("R0601")
                && o.stdout == engine.stdout,
            "{flags:?}: {}",
            said(&o)
        );
    }
}

#[test]
fn a_frame_past_its_emitted_bound_exits_7_naming_its_fn() {
    // Decision 747: the guard page is the check. The test shrinks the -O2 host stack the C++
    // asks for to 4 MB, a bound too small for the recursion, and gives it in full.
    let path = case();
    let next = env!("CARGO_BIN_EXE_cpl-next");
    let cpp = run(
        next,
        &[path.to_str().unwrap(), "--judge", JUDGE, "--cpp"],
        "",
        None,
    );
    assert!(cpp.status.success(), "{}", said(&cpp));
    let cpp = String::from_utf8_lossy(&cpp.stdout).to_string();
    let plain = cpp.find("#else\nstatic const int CPL_HOST_TRIED").unwrap();
    let at = plain + cpp[plain..].find("CPL_HOST_TRIES[] = {").unwrap() + 20;
    let end = at + cpp[at..].find("ULL").unwrap();
    let small = format!("{}{}{}", &cpp[..at], 4u64 << 20, &cpp[end..]);
    let flags = ["-std=c++17", "-O2", "-w", "-pthread", "-x", "c++"];
    let (bin, _) = cxx::build(small.as_bytes(), &flags).expect("g++ builds it");
    let mut child = (Command::new(&bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped()))
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(PAST.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(
        o.status.code() == Some(cpl_next_ir::run::EXIT_HOST_BOUND)
            && String::from_utf8_lossy(&o.stderr).contains(
                "internal error: the host frame of d passed the bound cpl emitted for it"
            ),
        "{}",
        said(&o)
    );
}
