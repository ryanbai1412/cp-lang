//! A quick fix keeps what the program does: every runnable program in the
//! repository (lint records' `before.cp`, the conformance cases and the
//! `tests/programs` and `tests/parity` programs, with the `.in` beside
//! each or their `// input:` header, and the corpus ports on their three smallest tests) runs to the
//! same exit status and output after `cpl fix`.
//!
//! Only programs that run cleanly before the fix are held to this: a fix
//! for a checker error is meant to change what happens.
//!
//! Rule: `errors/R9`, handbook/guidelines/errors-checklist.md#r9-a-fix-is-safe-to-apply-unread.

use std::path::{Path, PathBuf};

#[path = "support/corpus_cases.rs"]
mod corpus_cases;
#[path = "support/isolated.rs"]
mod isolated;
#[path = "support/shards.rs"]
mod shards;
use std::time::Duration;

const SHARDS: usize = 64;
/// How long one `cpl fix` may take, over a shard or one program.
const FIX_LIMIT: Duration = Duration::from_secs(600);

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn programs() -> Vec<String> {
    fn walk(dir: &Path, nested: bool, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if nested {
                    walk(&path, nested, keep, out);
                }
            } else if keep(&path) {
                out.push(path);
            }
        }
    }
    let cp = |p: &Path| p.extension().is_some_and(|e| e == "cp");
    let before = |p: &Path| p.file_name().is_some_and(|n| n == "before.cp");
    let r = root();
    let mut paths = Vec::new();
    walk(&r.join("spec/lints"), true, &before, &mut paths);
    let old_runs = |p: &Path| cp(p) && cpl_corpus::programs::old_pipeline_runs(p);
    walk(&r.join("spec/conformance"), true, &old_runs, &mut paths);
    walk(
        &r.join("crates/cpl-cli/tests/programs"),
        false,
        &cp,
        &mut paths,
    );
    walk(
        &r.join("crates/cpl-cli/tests/parity"),
        false,
        &cp,
        &mut paths,
    );
    // A port runs on its tests; one with none has nothing to compare.
    for port in cpl_corpus::files(&r, "port.cp") {
        if has_cases(port.parent().unwrap()) {
            paths.push(port);
        }
    }
    let mut out: Vec<String> = paths
        .iter()
        .map(|p| {
            p.strip_prefix(&r)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    out.sort();
    assert!(out.len() > 1300, "found only {} programs", out.len());
    out
}

/// A package with a tests.toml has the cases `scripts/corpus.py make` writes
/// from it, so listing the programs makes none; each shard makes its own.
fn has_cases(dir: &Path) -> bool {
    dir.join("tests.toml").is_file() || !port_inputs(dir).is_empty()
}

/// The three smallest `tests/*.in` of a port's directory, or of what
/// `scripts/corpus.py make` wrote for a seeded problem (problem-packages/R9).
fn port_inputs(dir: &Path) -> Vec<PathBuf> {
    let cases = match dir.file_name() {
        Some(id) if dir.join("tests.toml").is_file() => {
            dir.join("../../../target/corpus-tests").join(id)
        }
        _ => dir.join("tests"),
    };
    let entries = match std::fs::read_dir(&cases) {
        Ok(entries) => entries,
        Err(_) if !dir.join("tests.toml").is_file() => return Vec::new(),
        Err(e) => panic!("{}: {e}; scripts/corpus.py make writes it", cases.display()),
    };
    let mut ins: Vec<PathBuf> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "in"))
        .collect();
    // The smallest run fastest in a debug build and still exercise the fix.
    ins.sort_by_key(|p| (std::fs::metadata(p).unwrap().len(), p.clone()));
    ins.truncate(3);
    ins
}

/// What `rel` runs on: a port its tests, any other program the `.in` beside
/// it, else its `// input:` header.
fn inputs(src: &Path) -> Vec<Vec<u8>> {
    let read = |p: &Path| std::fs::read(p).unwrap();
    let read_text = |p: &Path| std::fs::read_to_string(p).unwrap();
    if src.file_name().is_some_and(|n| n == "port.cp") {
        return port_inputs(&cpl_corpus::programs::problem_dir(src))
            .iter()
            .map(|p| read(p))
            .collect();
    }
    let input = std::fs::read(src.with_extension("in"))
        .unwrap_or_else(|_| cpl_conform::conformance::header_input(&read_text(src)));
    vec![input]
}

