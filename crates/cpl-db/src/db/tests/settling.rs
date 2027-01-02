//! Cycles of queries with a `bottom` answer that meet other keys while they settle.

use super::*;

/// 0 reads 1, which reads itself and 2. An edit makes 2 read 0 while the
/// old cycle at 1 is being verified, so all three keys now settle together.
struct Closing;
impl Query for Closing {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "closing";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let mut out = vec![*k];
        match k {
            0 => out.extend(db.get::<Closing>(&1)?),
            1 => {
                out.extend(db.get::<Closing>(&1)?);
                out.extend(db.get::<Closing>(&2)?);
            }
            _ if db.input::<Num>(&0)?.is_some() => out.extend(db.get::<Closing>(&0)?),
            _ => {}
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
fn a_cycle_growing_during_verification_settles_every_key() {
    for first in 0..3 {
        let db = Db::default();
        assert_eq!(db.get::<Closing>(&0), Ok(vec![0, 1, 2]));
        db.set::<Num>(0, 1).unwrap();
        for k in [first, 0, 1, 2] {
            assert_eq!(
                db.get::<Closing>(&k),
                Ok(vec![0, 1, 2]),
                "first {first}, key {k}"
            );
        }
        assert!(db.lock().waits.idle());
    }
}

/// Key 0 reads 1, and 3 once its own answer holds 2; 1 reads 0 and holds 4 once 0 holds 3;
/// 3 reads 0. Asking 0 or 1 first, 3 is first read while the cycle of 0 and 1 settles.
struct Late;
impl Query for Late {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "late";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let mut out = vec![*k];
        match k {
            0 => {
                out.extend(db.get::<Late>(&1)?);
                if db.get::<Late>(&0)?.contains(&2) {
                    out.extend(db.get::<Late>(&3)?);
                }
            }
            1 => {
                let zero = db.get::<Late>(&0)?;
                out.extend(if zero.contains(&3) {
                    vec![2, 4]
                } else {
                    vec![2]
                });
                out.extend(zero);
            }
            _ => out.extend(db.get::<Late>(&0)?),
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &u32) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}

/// A key first read while a cycle settles, reading an answer of it, joins the cycle: it is
/// computed again as the cycle grows, not kept with what the cycle held when it was read.
#[test]
fn a_key_first_read_while_a_cycle_settles_settles_with_it() {
    for first in [0, 1, 3] {
        let db = Db::default();
        db.get::<Late>(&first).unwrap();
        let all = [0, 1, 3].map(|k| db.get::<Late>(&k));
        let full = Ok(vec![0, 1, 2, 3, 4]);
        assert_eq!(
            all,
            [full.clone(), full.clone(), full],
            "asked {first} first"
        );
    }
}

/// 10 and 11 read each other; once 10 holds 11 it reads 20, and 20 and 21 read each other
/// and 10; 11 holds 99 once 10 holds 21. Asked 10 or 11 first, the cycle of 20 and 21 is met
/// while the first one settles, reading an answer of it still growing.
struct Nest;
impl Query for Nest {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "nest";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let mut out = vec![*k];
        match k {
            10 => {
                out.extend(db.get::<Nest>(&11)?);
                if db.get::<Nest>(&10)?.contains(&11) {
                    out.extend(db.get::<Nest>(&20)?);
                }
            }
            11 => {
                let ten = db.get::<Nest>(&10)?;
                if ten.contains(&21) {
                    out.push(99);
                }
                out.extend(ten);
            }
            20 => {
                out.extend(db.get::<Nest>(&21)?);
                out.extend(db.get::<Nest>(&10)?);
            }
            _ => out.extend(db.get::<Nest>(&20)?),
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &u32) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}

/// A cycle met while another settles, reading an answer of the settling one, settles with
/// it: it is not sealed with what that answer held when it was read.
#[test]
fn a_cycle_met_while_another_settles_settles_with_it() {
    for first in [10, 11, 20, 21] {
        let db = Db::default();
        db.get::<Nest>(&first).unwrap();
        let all = [10, 11, 20, 21].map(|k| db.get::<Nest>(&k));
        let full = Ok(vec![10, 11, 20, 21, 99]);
        assert_eq!(all, [(); 4].map(|_| full.clone()), "asked {first} first");
    }
}

/// 0 reads 1; 1 reads 2 then 5; 2 reads 3 then 1; 3 reads 2; 5 reads 3. Asked 0 first, 3's
/// cycle begins at 2 when 3 is answered, then at 1 once 2 reads 1, and 5 reads 3 after.
struct Moved;
impl Query for Moved {
    type Key = u32;
    type Value = Vec<u32>;
    const NAME: &'static str = "moved";
    const STAGE: Topic = Topic::Query;
    fn compute(db: &Computing<Self>, k: &u32) -> Result<Vec<u32>, DbError> {
        let reads: &[u32] = match k {
            0 => &[1],
            1 => &[2, 5],
            2 => &[3, 1],
            3 => &[2],
            _ => &[3],
        };
        let mut out = vec![*k];
        for r in reads {
            out.extend(db.get::<Moved>(r)?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn bottom(_: &u32) -> Option<Vec<u32>> {
        Some(Vec::new())
    }
}

/// A key that reads an answer of a cycle after the cycle grew to begin under where it began
/// when that answer was made joins it, and settles with it.
#[test]
fn a_key_reading_a_cycle_that_grew_under_it_settles_with_it() {
    for first in [0, 1, 2, 3, 5] {
        let db = Db::default();
        db.get::<Moved>(&first).unwrap();
        let all = [1, 2, 3, 5].map(|k| db.get::<Moved>(&k));
        let full = Ok(vec![1, 2, 3, 5]);
        assert_eq!(all, [(); 4].map(|_| full.clone()), "asked {first} first");
    }
}
