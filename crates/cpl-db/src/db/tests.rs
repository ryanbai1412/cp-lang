use super::*;
use cpl_base::log::Topic;

struct Num;
impl Input for Num {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "Num";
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

/// Keys 0 and 1 read each other; 0 reads input 5 too, 1 reads no input.
struct Ring;
impl Query for Ring {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "ring";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let mut out = vec![*k];
        out.extend(db.get::<Ring>(&(k ^ 1))?);
        if *k == 0 {
            out.extend(db.input::<Num>(&5)?.map(|n| n as u32));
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

/// Removing an input drops the answers that read it, and the answers that read those, and
/// keeps the rest: a database open for long holds only the answers of what it still has.
#[test]
fn a_removed_inputs_answers_are_dropped() {
    let db = Db::default();
    db.set::<Num>(1, 5).unwrap();
    db.set::<Num>(2, 7).unwrap();
    db.set::<Num>(3, 1).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(24));
    db.remove::<Num>(&3).unwrap();
    assert_eq!(db.keys().get(Twice::NAME), Some(&1));
    db.remove::<Num>(&2).unwrap();
    assert_eq!(db.keys().get(Total::NAME), Some(&0));
    assert_eq!(db.keys().get(Twice::NAME), Some(&0));
    assert_eq!(db.get::<Twice>(&()), Ok(10));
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

/// An answer that read only durable inputs is reused while they hold, whatever else is set,
/// and recomputed when one of them changes.
#[test]
fn a_durable_answer_reruns_when_a_durable_input_it_read_changes() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    db.set_durable::<Num>(2, 7).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(24));
    db.set::<Num>(3, 1).unwrap();
    db.set::<Num>(3, 4).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(24));
    assert_eq!(db.computed().get(Total::NAME), Some(&1));
    db.set_durable::<Num>(1, 6).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(26));
    assert_eq!(db.computed().get(Total::NAME), Some(&2));
}

/// An answer that read a durable input and an ordinary one is not durable: it walks what it
/// read, so it reruns when the ordinary input changes and not when an unread one does.
#[test]
fn a_mixed_answer_still_walks_what_it_read() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    db.set::<Num>(2, 7).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(24));
    db.set::<Num>(2, 8).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(26));
    db.set::<Num>(3, 1).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(26));
    assert_eq!(db.computed().get(Total::NAME), Some(&2));
}

/// A key read as absent counts as durable, so setting it, even as an ordinary input, is a
/// durable change: the durable answer that read it reruns.
#[test]
fn setting_a_key_a_durable_answer_read_as_absent_reruns_it() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    db.set::<Num>(3, 1).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(10));
    assert_eq!(db.computed().get(Total::NAME), Some(&1));
    db.set::<Num>(2, 7).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(24));
    db.set::<Num>(2, 8).unwrap();
    assert_eq!(db.get::<Twice>(&()), Ok(26));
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

/// Computes both keys of `Ring` on threads `each` starts, when the database has them, then
/// reads them in order, as the driver does, so they are its reads.
struct Rings;
impl Query for Rings {
    type Key = ();
    type Value = Vec<Vec<u32>>;
    const NAME: &'static str = "rings";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Vec<Vec<u32>>, DbError> {
        let keys = [0u32, 1, 0, 1];
        db.each(&keys, |db, k| drop(db.get::<Ring>(k)));
        keys.iter().map(|k| db.get::<Ring>(k)).collect()
    }
}

/// Threads asking for the keys of one cycle together each read its settled answer: a key
/// stays in flight until its cycle settles, so no thread reads, or seals, one still moving.
#[test]
fn threads_asking_for_a_cycle_together_read_its_settled_answer() {
    for _ in 0..1000 {
        let db = Db::default().spawning(Arc::new(Threads));
        db.set::<Num>(5, 7).unwrap();
        assert_eq!(db.get::<Rings>(&()), Ok(vec![vec![0, 1, 7]; 4]));
    }
}

