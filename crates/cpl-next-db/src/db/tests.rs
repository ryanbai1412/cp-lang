use super::*;
use cpl_next_base::log::Topic;

struct Num;
impl Input for Num {
    type Key = u32;
    type Value = i64;
}
struct Total;
impl Query for Total {
    type Key = ();
    type Value = i64;
    const NAME: &'static str = "total";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<i64, DbError> {
        Ok(db.input::<Num>(&1)?.unwrap_or(0) + db.input::<Num>(&2)?.unwrap_or(0))
    }
}
struct Twice;
impl Query for Twice {
    type Key = ();
    type Value = i64;
    const NAME: &'static str = "twice";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<i64, DbError> {
        Ok(db.get::<Total>(&())? * 2)
    }
}
struct Loop;
impl Query for Loop {
    type Key = u32;
    type Value = u32;
    const NAME: &'static str = "loop";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<u32, DbError> {
        Ok(db.get::<Loop>(&(k ^ 1))? + 1)
    }
}
/// Reads `Loop`'s cycle as no answer: by `get`, or by `read_cycle`, as a reader that says
/// the cycle itself.
struct Swallow;
impl Query for Swallow {
    type Key = bool;
    type Value = u32;
    const NAME: &'static str = "swallow";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, says: &bool) -> Result<u32, DbError> {
        let got = match says {
            true => db.read_cycle::<Loop>(&0),
            false => db.get::<Loop>(&0),
        };
        Ok(got.unwrap_or(0))
    }
}
/// The nodes reachable from a node of the graph 0 -> 1, 1 -> 0, 1 -> 2, 3 -> 1.
struct Reach;
impl Query for Reach {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "reach";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let next: &[u32] = match k {
            0 => &[1],
            1 => &[0, 2],
            3 => &[1],
            _ => &[],
        };
        let mut out = vec![*k];
        for n in next {
            out.extend(db.get::<Reach>(n)?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &u32) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}

#[test]
fn a_removed_input_is_read_as_absent() {
    let db = Db::default();
    db.set::<Num>(1, 5).unwrap();
    db.set::<Num>(2, 7).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(12));
    db.remove::<Num>(&2).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    db.remove::<Num>(&2).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    assert_eq!(db.computed().get(Total::NAME), Some(&2));
}

/// A key read as absent stays read until it is set: other inputs changing reruns nothing,
/// and setting it, or removing it once set, does.
#[test]
fn an_absent_input_read_is_fresh_until_it_is_set() {
    let db = Db::default();
    db.set::<Num>(1, 5).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    db.set::<Num>(3, 1).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    assert_eq!(db.computed().get(Total::NAME), Some(&1));
    db.set::<Num>(2, 7).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(12));
    db.remove::<Num>(&2).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    db.set::<Num>(3, 2).unwrap();
    assert_eq!(db.get::<Total>(&()), Ok(5));
    assert_eq!(db.computed().get(Total::NAME), Some(&3));
}

/// An answer is recomputed only when what it read changed, and one whose new answer equals
/// the old stops there: its readers are not recomputed.
#[test]
fn a_query_reruns_only_when_what_it_read_changed() {
    let db = Db::default();
    assert_eq!(db.set::<Num>(1, 2), Ok(()));
    assert_eq!(db.set::<Num>(2, 3), Ok(()));
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    let n = |db: &Db, q| db.computed().get(q).copied().unwrap_or(0);
    assert_eq!((n(&db, "total"), n(&db, "twice")), (1, 1));
    assert_eq!(db.set::<Num>(1, 2), Ok(()));
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    assert_eq!((n(&db, "total"), n(&db, "twice")), (1, 1));
    assert_eq!(db.set::<Num>(1, 3), Ok(()));
    assert_eq!(db.set::<Num>(2, 2), Ok(()));
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    assert_eq!((n(&db, "total"), n(&db, "twice")), (2, 1));
    assert_eq!(db.set::<Num>(2, 4), Ok(()));
    assert_eq!(db.get::<Twice>(&()), Ok(14));
    assert_eq!((n(&db, "total"), n(&db, "twice")), (3, 2));
}

