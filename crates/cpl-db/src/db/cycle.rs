//! A settled cycle's keys, verified as one. Walking one key's reads meets the key again
//! inside them, so each read that leaves the cycle is an input of every key in it: an edit
//! none of those reads saw leaves each answer as it was, with no key computed again.
//!
//! The invariant: a key of a cycle is verified only with all of its cycle, once every read that
//! leaves the cycle is unchanged since its key was verified; nothing is verified on the way, so
//! nothing is undone. On any change, or a key no longer held as the cycle's, no key is verified
//! and each one read is computed again, the cycle settling anew from its bottom answers.

use super::*;

/// The keys of one settled cycle, in `Member::order`.
pub(super) struct Cycle(pub(super) Vec<Box<dyn Member>>);

impl Cycle {
    /// Whether `other` has the same keys: two threads may each settle one cycle, and then each
    /// key's answer is held as the cycle of whichever joined it last.
    fn is(&self, other: &Arc<Cycle>) -> bool {
        std::ptr::eq(self, &**other)
            || (self.0.len() == other.0.len()
                && (self.0.iter().zip(&other.0)).all(|(a, b)| a.is(b.as_any())))
    }
}

/// A key of a cycle, as its settled answer is held and verified with the cycle's.
pub(super) trait Settled: Send + Sync {
    /// Holds its settled answer as `cycle`'s.
    fn join(&self, db: &Db, cycle: &Arc<Cycle>);
    /// What its answer read and the revision it was verified in, while held as `cycle`'s.
    fn held(&self, db: &Db, cycle: &Arc<Cycle>) -> Option<(Arc<[Dep]>, u64)>;
    /// Adds its key to `keys`.
    fn bury(&self, keys: &mut dep::Dead);
    /// Verifies its answer at `rev`, while held as `cycle`'s, durable until
    /// [`Member::derive_durable`] finds otherwise.
    fn verify(&self, db: &Db, cycle: &Arc<Cycle>, rev: u64);
    /// It, for `is` to compare with another key.
    fn as_any(&self) -> &dyn Any;
    /// Whether `other` is the same key.
    fn is(&self, other: &dyn Any) -> bool;
}

impl<Q: Query> Settled for MemberOf<Q> {
    fn join(&self, db: &Db, cycle: &Arc<Cycle>) {
        if let Some(m) = held::<Q>(&mut db.lock(), &self.0) {
            m.cycle = Some(cycle.clone());
        }
    }
    fn held(&self, db: &Db, cycle: &Arc<Cycle>) -> Option<(Arc<[Dep]>, u64)> {
        let mut st = db.lock();
        let m = held::<Q>(&mut st, &self.0)?;
        let ours = m.cycle.as_ref().is_some_and(|c| c.is(cycle));
        (ours && m.provisional.is_none()).then(|| (m.deps.clone(), m.verified))
    }
    fn bury(&self, keys: &mut dep::Dead) {
        dep::bury(keys, TypeId::of::<Q>(), vec![self.0.clone()]);
    }
    fn verify(&self, db: &Db, cycle: &Arc<Cycle>, rev: u64) {
        if let Some(m) = held::<Q>(&mut db.lock(), &self.0) {
            if m.cycle.as_ref().is_some_and(|c| c.is(cycle)) {
                m.verified = rev;
                m.durable = true;
            }
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn is(&self, other: &dyn Any) -> bool {
        (other.downcast_ref::<Self>()).is_some_and(|o| o.0 == self.0)
    }
}

/// An answer as `fetch` holds it: its value, what it read, when verified and changed, and the
/// settled cycle it is a key of.
pub(super) type Held<Q> = (Answer<Q>, Arc<[Dep]>, u64, u64, Option<Arc<Cycle>>);

impl Db {
    /// `key`'s answer `held`, if it still answers at `rev`: nothing it read changed, or, for a
    /// key of a settled cycle, nothing the cycle read. Then the cycle's keys are verified and
    /// the answer is read again, since walking those reads may have answered it anew.
    pub(super) fn reused<Q: Query>(
        &self,
        key: &Q::Key,
        (value, deps, verified, changed, cycle): &Held<Q>,
        rev: u64,
    ) -> Option<(Answer<Q>, u64)> {
        if *verified == rev {
            return Some((value.clone(), *changed));
        }
        match cycle {
            Some(c) => self.cycle_fresh(c, rev).then(|| self.fetch::<Q>(key)),
            None => (self.still_fresh::<Q>(key, deps, *verified, rev))
                .then(|| (value.clone(), *changed)),
        }
    }

    /// Whether nothing the keys of `cycle` read outside it changed since each was verified;
    /// then each is verified at `rev`. A key no longer held as `cycle`'s, or `cycle` met again
    /// while those reads are walked, leaves its keys to be computed again.
    pub(super) fn cycle_fresh(&self, cycle: &Arc<Cycle>, rev: u64) -> bool {
        let mut inside = dep::Dead::default();
        let mut reads = Vec::new();
        for m in &cycle.0 {
            let Some(held) = m.held(self, cycle) else {
                return false;
            };
            m.bury(&mut inside);
            reads.push(held);
        }
        let t = TypeId::of::<Cycle>();
        let mut st = self.lock();
        let stack = st.stack();
        let again = (stack.active.iter())
            .any(|a| a.t == t && (a.key.downcast_ref::<Arc<Cycle>>()).is_some_and(|c| c.is(cycle)));
        if again {
            return false;
        }
        stack.frames.push(Vec::new());
        stack.active.push(Active::new(t, cycle.clone()));
        drop(st);
        let mut frame = Frame::on(self);
        let fresh = reads.iter().all(|(deps, verified)| {
            (deps.iter())
                .filter(|d| !d.dead(&inside))
                .all(|d| d.changed(self) <= *verified)
        });
        frame.done = true;
        if self.finish_verification(fresh).is_none() {
            return false;
        }
        cycle.0.iter().for_each(|m| m.verify(self, cycle, rev));
        // What the keys read outside it may have stopped being durable with no change of value.
        self.derive_durable(&cycle.0);
        true
    }
}