/// A settled cycle is verified as one: an edit no key of it read computes none of them again,
/// and an edit only one key read settles the cycle anew at every key, whichever is asked first.
#[test]
fn a_settled_cycle_is_verified_without_computing_it_again() {
    for first in [0, 1] {
        let db = Db::default();
        db.set::<Num>(5, 7).unwrap();
        let both = |db: &Db| [db.get::<Ring>(&first), db.get::<Ring>(&(first ^ 1))];
        assert_eq!(both(&db), [Ok(vec![0, 1, 7]), Ok(vec![0, 1, 7])]);
        let runs = db.computed()[Ring::NAME];
        db.set::<Num>(6, 1).unwrap();
        assert_eq!(both(&db), [Ok(vec![0, 1, 7]), Ok(vec![0, 1, 7])]);
        assert_eq!(db.computed()[Ring::NAME], runs, "asked {first} first");
        db.set::<Num>(5, 9).unwrap();
        assert_eq!(both(&db), [Ok(vec![0, 1, 9]), Ok(vec![0, 1, 9])]);
        assert!(db.computed()[Ring::NAME] > runs);
    }
}

/// A settled cycle that read only durable inputs is durable: an ordinary edit reuses it with
/// no walk, a durable edit it never read walks its reads and keeps it, and a durable edit it
/// read settles it anew, durable again.
#[test]
fn a_durable_settled_cycle_is_reused_and_walked_as_one() {
    let db = Db::default();
    db.set_durable::<Num>(5, 7).unwrap();
    let both = |db: &Db| [db.get::<Ring>(&0), db.get::<Ring>(&1)];
    let ring = |db: &Db| db.computed()[Ring::NAME];
    assert_eq!(both(&db), [Ok(vec![0, 1, 7]), Ok(vec![0, 1, 7])]);
    let runs = ring(&db);
    db.set::<Num>(6, 1).unwrap();
    assert_eq!(both(&db), [Ok(vec![0, 1, 7]), Ok(vec![0, 1, 7])]);
    assert_eq!(ring(&db), runs, "an ordinary edit");
    db.set_durable::<Num>(8, 1).unwrap();
    assert_eq!(both(&db), [Ok(vec![0, 1, 7]), Ok(vec![0, 1, 7])]);
    assert_eq!(ring(&db), runs, "a durable edit it never read");
    db.set_durable::<Num>(5, 9).unwrap();
    assert_eq!(both(&db), [Ok(vec![0, 1, 9]), Ok(vec![0, 1, 9])]);
    let runs = ring(&db);
    db.set::<Num>(6, 2).unwrap();
    assert_eq!(both(&db), [Ok(vec![0, 1, 9]), Ok(vec![0, 1, 9])]);
    assert_eq!(
        ring(&db),
        runs,
        "an ordinary edit after the cycle settled anew"
    );
}

/// One edit sequence verifies a settled cycle the same on one thread and on many: the same
/// answers, and no key computed again for an edit the cycle never read.
#[test]
fn a_settled_cycle_is_verified_alike_on_one_thread_and_many() {
    let run = |db: Db| {
        let mut seen = Vec::new();
        for (k, v) in [(5, 7), (6, 1), (6, 2), (5, 9), (6, 3)] {
            db.set::<Num>(k, v).unwrap();
            let before = db.computed().get(Ring::NAME).copied().unwrap_or(0);
            let got = db.get::<Rings>(&());
            let after = db.computed()[Ring::NAME];
            seen.push((got, (k == 6).then_some(after - before)));
        }
        seen
    };
    let alone = run(Db::default());
    assert!(alone.iter().all(|(_, n)| n.is_none_or(|n| n == 0)));
    for _ in 0..200 {
        assert_eq!(run(Db::default().spawning(Arc::new(Threads))), alone);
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
    use cpl_base::log::{Event, Level, Sink, Topic};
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
        ("n=7".into(), "n=14".into())
    );
    assert!(db.get::<Loop>(&0).is_err());
    let looped = db.rows("loop").unwrap();
    assert!(looped.iter().all(|r| r.value.fields[0].0 == "error"));
}