/// A cycle of a query with a `bottom` answer is recomputed until it stops growing, to the same answers
/// whichever key was asked first, and a key outside the cycle reads the settled answers.
#[test]
fn a_fixpoint_cycle_settles_to_the_same_answers_in_any_order() {
    for first in [0, 1, 3] {
        let db = Db::default();
        db.get::<Reach>(&first).unwrap();
        let all = [0, 1, 3].map(|k| db.get::<Reach>(&k));
        assert_eq!(
            all,
            [Ok(vec![0, 1, 2]), Ok(vec![0, 1, 2]), Ok(vec![0, 1, 2, 3])],
            "asked {first} first"
        );
    }
}

/// A cycle through a query that may not read itself is an error at each of its keys,
/// whichever key was asked first.
#[test]
fn a_cycle_is_an_error_at_each_key_whichever_is_asked_first() {
    let cycle = |k: u32| {
        Err(DbError::Cycle {
            query: "loop",
            key: format!("n={k}"),
        })
    };
    for first in [0, 1] {
        let db = Db::default();
        assert_eq!(db.get::<Loop>(&first), cycle(first));
        assert_eq!(
            [db.get::<Loop>(&0), db.get::<Loop>(&1)],
            [cycle(0), cycle(1)]
        );
    }
}

#[test]
fn a_cycle_error_read_fails_its_reader_unless_the_reader_says_it() {
    let db = Db::default();
    let cycle = Err(DbError::Cycle {
        query: "loop",
        key: "n=0".to_string(),
    });
    assert_eq!(db.get::<Swallow>(&false), cycle);
    assert_eq!(db.get::<Swallow>(&true), Ok(0));
}

/// Holds its first caller inside `compute` until a second thread has read the same key.
struct Held;
static ENTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RELEASED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
impl Query for Held {
    type Key = ();
    type Value = u32;
    const NAME: &'static str = "held";
    const STAGE: Topic = Topic::Query;
    fn compute(_: &Computing<Self>, _: &()) -> Result<u32, DbError> {
        use std::sync::atomic::Ordering::SeqCst;
        if !ENTERED.swap(true, SeqCst) {
            while !RELEASED.load(SeqCst) {
                std::thread::yield_now();
            }
        }
        Ok(7)
    }
}

/// A key one thread is computing is not a cycle for another thread that reads it: the reader
/// waits for that answer, and the key is computed once.
#[test]
fn another_threads_query_is_awaited_not_a_cycle() {
    use std::sync::atomic::Ordering::SeqCst;
    let db = Db::default();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| db.get::<Held>(&()));
        while !ENTERED.load(SeqCst) {
            std::thread::yield_now();
        }
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            RELEASED.store(true, SeqCst);
        });
        assert_eq!(db.get::<Held>(&()), Ok(7));
        assert_eq!(first.join().unwrap(), Ok(7));
    });
    assert_eq!(db.computed().get("held"), Some(&1));
}

struct Fan;
impl Query for Fan {
    type Key = u32;
    type Value = u32;
    const NAME: &'static str = "fan";
    const STAGE: Topic = Topic::Query;
    /// Key 0 starts threads that all read key 1; key 2's threads read key 2 itself.
    fn compute(db: &Computing<Self>, k: &u32) -> Result<u32, DbError> {
        match k {
            0 => Ok(db
                .each(&[1u32; 8], |db, k| db.get::<Fan>(k))
                .into_iter()
                .flatten()
                .sum()),
            2 => Ok(db
                .each(&[2u32], |db, k| db.get::<Fan>(k).unwrap_or(5))
                .iter()
                .sum()),
            _ => Ok(1),
        }
    }
}

