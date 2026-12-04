//! What an answer read: each read says when it last changed, so an answer is reused only while
//! nothing it read has, and names itself, so `cpl-dev query --deps` lists it (signals.md 4.4).
use super::{Answer, Db, Input, InputMarker, Query, RemovedMarker, State};
use cpl_base::show::{Names, Shown};
use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

pub(super) trait Read: Send + Sync {
    /// The revision it last changed in; `u64::MAX` when it can no longer be read.
    fn changed(&self, db: &Db) -> u64;
    /// The query or input read, and its key as shown.
    fn named(&self, names: &dyn Names) -> (&'static str, Shown);
    /// Whether what it read is in `dead`.
    fn dead(&self, dead: &Dead) -> bool;
    /// Whether what it read is durable (`Db::set_durable`), from the answers `st` holds.
    fn durable(&self, st: &mut State) -> bool;
}

/// Keys whose answers are dropped, by query or input type: a `HashSet` of that type's keys.
pub(super) type Dead = HashMap<TypeId, Box<dyn Any + Send>>;

/// Adds `keys` of type `t` to `dead`; whether there were any.
pub(super) fn bury<K: Eq + Hash + Send + 'static>(
    dead: &mut Dead,
    t: TypeId,
    keys: Vec<K>,
) -> bool {
    if keys.is_empty() {
        return false;
    }
    let set = dead
        .entry(t)
        .or_insert_with(|| Box::new(HashSet::<K>::new()));
    if let Some(set) = set.downcast_mut::<HashSet<K>>() {
        set.extend(keys);
    }
    true
}

fn holds<K: Eq + Hash + 'static>(dead: &Dead, t: TypeId, key: &K) -> bool {
    (dead.get(&t).and_then(|s| s.downcast_ref::<HashSet<K>>())).is_some_and(|s| s.contains(key))
}

pub(super) type Dep = Arc<dyn Read>;

pub(super) struct QueryRead<Q: Query>(pub Q::Key);

impl<Q: Query> Read for QueryRead<Q> {
    fn changed(&self, db: &Db) -> u64 {
        db.fetch::<Q>(&self.0).1
    }
    fn named(&self, names: &dyn Names) -> (&'static str, Shown) {
        (Q::NAME, Shown::of(&self.0, names))
    }
    fn dead(&self, dead: &Dead) -> bool {
        holds(dead, TypeId::of::<Q>(), &self.0)
    }
    fn durable(&self, st: &mut State) -> bool {
        (Db::table::<Q::Key, Answer<Q>>(st, TypeId::of::<Q>()).ok())
            .and_then(|t| t.get(&self.0))
            .is_some_and(|m| m.durable && m.provisional.is_none())
    }
}

/// An input read: an absent key last changed when it was removed, or never if it never held
/// a value.
pub(super) struct InputRead<I: Input>(pub I::Key);

impl<I: Input> Read for InputRead<I> {
    fn changed(&self, db: &Db) -> u64 {
        let k = &self.0;
        let mut st = db.lock();
        match Db::table::<I::Key, I::Value>(&mut st, TypeId::of::<InputMarker<I>>()) {
            Ok(t) if t.contains_key(k) => t.get(k).map_or(u64::MAX, |m| m.changed),
            Ok(_) => match Db::table::<I::Key, ()>(&mut st, TypeId::of::<RemovedMarker<I>>()) {
                Ok(gone) => gone.get(k).map_or(0, |m| m.changed),
                Err(_) => u64::MAX,
            },
            Err(_) => u64::MAX,
        }
    }
    fn named(&self, names: &dyn Names) -> (&'static str, Shown) {
        let name = std::any::type_name::<I>();
        (
            name.rsplit("::").next().unwrap_or(name),
            Shown::of(&self.0, names),
        )
    }
    fn dead(&self, dead: &Dead) -> bool {
        holds(dead, TypeId::of::<InputMarker<I>>(), &self.0)
    }
    /// An absent key is durable: setting it marks a durable change (`Db::set_as`).
    fn durable(&self, st: &mut State) -> bool {
        match Db::table::<I::Key, I::Value>(st, TypeId::of::<InputMarker<I>>()) {
            Ok(t) => t.get(&self.0).is_none_or(|m| m.durable),
            Err(_) => false,
        }
    }
}
