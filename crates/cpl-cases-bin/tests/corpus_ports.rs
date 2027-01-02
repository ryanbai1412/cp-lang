//! Every corpus port checks (handbook/domains/idioms.md): each package's `port.cp` and `dream.cp`
//! under `corpus/problems`, walked by `cpl_corpus`, checked through ownership as `cpl check`
//! does. Each file's verdict is a row of `tests/corpus.tsv` in `tests/status.tsv`'s format
//! (`cpl_cases::status`): `pass`, `reject` with its first error and its errors counted (how many,
//! and their distinct codes: a row whose errors grow is worse), or `crash`. A run prints
//! the rows that changed, writes better ones back, and fails on a worse one, or a new file that
//! doesn't check, unless a `tests/debt.toml` row owes it (`status: PATH check next`) or
//! `CPL_BLESS=1` records it. `CPL_NEXT_SHARD=i/n` checks one shard, as CI's conform job does.
//! Every passing port also emits its complete judge file under the strict 32 KiB cap.
//! An exact list in `CPL_NEXT_CASES` checks those paths without updating the ledger.

use cpl_api::{judge_of, Change, Depth, FileId, Severity, Workspace};
use cpl_cases::shard::{read_costs, shard_spec, Shards};
use cpl_cases::status::{self, Change as Moved, Diags, Key, Row, Rows};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The ledger, from the repository root.
const LEDGER: &str = "tests/corpus.tsv";
/// The files one workspace checks before a fresh one replaces it: a workspace keeps every
/// file's answers, so one per thread for the whole corpus would hold them all.
const PER_WORKSPACE: usize = 64;
/// Preserve the smallest measured margin across passing ports. Tighten this
/// budget as the emitter shrinks, independently of the public judge limit.
const SUBMISSION_BUDGET: usize = 32 * 1024 - 128;

fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().expect("the checkout's root")
}

/// Each package's `port.cp` and `dream.cp`, by repository-relative path.
fn ports(root: &Path) -> Vec<String> {
    (cpl_corpus::packages(root).iter())
        .flat_map(|dir| ["port.cp", "dream.cp"].map(|leaf| dir.join(leaf)))
        .filter(|p| p.is_file())
        .map(|p| p.strip_prefix(root).unwrap().to_string_lossy().into_owned())
        .collect()
}

fn key(path: &str) -> Key {
    Key::new(path, "check", "next")
}

/// `path`'s row: `pass`, or `reject` with the first error as `CODE: message` and every error
/// counted. Warnings (lints) are not counted: a new lint is not a regression of the checker.
fn verdict(
    ws: &mut Workspace,
    root: &Path,
    path: &str,
    sizes: &Mutex<Vec<(usize, String)>>,
) -> Row {
    let full = root.join(path).to_string_lossy().into_owned();
    let text = match std::fs::read_to_string(&full) {
        Ok(text) => text,
        Err(e) => return Row::new("crash", &format!("unread: {e}")),
    };
    let file = FileId::new(&full);
    let profile = Path::new(path)
        .ends_with("port.cp")
        .then(|| judge_of(&text));
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: Arc::from(text),
    }]);
    let snapshot = ws.snapshot();
    let found = snapshot.file(&file).map(|f| f.diagnostics(Depth::Full));
    match found {
        Some(Ok(diags)) => {
            let errors: Vec<_> = (diags.iter())
                .filter(|d| d.severity == Severity::Error)
                .collect();
            match errors.first() {
                None => {
                    // Count the actual submission, including the source comment and
                    // the profile's choice of inline hints. Dreams are design sketches.
                    if let Some(profile) = profile {
                        let profile = profile.expect("a known judge");
                        let file = snapshot
                            .emit_cpp(&file, &profile)
                            .expect("active snapshot")
                            .unwrap_or_else(|errors| {
                                panic!("{path}: a checked port must emit judge C++: {errors:?}")
                            });
                        sizes
                            .lock()
                            .unwrap()
                            .push((file.text.len(), path.to_owned()));
                    }
                    Row::new("pass", "")
                }
                Some(d) => {
                    Row::new("reject", &format!("{}: {}", d.code.0, d.message)).with_diags(Diags {
                        count: errors.len(),
                        codes: errors.iter().map(|d| d.code.0.to_string()).collect(),
                    })
                }
            }
        }
        Some(Err(_)) => Row::new("crash", "cancelled"),
        None => Row::new("crash", "the workspace lost the file"),
    }
}

