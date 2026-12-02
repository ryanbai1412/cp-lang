//! Own's hidden generic copies over the std model and core-05 ownership cases: each site the
//! Borrows IR reports must be listed in `tests/hidden-generic-copies.txt`.

use cpl_driver::facade::{Session, Snapshot, World};
use cpl_driver::IrStage;

/// Where own copies a value only because its type is a type parameter's, at an instance where
/// it is a heap value (R05.2.2): a deep copy the program text doesn't show. The integrator's full
/// fresh run writes `tests/hidden-generic-copies.txt` from `--dump-own`, and debt-ratchet's
/// `next_hidden_generic_copies` counts it. This is the fast local guard, not the count: over
/// the std model cases and core-05's ownership cases, each site found must be listed.
#[test]
fn slow_hidden_generic_copies_are_listed() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let rows = cpl_cases::status::read(&here.join("../../tests/status.tsv"));
    let passing = cpl_cases::status::passing(&rows);
    let ids: Vec<&str> = (passing.iter().map(String::as_str))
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
    let path = here.join("tests/hidden-generic-copies.txt");
    if cpl_env::BLESS.is_set() {
        let text: String = found.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&path, text).unwrap();
        return;
    }
    let listed = std::fs::read_to_string(&path).unwrap_or_default();
    let unlisted = unlisted(&found, &listed);
    assert!(
        unlisted.is_empty(),
        "own copies hidden at sites tests/hidden-generic-copies.txt doesn't list (classify the \
         read for its instance's type, or `.clone()` it; CPL_BLESS=1 rewrites the list): \
         {unlisted:?}"
    );
}

/// The `module:line<TAB>fn` sites of `found` past the list's count for their module and fn:
/// a std edit that moves a listed site keeps it listed.
fn unlisted<'a>(found: &'a std::collections::BTreeSet<String>, listed: &str) -> Vec<&'a String> {
    let key = |l: &str| {
        let (at, f) = l.split_once('\t').unwrap_or((l, ""));
        (
            at.split(':').next().unwrap_or(at).to_string(),
            f.to_string(),
        )
    };
    let mut room = std::collections::BTreeMap::<_, usize>::new();
    listed
        .lines()
        .for_each(|l| *room.entry(key(l)).or_default() += 1);
    (found.iter())
        .filter(|l| match room.get_mut(&key(l)) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

#[test]
fn a_moved_site_stays_listed_and_one_more_in_its_fn_does_not() {
    let found: std::collections::BTreeSet<String> = ["std.seq:1193\tfold", "std.seq:1200\tfold"]
        .map(String::from)
        .into();
    assert!(unlisted(&found, "std.seq:1189\tfold\nstd.seq:1194\tfold\n").is_empty());
    assert_eq!(
        unlisted(&found, "std.seq:1189\tfold\n"),
        [&found.iter().nth(1).unwrap().clone()]
    );
}