#[test]
fn answers_give_each_held_answer_typed_in_key_order() {
    let db = Db::default();
    db.set::<Num>(1, 3).unwrap();
    assert!(db.answers::<Twice>().is_empty());
    assert_eq!(db.get::<Twice>(&()), Ok(6));
    assert_eq!(db.answers::<Twice>()[0].2, Ok(6));
    assert!(db.get::<Loop>(&1).is_err());
    let looped = db.answers::<Loop>();
    let keys: Vec<String> = looped.iter().map(|(_, k, _)| k.text()).collect();
    assert_eq!(keys, ["n=0", "n=1"]);
    assert!(looped.iter().all(|(_, _, v)| v.is_err()));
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
    assert_eq!(read("total"), ["Num(n=1)", "Num(n=2)"]);
}

/// Keys of `Slow` whose compute has started.
static SLOW_IN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Reads input 1, then checks in until a write cancels it: a long query.
struct Slow;
impl Query for Slow {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "slow";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<i64, DbError> {
        let n = db.input::<Num>(&1)?.unwrap_or(0);
        SLOW_IN.lock().unwrap().push(*k);
        loop {
            db.checkpoint();
            std::thread::yield_now();
            if n < 0 {
                return Ok(n);
            }
        }
    }
}

/// Key 0 asks `Slow` for keys 10 and 11 on started threads; any other key asks `Slow` for it.
struct OverSlow;
impl Query for OverSlow {
    type Key = u32;
    type Value = i64;
    const NAME: &'static str = "over_slow";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<i64, DbError> {
        match k {
            0 => Ok(db
                .each(&[10u32, 11], |db, k| db.get::<Slow>(k).unwrap_or(0))
                .iter()
                .sum()),
            k => db.get::<Slow>(k),
        }
    }
}

/// Asks `db` for `OverSlow(key)` under a lease while a write waits for it: what it unwound
/// with must be `Cancelled`.
fn cancelled(db: &Db, key: u32, slow: &[u32]) {
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            let _lease = db.lease();
            let got =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| db.get::<OverSlow>(&key)));
            got.map_err(|p| p.downcast::<Cancelled>().is_ok())
        });
        while !slow.iter().all(|k| SLOW_IN.lock().unwrap().contains(k)) {
            std::thread::yield_now();
        }
        db.write(|db| db.set::<Num>(1, 5).unwrap());
        assert_eq!(reader.join().unwrap(), Err(true), "unwound with Cancelled");
    });
    let st = db.lock();
    assert!(
        st.threads.is_empty() && st.waits.idle(),
        "no frame or flight left"
    );
    assert_eq!(st.readers, 0);
}

/// A write cancels the query a lease is computing, waits for it, and keeps no memo of it
/// (check db.cancel-no-memo, db.unwind-stack).
#[test]
fn a_write_cancels_a_leased_query_and_keeps_no_memo() {
    let db = Db::default();
    cancelled(&db, 1, &[1]);
    assert_eq!(db.keys().get("slow").copied().unwrap_or(0), 0);
    assert_eq!(db.keys().get("over_slow").copied().unwrap_or(0), 0);
    assert_eq!(db.get::<Total>(&()), Ok(5), "the write landed");
}

/// Started threads unwind with their starter, and each leaves nothing behind.
#[test]
fn a_write_cancels_started_threads_too() {
    let db = Db::default().spawning(Arc::new(Raising));
    cancelled(&db, 0, &[10, 11]);
    assert_eq!(db.keys().get("slow").copied().unwrap_or(0), 0);
}

