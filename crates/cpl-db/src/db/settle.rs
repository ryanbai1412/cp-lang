//! How a finished cycle settles: its keys are computed again from each other's answers until
//! none changes, on the thread whose query began the cycle, which alone writes and seals them.

use super::*;

/// A key of a cycle, settled once the cycle's first key finishes.
pub(super) trait Member: cycle::Settled {
    /// Its place among a cycle's keys: its query's name, then a hash of its key alone, so the
    /// least key is the same in every run and every demand order.
    fn order(&self) -> (&'static str, u64);
    fn fixpoint(&self) -> bool;
    /// Answers its key the cycle error.
    fn fall_back(&self, db: &Db);
    /// Recomputes its key from the others' answers; whether the answer changed, and the keys
    /// first computed meanwhile that read an unsettled answer, which join the cycle.
    fn again(&self, db: &Db) -> (bool, Vec<Box<dyn Member>>);
    /// Settles its answer, durable until [`Member::derive_durable`] finds otherwise, if this
    /// thread holds it unsettled; whether it did.
    fn seal(&self, db: &Db) -> bool;
    /// Lands its key, settled, for the threads waiting on it.
    fn land(&self, st: &mut State);
    /// Says its cycle begins at depth `head` now, where the query holding it moved it.
    fn rehead(&self, st: &mut State, head: usize);
    /// Derives its answer's durability from what it read, as `store` does; whether it changed.
    fn derive_durable(&self, db: &Db) -> bool;
}

impl Db {
    /// Derives the durability of a cycle's keys. They read each other, so it is a fixpoint:
    /// from all durable, a key that read a non-durable answer or input outside the cycle
    /// makes every reader of it not.
    pub(super) fn derive_durable(&self, members: &[Box<dyn Member>]) {
        while (members.iter()).fold(false, |changed, m| m.derive_durable(self) | changed) {}
    }

    /// Answers a finished cycle's keys the same whichever was asked first: a key of a query
    /// with a `bottom` answer is recomputed from the others until none changes, and any other
    /// key is the cycle error. A cycle that reads a key under it meanwhile is not settled
    /// here: its keys and the least depth read are returned, to settle with that key's.
    pub(super) fn settle(
        &self,
        mut members: Vec<Box<dyn Member>>,
    ) -> Option<(usize, Vec<Box<dyn Member>>)> {
        members.sort_by_cached_key(|m| m.order());
        members.dedup_by_key(|m| m.order());
        {
            let mut st = self.lock();
            let stack = st.stack();
            stack.settling += 1;
            let depth = stack.active.len();
            stack.settles.push((depth, None));
        }
        let _settling = Settling(self);
        for m in members.iter().filter(|m| !m.fixpoint()) {
            m.fall_back(self);
        }
        loop {
            let (mut changed, mut joined) = (false, Vec::new());
            for m in members.iter().filter(|m| m.fixpoint()) {
                let (c, j) = m.again(self);
                changed |= c;
                joined.extend(j);
                let under = self.lock().stack().settles.last().and_then(|s| s.1);
                if let Some(d) = under {
                    self.lock().stack().settles.pop();
                    members.extend(joined);
                    return Some((d, members));
                }
            }
            let had = members.len();
            members.extend(joined);
            members.sort_by_cached_key(|m| m.order());
            members.dedup_by_key(|m| m.order());
            for m in members.iter().filter(|m| !m.fixpoint()) {
                m.fall_back(self);
            }
            if !changed && members.len() == had {
                break;
            }
        }
        self.lock().stack().settles.pop();
        // A key another thread answered meanwhile is that thread's, settled or settling.
        members.retain(|m| m.seal(self));
        self.derive_durable(&members);
        let cycle = Arc::new(cycle::Cycle(members));
        cycle.0.iter().for_each(|m| m.join(self, &cycle));
        let mut st = self.lock();
        cycle.0.iter().for_each(|m| m.land(&mut st));
        self.landed.notify_all();
        let stack = st.stack();
        stack.settling -= 1;
        if stack.active.is_empty() && stack.frames.is_empty() && stack.settling == 0 {
            st.threads.remove(&std::thread::current().id());
        }
        None
    }

