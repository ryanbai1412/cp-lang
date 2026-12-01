//! Own's hidden generic copies over the std model and core-05 ownership cases: each site the
//! Borrows IR reports must be listed in `tests/hidden-generic-copies.txt`.

use cpl_next::facade::{Session, Snapshot, World};
use cpl_next::IrStage;

/// Where own copies a value only because its type is a type parameter's, at an instance where
/// it is a heap value (R05.2.2): a deep copy the program text doesn't show. The integrator's full
/// fresh run writes `tests/hidden-generic-copies.txt` from `--dump-own`, and debt-ratchet's
/// `next_hidden_generic_copies` counts it. This is the fast local guard, not the count: over
/// the std model cases and core-05's ownership cases, each site found must be listed.
#[test]
fn slow_hidden_generic_copies_are_listed() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let status = std::fs::read_to_string(here.join("../../tests/status.tsv")).unwrap();
    let ids: Vec<&str> = (status.lines())
        .filter_map(|l| l.split_once("\tpass\t").map(|(id, _)| id))
        .filter(|l| l.starts_with("std-models/") || l.starts_with("core-05/"))
        .collect();
    let workers = 4;
    let found: std::collections::BTreeSet<String> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..workers)
            .map(|w| {
                let ids = &ids;
                s.spawn(move || {
                    let base = Snapshot::new(World::Closed);
                    let mut session = Session::open(base.clone());
                    let mut found = std::collections::BTreeSet::new();
                    for id in ids.iter().skip(w).step_by(workers) {
                        let path = here.join("../../spec/conformance").join(id);
                        let Ok(src) = std::fs::read_to_string(&path) else {
                            continue;
                        };
                        session = session.at(base.with_file("program.cp", &src));
                        let Ok(text) = session.ir("program.cp", IrStage::Borrows) else {
                            continue;
                        };
                        found.extend(
                            (text.lines())
                                .filter_map(|l| l.strip_prefix("hidden copy "))
                                .map(str::to_string),
                        );
                    }
                    found
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    let listed =
        (std::fs::read_to_string(here.join("tests/hidden-generic-copies.txt"))).unwrap_or_default();
    let unlisted: Vec<&String> = (found.iter())
        .filter(|l| !listed.lines().any(|m| m == l.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "own copies hidden at sites tests/hidden-generic-copies.txt doesn't list (classify the \
         read for its instance's type, or `.clone()` it): {unlisted:?}"
    );
}
