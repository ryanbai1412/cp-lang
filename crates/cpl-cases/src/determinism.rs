//! Check case.determinism: every case compiled and run twice, by different workers in a
//! different order, leaves byte-identical files (diagnostics, each form's output, the emitted
//! C++). A worker's std is loaded once and shared, so order is where nondeterminism would show.

use crate::run::{Ended, Worker, HOST_TIMING, LIMIT};
use std::path::{Path, PathBuf};

/// A case whose two passes left different files, and the first such file.
#[derive(Debug, PartialEq)]
pub struct Split {
    pub id: String,
    pub file: String,
}

/// Runs `cases` twice into `out/a` and `out/b` on `workers` workers each and returns the cases
/// whose files differ, and how many cases a pass did not finish (they are not compared).
/// [`crate::run::init`] must have named the oracle.
pub fn check(cases: &[(String, PathBuf)], out: &Path, workers: usize) -> (Vec<Split>, usize) {
    let workers = workers.max(1);
    let forward: Vec<usize> = (0..cases.len()).collect();
    let backward: Vec<usize> = forward.iter().rev().copied().collect();
    let paths: Vec<&Path> = cases.iter().map(|(_, p)| p.as_path()).collect();
    let a = pass(cases, &paths, &forward, &out.join("a"), &[], workers);
    let b = pass(cases, &paths, &backward, &out.join("b"), &[], workers);
    compare(cases, out, (&a, &b), compared)
}

/// Whether two runs' copies of file `name` must match: every file but the host's timings.
pub fn compared(name: &str) -> bool {
    !HOST_TIMING.contains(&name)
}

/// The cases both passes finished whose files named `keep` differ between `out/a` and `out/b`,
/// and how many cases a pass did not finish.
pub fn compare(
    cases: &[(String, PathBuf)],
    out: &Path,
    (a, b): (&[bool], &[bool]),
    keep: impl Fn(&str) -> bool,
) -> (Vec<Split>, usize) {
    let mut splits = Vec::new();
    let mut unfinished = 0;
    for (i, (id, _)) in cases.iter().enumerate() {
        let dirs = (case_dir(&out.join("a"), id), case_dir(&out.join("b"), id));
        if !(a[i] && b[i]) {
            unfinished += 1;
        } else if let Some(file) = first_difference(&dirs.0, &dirs.1, &keep) {
            let id = id.clone();
            splits.push(Split { id, file });
        }
    }
    (splits, unfinished)
}

/// Where case `id`'s files go under `out`.
pub fn case_dir(out: &Path, id: &str) -> PathBuf {
    out.join(id.replace('/', "__"))
}

/// Which cases finished: `order` dealt round-robin to `workers` workers given `extra` flags,
/// case `i` compiled from `paths[i]` into its dir under `out`.
pub fn pass(
    cases: &[(String, PathBuf)],
    paths: &[&Path],
    order: &[usize],
    out: &Path,
    extra: &[String],
    workers: usize,
) -> Vec<bool> {
    let _ = std::fs::remove_dir_all(out);
    let done = std::sync::Mutex::new(vec![false; cases.len()]);
    std::thread::scope(|s| {
        for w in 0..workers {
            let (done, mine) = (&done, order.iter().skip(w).step_by(workers));
            s.spawn(move || {
                let mut worker = Worker::with_args(LIMIT, extra);
                for &i in mine {
                    let (path, dir) = (paths[i], case_dir(out, &cases[i].0));
                    let text = std::fs::read_to_string(path).unwrap_or_default();
                    let ok = std::fs::create_dir_all(&dir).is_ok()
                        && crate::artifact::write(dir.join("in"), crate::header_input(&text))
                            .is_ok();
                    match ok.then(|| worker.finished(path, &dir)) {
                        Some(Ended::Done) => done.lock().unwrap()[i] = true,
                        Some(Ended::Died | Ended::Stuck) => {
                            let _ = worker.child.kill();
                            worker = Worker::with_args(LIMIT, extra);
                        }
                        None => {}
                    }
                }
                let _ = worker.child.kill();
            });
        }
    });
    done.into_inner().unwrap()
}

/// The first file name `keep` passes, in order, that is in only one of the dirs or differs
/// between them.
pub fn first_difference(a: &Path, b: &Path, keep: impl Fn(&str) -> bool) -> Option<String> {
    let names = |d: &Path| -> Vec<String> {
        let mut v: Vec<String> = (std::fs::read_dir(d).into_iter().flatten().flatten())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| keep(n))
            .collect();
        v.sort();
        v
    };
    let (na, nb) = (names(a), names(b));
    if na != nb {
        let only = na
            .iter()
            .chain(&nb)
            .find(|n| !(na.contains(n) && nb.contains(n)));
        return Some(only.cloned().unwrap_or_default());
    }
    na.into_iter()
        .find(|n| std::fs::read(a.join(n)).ok() != std::fs::read(b.join(n)).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_difference_names_a_changed_or_missing_file() {
        let t = std::env::temp_dir().join(format!("cpl-det-{}", std::process::id()));
        let (a, b) = (t.join("a"), t.join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
            crate::artifact::write(d.join("c++"), "int main(){}").unwrap();
        }
        assert_eq!(first_difference(&a, &b, |_| true), None);
        crate::artifact::write(b.join("raw.out"), "1").unwrap();
        assert_eq!(
            first_difference(&a, &b, |_| true).as_deref(),
            Some("raw.out")
        );
        crate::artifact::write(a.join("raw.out"), "2").unwrap();
        assert_eq!(
            first_difference(&a, &b, |_| true).as_deref(),
            Some("raw.out")
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn runs_that_differ_only_in_host_timing_do_not_split() {
        let t = std::env::temp_dir().join(format!("cpl-det-timing-{}", std::process::id()));
        let (a, b) = (t.join("a"), t.join("b"));
        for (d, ms) in [(&a, "12"), (&b, "13")] {
            std::fs::create_dir_all(d).unwrap();
            crate::artifact::write(d.join("c++"), "int main(){}").unwrap();
            for name in HOST_TIMING {
                crate::artifact::write(d.join(name), ms).unwrap();
            }
        }
        assert_eq!(first_difference(&a, &b, compared), None);
        crate::artifact::write(b.join("c++"), "int main(){return 1;}").unwrap();
        assert_eq!(first_difference(&a, &b, compared).as_deref(), Some("c++"));
        let _ = std::fs::remove_dir_all(&t);
    }
}