/// `(exit status, stdout)` of `cpl run path` on `input`, in a process of its
/// own; `None` past the time limit (a fix must not make a program loop either).
fn run(path: &Path, input: &[u8]) -> Option<(i32, Vec<u8>)> {
    let ran = isolated::cpl(
        &["run", path.to_str().unwrap()],
        input,
        Duration::from_secs(20),
    );
    ran.code.map(|code| (code, ran.stdout))
}

/// What fixing `rel` from `text` to `fixed` changed, when it changed what
/// the program does; `file` is the scratch copy to run.
fn changed(rel: &str, file: &Path, text: &str, fixed: &str) -> Option<String> {
    let inputs = inputs(&root().join(rel));
    std::fs::write(file, text).unwrap();
    let mut before = Vec::new();
    for input in &inputs {
        let r = run(file, input);
        let clean = matches!(r, Some((0, _)));
        before.push(r);
        if !clean {
            return None;
        }
    }
    std::fs::write(file, fixed).unwrap();
    let after: Vec<_> = inputs.iter().map(|i| run(file, i)).collect();
    let show = |r: &Option<(i32, Vec<u8>)>| match r {
        Some((code, _)) => format!("exit {code}"),
        None => "no exit in 20 s".to_string(),
    };
    let (b, a) = before.iter().zip(&after).find(|(b, a)| b != a)?;
    Some(format!(
        "{rel}: {} -> {}\n--- before\n{text}\n--- fixed\n{fixed}\n--- output after\n{}",
        show(b),
        show(a),
        String::from_utf8_lossy(a.as_ref().map_or(&[][..], |a| &a.1))
    ))
}

fn shard(n: usize) {
    let scratch = std::env::temp_dir().join(format!("cpl-fix-behavior-{}-{n}", std::process::id()));
    let mut copies = Vec::new();
    for (i, rel) in shards::mine(programs(), String::clone, n, SHARDS)
        .into_iter()
        .enumerate()
    {
        let src = root().join(&rel);
        let dir = scratch.join(i.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(src.file_name().unwrap());
        let text = std::fs::read_to_string(&src).unwrap();
        std::fs::write(&file, &text).unwrap();
        copies.push((rel, file, text));
    }
    // One `cpl fix` over the shard checks the stdlib once; only the
    // programs it edits are run. When it crashes, each program is fixed on
    // its own from its original text, so a crash is that program's row.
    let mut args = vec!["fix".to_string()];
    args.extend(
        copies
            .iter()
            .map(|(_, file, _)| file.to_string_lossy().into_owned()),
    );
    let mut crashed = Vec::new();
    if isolated::cpl(&args, b"", FIX_LIMIT).crashed() {
        for (rel, file, text) in &copies {
            std::fs::write(file, text).unwrap();
            let alone = isolated::cpl(&["fix", file.to_str().unwrap()], b"", FIX_LIMIT);
            if alone.crashed() {
                std::fs::write(file, text).unwrap();
                crashed.push(format!("{rel}: `cpl fix` crashed ({})", alone.ended()));
            }
        }
    }
    let edited: Vec<(&String, &PathBuf, &String, String)> = copies
        .iter()
        .map(|(rel, file, text)| (rel, file, text, std::fs::read_to_string(file).unwrap()))
        .filter(|(_, _, text, fixed)| fixed != *text)
        .collect();
    // Only the edited programs run, so only their packages' cases are made:
    // making every package's cold costs minutes of gen.py and reference runs.
    let packages: Vec<String> = edited
        .iter()
        .map(|(rel, _, _, _)| root().join(rel))
        .filter(|src| src.file_name().is_some_and(|n| n == "port.cp"))
        .map(|src| cpl_corpus::programs::problem_dir(&src))
        .filter(|dir| dir.join("tests.toml").is_file())
        .map(|dir| dir.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    let packages: Vec<&str> = packages.iter().map(String::as_str).collect();
    if !packages.is_empty() {
        corpus_cases::make(&root(), &packages);
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut wrong = crashed;
    wrong.extend(std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut wrong = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((rel, file, text, fixed)) = edited.get(i) else {
                            break;
                        };
                        wrong.extend(changed(rel, file, text, fixed));
                    }
                    wrong
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<Vec<String>>()
    }));
    let _ = std::fs::remove_dir_all(&scratch);
    assert!(
        wrong.is_empty(),
        "`cpl fix` changed what these programs do:\n\n{}",
        wrong.join("\n\n")
    );
}

