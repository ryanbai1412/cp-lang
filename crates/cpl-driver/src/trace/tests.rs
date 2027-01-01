//! A trace is one run over the db's build: calls, places and steps from its event stream.
use super::*;
use crate::front::items::Source;
use cpl_base::build::Checks;
use cpl_base::ids::FileId;

const SRC: &str = "var total = 0\nfn add(x: Int) -> Int = x + 1\nfn bump(k: Int):\n    \
total = total + add(k)\nlet n: Int = read()\nfor i in 0..n:\n    bump(i)\nprint(total)\n";

fn db_with(text: &str) -> (Db, BuildKey) {
    let db = crate::tests::warm();
    let f = FileId::new("main.cp");
    db.set::<Source>(f.clone(), text.into()).unwrap();
    let job = BuildKey {
        root: f,
        events: false,
        bodies: false,
        judge: None,
        checks: Checks::CHECKED,
        entry: cpl_base::build::Entry::Program,
        roots: cpl_base::build::RootSet::Main,
        opt_limit: None,
    };
    (db, job)
}

#[test]
fn a_trace_reads_its_calls_and_places_from_the_stream() {
    let (db, job) = db_with(SRC);
    let r = trace(&db, &job, "2").unwrap_or_else(|ds| panic!("{ds:?}"));
    assert_eq!(r.outcome().output, "3\n");
    assert!(r.outcome().trap.is_none());
    let calls: Vec<_> = (r.calls().iter())
        .map(|c| {
            (
                c.name.as_ref(),
                c.ordinal,
                c.depth,
                c.args.clone(),
                c.returned.clone(),
            )
        })
        .collect();
    let one = |s: &str| vec![String::from(s)];
    assert_eq!(
        calls,
        [
            ("bump", 1, 1, one("0"), None),
            ("add", 1, 2, one("0"), Some("1".into())),
            ("bump", 2, 1, one("1"), None),
            ("add", 2, 2, one("1"), Some("2".into())),
        ]
    );
    let add = &r.calls()[1];
    let exit = add.exit.expect("add returns");
    assert!(add.entry < exit && exit < r.calls()[0].exit.unwrap());
    let step = r.step(add.entry).unwrap();
    assert_eq!(
        (step.kind, step.func, step.depth),
        (&EventKind::Enter, "add", 2)
    );
    let place = r.place(add.entry).unwrap();
    assert_eq!((place.site.item.name.as_ref(), place.nth), ("add", 0));
    assert_eq!(place.call.len(), 2);
    let writes = (0..r.len())
        .filter_map(|i| r.step(i))
        .filter(|s| matches!(s.kind, EventKind::Write { shown, .. } if shown.as_ref() == "total"));
    assert_eq!(
        writes.map(|s| s.vals.to_vec()).collect::<Vec<_>>(),
        [one("0"), one("1"), one("3")]
    );
    assert!(r.step(r.len()).is_none() && r.place(r.len()).is_none());
}

#[test]
fn a_second_trace_reuses_the_build() {
    let (db, job) = db_with(SRC);
    let (two, three) = (
        trace(&db, &job, "2").unwrap(),
        trace(&db, &job, "3").unwrap(),
    );
    assert_eq!(db.computed()["program"], 1, "one build serves both runs");
    assert_eq!((two.calls().len(), three.calls().len()), (4, 6));
    assert_eq!(three.outcome().output, "6\n");
}

#[test]
fn a_program_that_does_not_build_gives_its_diagnostics() {
    let (db, job) = db_with("let x: Int = \"no\"\n");
    let ds = trace(&db, &job, "").err().expect("does not build");
    assert!(!ds.is_empty());
}

#[test]
fn tracing_a_record_keeps_the_borrowed_layout_of_its_concrete_field() {
    let (db, job) = db_with(
        "struct Pair<T>(id: T, var value: Slice<List<Int>>)
fn keep(id: Int):
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    var saved = Pair(id, b[..2])
    for w in a.windows(2):
        saved.value = w
    print(saved.value.last!)
keep(42)
",
    );
    let recording = trace(&db, &job, "").unwrap_or_else(|ds| panic!("{ds:?}"));
    assert_eq!(recording.outcome().output, "3\n");
    assert!((0..recording.len()).any(|i| recording.step(i).unwrap().vals == ["42 5 6"]));
}