/// Every path's row, checked on one thread per core on the analysis stack; a panic is a
/// `crash` row and the thread goes on with a fresh workspace.
fn check_all(root: &Path, paths: &[String]) -> Rows {
    let next = AtomicUsize::new(0);
    let got = Mutex::new(Rows::new());
    let sizes = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            let thread = std::thread::Builder::new().stack_size(cpl_api::ANALYSIS_STACK);
            let job = || {
                // Share std across workers. Each fork keeps its own files and answers.
                let mut ws = Workspace::disk_warm();
                let mut used = 0;
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(i) else { break };
                    if used == PER_WORKSPACE {
                        (ws, used) = (Workspace::disk_warm(), 0);
                    }
                    used += 1;
                    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        verdict(&mut ws, root, path, &sizes)
                    }));
                    let row = ran.unwrap_or_else(|p| {
                        ws = Workspace::disk_warm();
                        let why = (p.downcast_ref::<String>().cloned())
                            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
                        Row::new("crash", &format!("panic: {}", why.unwrap_or_default()))
                    });
                    got.lock().unwrap().insert(key(path), row);
                }
            };
            thread.spawn_scoped(s, job).expect("a checking thread");
        }
    });
    // Keep the submission budget independent of blessing checker verdicts.
    let mut sizes = sizes.into_inner().unwrap();
    sizes.sort_unstable();
    if let Some((bytes, path)) = sizes.last() {
        println!(
            "{} submissions, largest {path} ({bytes} bytes)",
            sizes.len()
        );
    }
    let oversized: Vec<_> = sizes
        .iter()
        .filter(|(bytes, _)| *bytes > SUBMISSION_BUDGET)
        .collect();
    assert!(
        oversized.is_empty(),
        "judge files must leave 128 bytes under 32 KiB: {oversized:?}"
    );
    got.into_inner().unwrap()
}

#[test]
fn every_corpus_port_has_its_recorded_check() {
    let root = root();
    let on_disk = ports(&root);
    let selected = cpl_cases::run::listed_cases();
    let shard = cpl_env::NEXT_SHARD.text().map(|s| shard_spec(&s));
    if let Some(ids) = &selected {
        assert!(shard.is_none(), "choose CPL_NEXT_CASES or CPL_NEXT_SHARD");
        assert!(!ids.is_empty(), "empty port list in CPL_NEXT_CASES");
        for id in ids {
            assert!(on_disk.contains(id), "unknown port in CPL_NEXT_CASES: {id}");
        }
    }
    let dealt = shard.map(|(i, n)| {
        let costs = read_costs(&root).unwrap();
        (
            i,
            Shards::deal(on_disk.iter().map(String::as_str), &costs, n),
        )
    });
    let mine = |p: &str| {
        selected.as_ref().is_none_or(|ids| ids.contains(p))
            && dealt.as_ref().is_none_or(|(i, s)| s.contains(p, *i))
    };
    assert!(on_disk.len() > 500, "{} corpus ports", on_disk.len());
    let paths: Vec<String> = on_disk.iter().filter(|p| mine(p)).cloned().collect();
    let got = check_all(&root, &paths);

    let ledger = root.join(LEDGER);
    let listed = status::read(&ledger);
    let owed =
        status::owed(&std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default());
    let bless = selected.is_none() && cpl_env::BLESS.is_set();
    let mut worse = Vec::new();
    for (k, row) in &got {
        let was = listed.get(k).map_or("no row".to_string(), Row::outcome);
        match status::compare(listed.get(k), row) {
            Moved::Same => {}
            Moved::Better => println!("better: {k}: {was} -> {}", row.outcome()),
            Moved::Worse if owed.contains(k) || bless => {
                println!("recorded: {k}: {was} -> {}: {}", row.outcome(), row.note)
            }
            Moved::Worse => worse.push(format!("{k}: {was} -> {}: {}", row.outcome(), row.note)),
        }
    }
    if selected.is_none() {
        let gone = status::gone(&listed, &got, |k| {
            mine(&k.case) && !on_disk.contains(&k.case)
        });
        gone.iter()
            .for_each(|k| println!("gone: {k}: its row is dropped"));
        let merged = status::merge(&listed, &got, &gone, bless, &owed);
        if merged != listed {
            std::fs::write(&ledger, status::render(&merged)).unwrap();
        }
    }
    let passing = got.values().filter(|r| r.verdict == "pass").count();
    println!("corpus ports: {passing}/{} check", got.len());
    assert!(
        worse.is_empty(),
        "{} corpus ports check worse than {LEDGER} says, or are new and don't check \
         (fix the port, owe the row in tests/debt.toml, or review the full run with CPL_BLESS=1):\n{}",
        worse.len(),
        worse.join("\n")
    );
}
