//! `export` and `preload` (plan/next/design/std-artifact.md §6) on the toy queries.

use super::*;
use std::sync::mpsc;

/// `Num(k)`, or 0 while absent.
struct Pick;
impl Query for Pick {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "pick";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<i64, DbError> {
        Ok(db.input::<Num>(k)?.unwrap_or(0))
    }
}
/// Twice of `Twice`: what a program's query reading a library's answer is.
struct Quad;
impl Query for Quad {
    type Key = ();
    type Value = i64;
    const NAME: &'static str = "quad";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<i64, DbError> {
        Ok(db.get::<Twice>(&())? * 2)
    }
}
/// The greatest `Num` around the cycle `k` <-> `k ^ 1`, by fixpoint.
struct Climb;
impl Query for Climb {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "climb";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<i64, DbError> {
        Ok(db
            .input::<Num>(k)?
            .unwrap_or(0)
            .max(db.get::<Climb>(&(k ^ 1))?))
    }
    fn bottom(_: &u32) -> Option<i64> {
        Some(i64::MIN)
    }
}
/// An input named as `Num` is.
struct Alias;
impl Input for Alias {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "Num";
}

/// A database whose durable inputs are `nums`.
fn library(nums: &[(u32, i64)]) -> Db {
    let db = Db::default();
    for &(k, v) in nums {
        db.set_durable::<Num>(k, v).unwrap();
    }
    db
}

/// `Total` and `Twice` exported from a database that computed them over `nums`.
fn exported(nums: &[(u32, i64)]) -> (Exported<Total>, Exported<Twice>) {
    let db = library(nums);
    db.get::<Twice>(&()).unwrap();
    (
        db.export::<Total>([()]).unwrap(),
        db.export::<Twice>([()]).unwrap(),
    )
}

/// `db` with `total` and `twice` preloaded against its current revision.
fn preloaded(
    db: &Db,
    (total, twice): (Exported<Total>, Exported<Twice>),
) -> Result<usize, DbError> {
    let at = db.revision();
    db.write(|db| {
        Ok(db.preload::<Total>(at, total.0, &total.1)?
            + db.preload::<Twice>(at, twice.0, &twice.1)?)
    })
}

fn memo<Q: Query>(db: &Db, key: &Q::Key) -> Option<Memo<Answer<Q>>> {
    let mut st = db.lock();
    let t = Db::table::<Q::Key, Answer<Q>>(&mut st, TypeId::of::<Q>()).unwrap();
    t.get(key).cloned()
}

const NUMS: [(u32, i64); 2] = [(1, 3), (2, 4)];