/// The driver's threads, as `Db::spawning` takes them.
struct Threads;
impl Spawn for Threads {
    fn all<'s>(&self, jobs: Vec<Box<dyn FnOnce() + Send + 's>>) {
        std::thread::scope(|s| jobs.into_iter().for_each(|j| drop(s.spawn(j))));
    }
}

/// Threads `each` starts share keys: each key is computed once.
#[test]
fn threads_started_by_each_compute_a_shared_key_once() {
    let db = Db::default().spawning(Arc::new(Threads));
    assert_eq!(db.get::<Fan>(&0), Ok(8));
    assert_eq!(db.computed().get("fan"), Some(&2));
}

/// A started thread reading the key its starter computes gets a cycle, never a deadlock.
#[test]
fn a_started_thread_reading_its_starters_key_is_a_cycle() {
    let db = Db::default().spawning(Arc::new(Threads));
    assert_eq!(db.get::<Fan>(&2), Ok(5));
}

struct Spread;
impl Query for Spread {
    type Key = u32;
    type Value = u32;
    const NAME: &'static str = "spread";
    const STAGE: Topic = Topic::Query;
    /// Key 0 reads keys 1 to 16 side by side; each sleeps an amount that inverts its order.
    fn compute(db: &Computing<Self>, k: &u32) -> Result<u32, DbError> {
        if *k == 0 {
            let keys: Vec<u32> = (1..=16).collect();
            return Ok(db
                .each(&keys, |db, k| db.get::<Spread>(k))
                .into_iter()
                .flatten()
                .sum());
        }
        std::thread::sleep(std::time::Duration::from_millis(u64::from(17 - k)));
        Ok(*k)
    }
}

/// A logging database's `each` logs in item order, whatever order threads would have run in.
#[test]
fn logs_of_started_threads_read_in_item_order() {
    use cpl_next_base::log::{Event, Level, Sink, Topic};
    #[derive(Default)]
    struct Keep(std::sync::Mutex<Vec<String>>);
    impl Sink for Keep {
        fn on(&self, _: Topic, _: Level, _: Option<&str>) -> bool {
            true
        }
        fn emit(&self, e: &Event<'_>) {
            let n = e
                .fields
                .iter()
                .filter(|(k, _)| *k != "stage")
                .map(|(_, v)| v.to_string())
                .collect::<String>();
            self.0.lock().unwrap().push(n);
        }
    }
    let keep = Arc::new(Keep::default());
    let db = Db::logged(keep.clone()).spawning(Arc::new(Threads));
    assert_eq!(db.get::<Spread>(&0), Ok(136));
    let want: Vec<String> = (0..=16).map(|k| k.to_string()).collect();
    assert_eq!(*keep.0.lock().unwrap(), want);
}

#[test]
fn rows_show_every_held_answer_without_computing_one() {
    let db = Db::default();
    db.set::<Num>(1, 3).unwrap();
    db.set::<Num>(2, 4).unwrap();
    assert_eq!(db.rows("twice"), None);
    assert_eq!(db.get::<Twice>(&()), Ok(14));
    assert_eq!(db.queries(), ["total", "twice"]);
    let value = |name: &str| db.rows(name).unwrap()[0].value.text();
    assert_eq!(
        (value("total"), value("twice")),
        ("debug=7".into(), "debug=14".into())
    );
    assert!(db.get::<Loop>(&0).is_err());
    let looped = db.rows("loop").unwrap();
    assert!(looped.iter().all(|r| r.value.fields[0].0 == "error"));
}

#[test]
fn rows_name_what_each_answer_read_in_order() {
    let db = Db::default();
    db.set::<Num>(1, 3).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(6));
    let read = |name: &str| -> Vec<String> {
        let row = db.rows(name).unwrap().remove(0);
        (row.read.iter())
            .map(|(q, k)| format!("{q}({})", k.text()))
            .collect()
    };
    assert_eq!(read("twice"), ["total()"]);
    assert_eq!(read("total"), ["Num(debug=1)", "Num(debug=2)"]);
}