/// Panics when computed: what a compiler bug does.
struct Boom;
impl Query for Boom {
    type Key = ();
    type Value = i64;
    const NAME: &'static str = "boom";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<i64, DbError> {
        let n = db.get::<Total>(&())?;
        assert!(n < 0, "boom");
        Ok(n)
    }
}
struct OverBoom;
impl Query for OverBoom {
    type Key = ();
    type Value = i64;
    const NAME: &'static str = "over_boom";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<i64, DbError> {
        db.get::<Boom>(&())
    }
}

/// A panicking compute leaves no frame or flight, and no memo of what it was computing.
#[test]
fn a_panicking_query_leaves_no_frame_or_memo() {
    let db = Db::default();
    let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| db.get::<OverBoom>(&())));
    assert!(got.is_err());
    let st = db.lock();
    assert!(st.threads.is_empty() && st.waits.idle());
    drop(st);
    assert_eq!(db.keys().get("boom").copied().unwrap_or(0), 0);
    assert_eq!(db.keys().get("total"), Some(&1), "what it read is kept");
}

/// The driver's threads as `Spawn::all` asks: a job's panic is raised again with its payload.
struct Raising;
impl Spawn for Raising {
    fn all<'s>(&self, jobs: Vec<Box<dyn FnOnce() + Send + 's>>) {
        let raised = Mutex::new(None);
        std::thread::scope(|s| {
            for job in jobs {
                let raised = &raised;
                s.spawn(move || {
                    if let Err(p) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)) {
                        raised.lock().unwrap().get_or_insert(p);
                    }
                });
            }
        });
        if let Some(p) = raised.into_inner().unwrap() {
            std::panic::resume_unwind(p);
        }
    }
}

mod preload;
mod settling;

/// Reads `Pong`, which reads it back only once `Num(7)` is positive.
struct Ping;
impl Query for Ping {
    type Key = ();
    type Value = Vec<u32>;
    const NAME: &'static str = "ping";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Vec<u32>, DbError> {
        let mut out = vec![0];
        out.extend(db.get::<Pong>(&())?);
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &()) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}
struct Pong;
impl Query for Pong {
    type Key = ();
    type Value = Vec<u32>;
    const NAME: &'static str = "pong";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<Vec<u32>, DbError> {
        let mut out = vec![1];
        if db.input::<Num>(&7)?.is_some_and(|n| n > 0) {
            out.extend(db.get::<Ping>(&())?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &()) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}

/// A cycle first met while a held answer's reads are checked settles, and leaves no key in
/// flight that a later read of it would take for itself.
#[test]
fn a_cycle_met_while_checking_a_held_answer_settles() {
    let db = Db::default();
    db.set::<Num>(7, 0).unwrap();
    assert_eq!(db.get::<Ping>(&()), Ok(vec![0, 1]));
    db.set::<Num>(7, 1).unwrap();
    let fresh = Db::default();
    fresh.set::<Num>(7, 1).unwrap();
    assert_eq!(db.get::<Ping>(&()), fresh.get::<Ping>(&()));
    assert_eq!(db.get::<Pong>(&()), fresh.get::<Pong>(&()));
    let st = db.lock();
    let idle = |s: &Stack| s.active.is_empty() && s.frames.is_empty() && s.settling == 0;
    assert!(st.threads.values().all(idle), "no frame left");
    assert!(st.waits.idle(), "no flight left");
}

/// A value kept by its content's hash reads back by it, as its type, in a fork too.
#[test]
fn an_interned_value_reads_back_by_its_hash_in_every_fork() {
    let db = Db::default();
    db.intern(7, String::from("ask"));
    db.intern(7, String::from("again"));
    assert_eq!(db.interned::<String>(7).as_deref(), Some("ask"));
    assert_eq!(db.interned::<u32>(7), None);
    assert_eq!(db.interned::<String>(8), None);
    assert_eq!(db.fork().interned::<String>(7).as_deref(), Some("ask"));
}
