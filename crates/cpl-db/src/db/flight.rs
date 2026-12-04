//! Queries in flight across threads: a thread that asks for a key another thread is computing
//! waits for that answer instead of computing its own, so each key is computed once and a
//! run's events are the same whatever the scheduling. A wait that would close a loop of
//! waiting threads is never entered.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Mutex;
use std::thread::ThreadId;

use super::{Db, State};

/// A key some thread is computing.
pub(super) struct Flight {
    t: TypeId,
    key: Box<dyn Any + Send>,
    owner: ThreadId,
}

/// Who waits on whom: what a thread may wait for without closing a loop.
#[derive(Default)]
pub(super) struct Waits {
    flying: Vec<Flight>,
    /// A thread waiting on another's key: the owner.
    on: HashMap<ThreadId, ThreadId>,
    /// A thread [`Db::each`] started: the thread that waits for it to finish.
    parent: HashMap<ThreadId, ThreadId>,
}

/// What a thread asking for a key another thread computes does.
pub(super) enum Ask {
    /// Nobody else computes it: compute it, now in flight.
    Compute,
    /// Wait for its owner, then read the answer.
    Wait(ThreadId),
    /// Its owner waits for this thread to finish: it is a cycle.
    Cycle,
    /// Waiting would close a loop through other threads: compute it alone.
    Alone,
}

impl Waits {
    fn owner<K: Eq + 'static>(&self, t: TypeId, key: &K) -> Option<ThreadId> {
        (self.flying.iter())
            .find(|f| f.t == t && f.key.downcast_ref::<K>() == Some(key))
            .map(|f| f.owner)
    }

    /// Whether `from` waits, through owners and started threads, for `to`.
    fn reaches(&self, from: ThreadId, to: ThreadId) -> bool {
        let mut todo = vec![from];
        let mut seen = Vec::new();
        while let Some(x) = todo.pop() {
            if x == to {
                return true;
            }
            if seen.contains(&x) {
                continue;
            }
            seen.push(x);
            todo.extend(self.on.get(&x));
            todo.extend(
                (self.parent.iter())
                    .filter(|(_, p)| **p == x)
                    .map(|(c, _)| *c),
            );
        }
        false
    }

    fn is_ancestor(&self, a: ThreadId, mut of: ThreadId) -> bool {
        while let Some(p) = self.parent.get(&of) {
            if *p == a {
                return true;
            }
            of = *p;
        }
        false
    }

    /// What `me` does about `key`; `Compute` puts it in flight.
    pub(super) fn ask<K: Eq + Clone + Send + 'static>(&mut self, t: TypeId, key: &K) -> Ask {
        let me = std::thread::current().id();
        match self.owner(t, key) {
            None => {
                self.flying.push(Flight {
                    t,
                    key: Box::new(key.clone()),
                    owner: me,
                });
                Ask::Compute
            }
            Some(o) if o == me || self.is_ancestor(o, me) => Ask::Cycle,
            Some(o) if self.reaches(o, me) => Ask::Alone,
            Some(o) => Ask::Wait(o),
        }
    }

    /// `key` is answered: whoever waits for it reads it now.
    pub(super) fn land<K: Eq + 'static>(&mut self, t: TypeId, key: &K) {
        let me = std::thread::current().id();
        (self.flying)
            .retain(|f| !(f.t == t && f.owner == me && f.key.downcast_ref::<K>() == Some(key)));
    }

    /// Lands every key `owner` holds in flight: it computes nothing now.
    pub(super) fn forget(&mut self, owner: ThreadId) {
        self.flying.retain(|f| f.owner != owner);
    }

    fn flying<K: Eq + 'static>(&self, t: TypeId, key: &K) -> bool {
        self.owner(t, key).is_some()
    }
}

/// Lands its key if its compute unwinds, so no waiter waits forever.
pub(super) struct Landing<'a, K: Eq + 'static> {
    pub(super) db: &'a Db,
    pub(super) t: TypeId,
    pub(super) key: &'a K,
    pub(super) done: bool,
}

impl<K: Eq + 'static> Drop for Landing<'_, K> {
    fn drop(&mut self) {
        if !self.done {
            self.db.lock().waits.land(self.t, self.key);
            self.db.landed.notify_all();
        }
    }
}

impl Db {
    /// Waits until `owner` lands `key`.
    pub(super) fn wait_for<K: Eq + 'static>(
        &self,
        mut st: std::sync::MutexGuard<'_, State>,
        owner: ThreadId,
        t: TypeId,
        key: &K,
    ) {
        let me = std::thread::current().id();
        st.waits.on.insert(me, owner);
        let mut st = (self.landed)
            .wait_while(st, |s| s.waits.flying(t, key))
            .unwrap_or_else(|e| e.into_inner());
        st.waits.on.remove(&me);
    }

    /// `f` of each of `items`, side by side on the driver's threads (`Db::spawning`): how a
    /// query computes independent keys in parallel. A started thread that asks for a key its
    /// starter is computing gets a cycle, never a deadlock. Without threads, or in a logging
    /// database, they run in item order on this thread: the same answers, and a log that reads
    /// the same in every run.
    pub fn each<T: Sync, R: Send>(&self, items: &[T], f: impl Fn(&Db, &T) -> R + Sync) -> Vec<R> {
        let Some(spawn) = self.spawn.as_ref().filter(|_| self.log.is_none()) else {
            return items.iter().map(|item| f(self, item)).collect();
        };
        let me = std::thread::current().id();
        let slots: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
        let f = &f;
        let jobs = (items.iter().zip(&slots))
            .map(|(item, slot)| {
                Box::new(move || {
                    let child = std::thread::current().id();
                    self.lock().waits.parent.insert(child, me);
                    let _started = Started(self, child);
                    let r = f(self, item);
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                }) as Box<dyn FnOnce() + Send + '_>
            })
            .collect();
        spawn.all(jobs);
        (slots.into_iter())
            .map(|s| s.into_inner().unwrap_or_else(|e| e.into_inner()))
            .map(|r| r.unwrap_or_else(|| unreachable!("Spawn::all runs every job")))
            .collect()
    }
}

/// Forgets a thread `each` started once its job ends, by return or unwinding.
struct Started<'a>(&'a Db, ThreadId);

impl Drop for Started<'_> {
    fn drop(&mut self) {
        self.0.lock().waits.parent.remove(&self.1);
    }
}

#[cfg(test)]
impl Waits {
    /// Whether no key is in flight and no thread waits or was started.
    pub(super) fn idle(&self) -> bool {
        self.flying.is_empty() && self.on.is_empty() && self.parent.is_empty()
    }
}

/// Runs jobs side by side and returns once all have finished, re-raising a job's panic: the
/// driver's threads, which a stage never starts itself.
pub trait Spawn: Send + Sync {
    fn all<'s>(&self, jobs: Vec<Box<dyn FnOnce() + Send + 's>>);
}