    /// Sets `key`'s answer while its cycle settles on this thread; whether it changed.
    fn put<Q: Query>(&self, key: &Q::Key, value: Answer<Q>, deps: Option<Vec<Dep>>) -> bool {
        let mut st = self.lock();
        let rev = st.revision;
        let me = std::thread::current().id();
        let Some(m) =
            held::<Q>(&mut st, key).filter(|m| m.provisional.is_some_and(|(o, _)| o == me))
        else {
            return false;
        };
        let changed = m.value != value;
        if changed {
            m.value = value;
            m.changed = rev;
        }
        if let Some(deps) = deps {
            m.deps = deps.into();
            m.durable = false;
        }
        changed
    }
}

impl<Q: Query> Member for MemberOf<Q> {
    fn order(&self) -> (&'static str, u64) {
        let mut h = cpl_base::ids::StableHasher::new(0);
        self.0.hash(&mut h);
        (Q::NAME, std::hash::Hasher::finish(&h))
    }
    fn fixpoint(&self) -> bool {
        Q::bottom(&self.0).is_some()
    }
    fn fall_back(&self, db: &Db) {
        db.put::<Q>(&self.0, Err(cycle_error::<Q>(&self.0)), None);
    }
    fn again(&self, db: &Db) -> (bool, Vec<Box<dyn Member>>) {
        {
            let mut st = db.lock();
            st.stack().frames.push(Vec::new());
            st.stack()
                .active
                .push(Active::new(TypeId::of::<Q>(), self.0.clone()));
            *st.computed.entry(Q::NAME).or_default() += 1;
        }
        let mut frame = Frame { db, done: false };
        let value = {
            let _scope = computing::<Q>(db, &self.0);
            Q::compute(&Computing(db, std::marker::PhantomData), &self.0)
        };
        frame.done = true;
        let (deps, active, _) = {
            let mut st = db.lock();
            st.pop()
        };
        let changed = db.put::<Q>(&self.0, faulted(value, active.as_ref()), Some(deps));
        (changed, active.map(|a| a.members).unwrap_or_default())
    }
    fn land(&self, st: &mut State) {
        st.waits.land(TypeId::of::<Q>(), &self.0);
    }
    fn rehead(&self, st: &mut State, head: usize) {
        let me = std::thread::current().id();
        let m = held::<Q>(st, &self.0).filter(|m| m.provisional.is_some_and(|(o, _)| o == me));
        if let Some(m) = m {
            m.provisional = Some((me, head));
        }
    }
    fn seal(&self, db: &Db) -> bool {
        let me = std::thread::current().id();
        let mut st = db.lock();
        let Some(m) =
            held::<Q>(&mut st, &self.0).filter(|m| m.provisional.is_some_and(|(o, _)| o == me))
        else {
            return false;
        };
        m.provisional = None;
        m.durable = true;
        true
    }
    fn derive_durable(&self, db: &Db) -> bool {
        let mut st = db.lock();
        let Some(deps) = held::<Q>(&mut st, &self.0).map(|m| m.deps.clone()) else {
            return false;
        };
        let durable = st.all_durable(&deps);
        let Some(m) = held::<Q>(&mut st, &self.0) else {
            return false;
        };
        let changed = m.durable != durable;
        m.durable = durable;
        changed
    }
}

/// `key`'s answer as `st` holds it.
pub(super) fn held<'a, Q: Query>(
    st: &'a mut State,
    key: &Q::Key,
) -> Option<&'a mut Memo<Answer<Q>>> {
    Db::table::<Q::Key, Answer<Q>>(st, TypeId::of::<Q>())
        .ok()?
        .get_mut(key)
}