shards::shard_tests!(
    shard,
    programs(),
    the_shards_cover_every_program,
    [
        fixes_keep_behaviour_0 = 0,
        fixes_keep_behaviour_1 = 1,
        fixes_keep_behaviour_2 = 2,
        fixes_keep_behaviour_3 = 3,
        fixes_keep_behaviour_4 = 4,
        fixes_keep_behaviour_5 = 5,
        fixes_keep_behaviour_6 = 6,
        fixes_keep_behaviour_7 = 7,
        fixes_keep_behaviour_8 = 8,
        fixes_keep_behaviour_9 = 9,
        fixes_keep_behaviour_10 = 10,
        fixes_keep_behaviour_11 = 11,
        fixes_keep_behaviour_12 = 12,
        fixes_keep_behaviour_13 = 13,
        fixes_keep_behaviour_14 = 14,
        fixes_keep_behaviour_15 = 15,
        fixes_keep_behaviour_16 = 16,
        fixes_keep_behaviour_17 = 17,
        fixes_keep_behaviour_18 = 18,
        fixes_keep_behaviour_19 = 19,
        fixes_keep_behaviour_20 = 20,
        fixes_keep_behaviour_21 = 21,
        fixes_keep_behaviour_22 = 22,
        fixes_keep_behaviour_23 = 23,
        fixes_keep_behaviour_24 = 24,
        fixes_keep_behaviour_25 = 25,
        fixes_keep_behaviour_26 = 26,
        fixes_keep_behaviour_27 = 27,
        fixes_keep_behaviour_28 = 28,
        fixes_keep_behaviour_29 = 29,
        fixes_keep_behaviour_30 = 30,
        fixes_keep_behaviour_31 = 31,
        fixes_keep_behaviour_32 = 32,
        fixes_keep_behaviour_33 = 33,
        fixes_keep_behaviour_34 = 34,
        fixes_keep_behaviour_35 = 35,
        fixes_keep_behaviour_36 = 36,
        fixes_keep_behaviour_37 = 37,
        fixes_keep_behaviour_38 = 38,
        fixes_keep_behaviour_39 = 39,
        fixes_keep_behaviour_40 = 40,
        fixes_keep_behaviour_41 = 41,
        fixes_keep_behaviour_42 = 42,
        fixes_keep_behaviour_43 = 43,
        fixes_keep_behaviour_44 = 44,
        fixes_keep_behaviour_45 = 45,
        fixes_keep_behaviour_46 = 46,
        fixes_keep_behaviour_47 = 47,
        fixes_keep_behaviour_48 = 48,
        fixes_keep_behaviour_49 = 49,
        fixes_keep_behaviour_50 = 50,
        fixes_keep_behaviour_51 = 51,
        fixes_keep_behaviour_52 = 52,
        fixes_keep_behaviour_53 = 53,
        fixes_keep_behaviour_54 = 54,
        fixes_keep_behaviour_55 = 55,
        fixes_keep_behaviour_56 = 56,
        fixes_keep_behaviour_57 = 57,
        fixes_keep_behaviour_58 = 58,
        fixes_keep_behaviour_59 = 59,
        fixes_keep_behaviour_60 = 60,
        fixes_keep_behaviour_61 = 61,
        fixes_keep_behaviour_62 = 62,
        fixes_keep_behaviour_63 = 63,
    ]
);
