//! Durable inputs and the answers that read only them, which are fresh with no walk.

use super::*;

/// Whether input `k` is above zero.
struct Pos;
impl Query for Pos {
    type Key = u32;
    type Value = bool;
    const NAME: &'static str = "pos";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<bool, DbError> {
        Ok(db.input::<Num>(k)?.unwrap_or(0) > 0)
    }
}
/// `Pos(1)`, read through a query.
struct Sign;
impl Query for Sign {
    type Key = ();
    type Value = bool;
    const NAME: &'static str = "sign";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, _: &()) -> Result<bool, DbError> {
        db.get::<Pos>(&1)
    }
}

/// Keys 0 and 1 read each other; 0 reads `Sign` too, so input 1 only through a query.
struct SignRing;
impl Query for SignRing {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "sign_ring";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let mut out = vec![*k];
        out.extend(db.get::<SignRing>(&(k ^ 1))?);
        if *k == 0 {
            out.push(100 + u32::from(db.get::<Sign>(&())?));
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &u32) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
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

/// An answer kept by a walk after a durable input it read became ordinary is no longer
/// durable: the next ordinary edit of that input walks it again and reruns it.
#[test]
fn an_answer_whose_reads_became_ordinary_is_walked_on_an_ordinary_edit() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    assert_eq!(db.get::<Sign>(&()), Ok(true));
    db.set::<Num>(1, 6).unwrap();
    assert_eq!(db.get::<Sign>(&()), Ok(true));
    db.set::<Num>(1, -1).unwrap();
    assert_eq!(db.get::<Sign>(&()), Ok(false));
}

/// A settled cycle kept by a walk after a durable input read under it became ordinary is no
/// longer durable: the next ordinary edit of that input settles it anew.
#[test]
fn a_cycle_whose_reads_became_ordinary_is_walked_on_an_ordinary_edit() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    let was = db.get::<SignRing>(&0);
    db.set::<Num>(1, 6).unwrap();
    assert_eq!(db.get::<SignRing>(&0), was);
    db.set::<Num>(1, -1).unwrap();
    let fresh = Db::default();
    fresh.set::<Num>(1, -1).unwrap();
    assert_ne!(fresh.get::<SignRing>(&0), was);
    assert_eq!(db.get::<SignRing>(&0), fresh.get::<SignRing>(&0));
}

/// Removing an ordinary input drops the answers above it and keeps the durable ones, which
/// read none: they answer as before with no walk.
#[test]
fn removing_an_ordinary_input_keeps_the_durable_answers() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    db.set::<Num>(3, 2).unwrap();
    assert_eq!(db.get::<Sign>(&()), Ok(true));
    assert_eq!(db.get::<Pos>(&3), Ok(true));
    let runs = db.computed();
    db.remove::<Num>(&3).unwrap();
    assert_eq!(db.get::<Pos>(&3), Ok(false));
    assert_eq!(db.get::<Sign>(&()), Ok(true));
    let now = db.computed();
    assert_eq!(now[Sign::NAME], runs[Sign::NAME]);
    assert_eq!(now[Pos::NAME], runs[Pos::NAME] + 1);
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

/// Setting a key no query read keeps every durable answer fresh with no walk; setting one a
/// query read as absent is a durable change.
#[test]
fn setting_a_key_no_query_read_is_no_durable_change() {
    let db = Db::default();
    db.set_durable::<Num>(1, 5).unwrap();
    assert_eq!(db.get::<Sign>(&()), Ok(true));
    let since = db.lock().durable_changed;
    db.set::<Num>(9, 1).unwrap();
    db.remove::<Num>(&9).unwrap();
    db.set::<Num>(9, 2).unwrap();
    assert_eq!(db.lock().durable_changed, since);
    assert_eq!(db.get::<Pos>(&7), Ok(false));
    db.set::<Num>(7, 1).unwrap();
    assert!(db.lock().durable_changed > since);
    assert_eq!(db.get::<Pos>(&7), Ok(true));
}