#[test]
fn a_preloaded_answer_is_read_with_no_compute() {
    let db = library(&NUMS);
    assert_eq!(preloaded(&db, exported(&NUMS)), Ok(2));
    assert_eq!(db.get::<Twice>(&()), Ok(14));
    assert_eq!(db.get::<Total>(&()), Ok(7));
    assert!(db.computed().is_empty());
    assert_eq!(db.keys().get(Twice::NAME), Some(&1));
    let rows = db.rows(Twice::NAME).unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn an_export_reads_what_its_answers_read_through_every_query() {
    let ((total, total_reads), (twice, twice_reads)) = exported(&NUMS);
    assert_eq!(total, vec![((), 7)]);
    assert_eq!(twice, vec![((), 14)]);
    let both = Reads::new().input::<Num>(2).input::<Num>(1);
    assert_eq!(total_reads, both);
    assert_eq!(twice_reads, both);
    let keys: Vec<(&str, u32)> = (twice_reads.inputs())
        .map(|(name, key)| (name, *key.downcast_ref::<u32>().unwrap()))
        .collect();
    assert_eq!(keys, vec![("Num", 1), ("Num", 2)]);
}

/// Answers come in the keys' order; the read set is the union of what each read, each read once,
/// absent reads included.
#[test]
fn an_export_reads_the_union_of_its_answers_reads() {
    let db = library(&NUMS);
    for k in [2, 1, 5, 2] {
        db.get::<Pick>(&k).unwrap();
    }
    let (answers, reads) = db.export::<Pick>([5, 1, 2]).unwrap();
    assert_eq!(answers, vec![(5, 0), (1, 3), (2, 4)]);
    assert_eq!(
        reads,
        Reads::new().input::<Num>(5).input::<Num>(1).input::<Num>(2)
    );
}

#[test]
fn a_preload_refuses_an_absent_input() {
    let lib = library(&NUMS);
    lib.get::<Pick>(&5).unwrap();
    let (answers, reads) = lib.export::<Pick>([5]).unwrap();
    let db = library(&NUMS);
    let at = db.revision();
    let got = db.write(|db| db.preload::<Pick>(at, answers, &reads));
    let absent = Refusal::Absent {
        input: "Num",
        key: "n=5".into(),
    };
    assert_eq!(got, Err(DbError::Refused(absent)));
    assert_eq!(db.keys().get(Pick::NAME), None);
}

#[test]
fn a_preload_refuses_a_removed_input() {
    let db = library(&NUMS);
    db.remove::<Num>(&2).unwrap();
    let at = db.revision();
    assert!(matches!(
        preloaded(&db, exported(&NUMS)),
        Err(DbError::Refused(Refusal::Absent { .. }))
    ));
    assert!(at == db.revision() && !db.keys().contains_key(Total::NAME));
}

/// A write landing between the witness and the preload is seen: the preload holds nothing.
#[test]
fn a_write_between_witness_and_preload_refuses() {
    let db = library(&NUMS);
    let (total, _) = exported(&NUMS);
    let (witnessed, saw) = mpsc::channel();
    let (edited, heard) = mpsc::channel();
    let db = &db;
    let got = std::thread::scope(|s| {
        let loader = s.spawn(move || {
            let at = db.revision();
            witnessed.send(()).unwrap();
            heard.recv().unwrap();
            db.write(|db| db.preload::<Total>(at, total.0, &total.1))
        });
        s.spawn(move || {
            saw.recv().unwrap();
            db.write(|db| db.set_durable::<Num>(1, 9)).unwrap();
            edited.send(()).unwrap();
        });
        loader.join().unwrap()
    });
    let changed = Refusal::Changed {
        input: "Num",
        key: "n=1".into(),
    };
    assert_eq!(got, Err(DbError::Refused(changed)));
    assert_eq!(db.get::<Total>(&()), Ok(13));
    assert_eq!(db.computed().get(Total::NAME), Some(&1));
}

#[test]
fn a_preload_refuses_outside_a_write() {
    let db = library(&NUMS);
    let ((total, reads), _) = exported(&NUMS);
    let got = db.preload::<Total>(db.revision(), total, &reads);
    assert_eq!(got, Err(DbError::Refused(Refusal::OutsideWrite)));
}

/// Two inputs sharing a name would leave a read set's order to the build.
#[test]
fn a_read_set_refuses_two_inputs_of_one_name() {
    let db = library(&NUMS);
    db.set_durable::<Alias>(1, 3).unwrap();
    let reads = Reads::new().input::<Num>(1).input::<Alias>(1);
    let at = db.revision();
    let got = db.write(|db| db.preload::<Pick>(at, vec![(1, 3)], &reads));
    assert_eq!(got, Err(DbError::InputName { name: "Num" }));
}

#[test]
fn a_preload_never_replaces_a_held_memo() {
    let db = library(&NUMS);
    db.get::<Total>(&()).unwrap();
    let ((_, reads), _) = exported(&NUMS);
    let at = db.revision();
    let got = db.write(|db| db.preload::<Total>(at, vec![((), 100)], &reads));
    assert_eq!(got, Ok(0));
    assert_eq!(db.get::<Total>(&()), Ok(7));
}

/// A preloaded memo is durable as a computed one over the same reads is.
#[test]
fn a_preloaded_answer_is_durable_as_its_reads_are() {
    let durable = library(&NUMS);
    preloaded(&durable, exported(&NUMS)).unwrap();
    let held = memo::<Twice>(&durable, &()).unwrap();
    assert!(held.durable && held.provisional.is_none());
    let rev = durable.revision();
    assert!(held.verified == rev && held.changed == rev && held.value == Ok(14));

    let program = Db::default();
    for (k, v) in NUMS {
        program.set::<Num>(k, v).unwrap();
    }
    preloaded(&program, exported(&NUMS)).unwrap();
    assert!(!memo::<Twice>(&program, &()).unwrap().durable);
}

/// After an edit, a preloaded database answers as a fresh one does.
#[test]
fn an_edit_after_a_preload_recomputes_as_a_fresh_db() {
    let db = library(&NUMS);
    preloaded(&db, exported(&NUMS)).unwrap();
    db.set_durable::<Num>(1, 10).unwrap();
    let fresh = library(&[(1, 10), (2, 4)]);
    assert_eq!(db.get::<Twice>(&()), fresh.get::<Twice>(&()));
    assert_eq!(db.get::<Twice>(&()), Ok(28));
    assert_eq!(db.computed(), fresh.computed());
}

#[test]
fn removing_an_input_sweeps_preloaded_answers() {
    let db = library(&NUMS);
    preloaded(&db, exported(&NUMS)).unwrap();
    db.remove::<Num>(&1).unwrap();
    assert_eq!(db.keys().get(Total::NAME), Some(&0));
    assert_eq!(db.keys().get(Twice::NAME), Some(&0));
    assert_eq!(db.get::<Twice>(&()), Ok(8));
}

/// A preloaded answer depends on its inputs, not on the queries it read, so an edit reruns it
/// (§9: intermediate cutoff is lost); recomputed to the same value it reruns none of its readers.
#[test]
fn an_equal_recompute_cuts_off_at_a_preloaded_answer() {
    let db = library(&NUMS);
    preloaded(&db, exported(&NUMS)).unwrap();
    assert_eq!(db.get::<Quad>(&()), Ok(28));
    db.set_durable::<Num>(1, 4).unwrap();
    db.set_durable::<Num>(2, 3).unwrap();
    assert_eq!(db.get::<Quad>(&()), Ok(28));
    let computed = db.computed();
    assert_eq!(computed.get(Total::NAME), Some(&1));
    assert_eq!(computed.get(Twice::NAME), Some(&1));
    assert_eq!(computed.get(Quad::NAME), Some(&1));
}

#[test]
fn a_fork_keeps_preloaded_memos() {
    let db = library(&NUMS);
    preloaded(&db, exported(&NUMS)).unwrap();
    let fork = db.fork();
    assert_eq!(fork.get::<Twice>(&()), Ok(14));
    assert!(fork.computed().is_empty());
}

/// Each library exports its own keys, so a program's answers of the same query change nothing.
#[test]
fn an_export_beside_a_programs_answers_equals_the_library_alone() {
    let lib = library(&NUMS);
    lib.get::<Pick>(&1).unwrap();
    lib.get::<Pick>(&2).unwrap();
    let alone = lib.export::<Pick>([1, 2]).unwrap();
    let db = library(&NUMS);
    db.set::<Num>(7, 1).unwrap();
    for k in [7, 1, 2] {
        db.get::<Pick>(&k).unwrap();
    }
    assert_eq!(db.export::<Pick>([1, 2]), Ok(alone));
    assert!(matches!(
        db.export::<Pick>([7]),
        Err(DbError::NotDurable { .. })
    ));
}

#[test]
fn an_export_refuses_a_key_with_no_answer() {
    let db = library(&NUMS);
    db.get::<Pick>(&1).unwrap();
    let not_held = DbError::NotHeld {
        query: "pick",
        key: "n=2".into(),
    };
    assert_eq!(db.export::<Pick>([1, 2]), Err(not_held));
}

#[test]
fn an_export_refuses_a_stale_answer() {
    let db = library(&NUMS);
    db.get::<Twice>(&()).unwrap();
    db.set_durable::<Num>(1, 5).unwrap();
    let stale = DbError::Stale {
        query: "twice",
        key: String::new(),
    };
    assert_eq!(db.export::<Twice>([()]), Err(stale));
}

#[test]
fn an_export_refuses_a_provisional_answer() {
    let db = library(&NUMS);
    db.get::<Pick>(&2).unwrap();
    {
        let mut st = db.lock();
        let t = Db::table::<u32, Answer<Pick>>(&mut st, TypeId::of::<Pick>()).unwrap();
        t.get_mut(&2).unwrap().provisional = Some((std::thread::current().id(), 0));
    }
    let unsettled = DbError::Unsettled {
        query: "pick",
        key: "n=2".into(),
    };
    assert_eq!(db.export::<Pick>([2]), Err(unsettled));
}

/// A failed answer is exported as its own error.
#[test]
fn an_export_refuses_a_failed_answer() {
    let db = Db::default();
    let cycle = db.get::<Loop>(&0).unwrap_err();
    assert_eq!(db.export::<Loop>([0]), Err(cycle));
}

/// A cycle that read only durable inputs settles durable, so it exports and preloads.
#[test]
fn a_settled_durable_cycle_exports_and_preloads() {
    let nums = [(0, 3), (1, 5)];
    let lib = library(&nums);
    assert_eq!(lib.get::<Climb>(&0), Ok(5));
    let (answers, reads) = lib.export::<Climb>([0, 1]).unwrap();
    assert_eq!(answers, vec![(0, 5), (1, 5)]);
    assert_eq!(reads, Reads::new().input::<Num>(1).input::<Num>(0));
    let db = library(&nums);
    let at = db.revision();
    assert_eq!(
        db.write(|db| db.preload::<Climb>(at, answers, &reads)),
        Ok(2)
    );
    assert_eq!(db.get::<Climb>(&1), Ok(5));
    assert!(db.computed().is_empty());
}

/// One key reading a program's input leaves every key of its cycle not durable.
#[test]
fn a_settled_cycle_reading_a_programs_input_is_not_durable() {
    let db = library(&[(0, 3)]);
    db.set::<Num>(1, 5).unwrap();
    assert_eq!(db.get::<Climb>(&0), Ok(5));
    for k in [0, 1] {
        assert!(matches!(
            db.export::<Climb>([k]),
            Err(DbError::NotDurable { .. })
        ));
    }
}

/// A program's edit leaves a settled durable cycle fresh with no walk of what it read; a
/// durable edit still reruns it.
#[test]
fn a_programs_edit_reruns_no_settled_durable_cycle() {
    let db = library(&[(0, 3), (1, 5)]);
    db.set::<Num>(9, 1).unwrap();
    assert_eq!(db.get::<Climb>(&0), Ok(5));
    let computed = db.computed();
    db.set::<Num>(9, 2).unwrap();
    assert_eq!(db.get::<Climb>(&0), Ok(5));
    assert_eq!(db.get::<Climb>(&1), Ok(5));
    assert_eq!(db.computed(), computed);
    db.set_durable::<Num>(0, 8).unwrap();
    assert_eq!(db.get::<Climb>(&1), Ok(8));
    assert_eq!(db.get::<Climb>(&0), Ok(8));
}

#[test]
fn an_export_refuses_an_answer_that_is_not_durable() {
    let db = Db::default();
    db.set::<Num>(1, 3).unwrap();
    db.get::<Total>(&()).unwrap();
    let not_durable = DbError::NotDurable {
        query: "total",
        key: String::new(),
    };
    assert_eq!(db.export::<Total>([()]), Err(not_durable));
}

/// A query read whose answer is gone fails the export. Removing an input sweeps its readers too,
/// so only a memo dropped by hand, as a bug would, reaches this.
#[test]
fn an_export_refuses_a_read_with_no_settled_answer() {
    let db = library(&NUMS);
    db.get::<Twice>(&()).unwrap();
    {
        let mut st = db.lock();
        let t = Db::table::<(), Answer<Total>>(&mut st, TypeId::of::<Total>()).unwrap();
        t.remove(&());
    }
    let unsettled = DbError::Unsettled {
        query: "total",
        key: String::new(),
    };
    assert_eq!(db.export::<Twice>([()]), Err(unsettled));
}
