//! What an answer read: each read says when it last changed, so an answer is reused only while
//! nothing it read has, and names itself, so `cpl-dev query --deps` lists it (signals.md 4.4).
use super::{Answer, Db, DbError, Input, InputMarker, Query, RemovedMarker, State};
use cpl_base::show::{Names, NoNames, Shown};
use std::any::{Any, TypeId};
use std::cmp::Ordering;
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
    /// What [`Db::export`] finds behind it, from the answers `st` holds; `None` once `seen`
    /// holds it, which it then does.
    fn walk(&self, st: &mut State, seen: &mut Dead) -> Option<Walk>;
}

/// What a read leads [`Db::export`] to.
pub(super) enum Walk {
    /// An input read, which joins the read set.
    Input(Arc<dyn InputKey>),
    /// A query read: the reads its settled answer made.
    Reads(Arc<[Dep]>),
    /// A query read with no settled answer held.
    Unsettled(DbError),
}

/// An input read as a [`super::Reads`] holds it: named and ordered without hashing.
pub(super) trait InputKey: Read {
    /// `Input::NAME`.
    fn name(&self) -> &'static str;
    fn input(&self) -> TypeId;
    fn key(&self) -> &dyn Any;
    /// Orders it after a read of the same input by key.
    fn cmp_key(&self, other: &dyn Any) -> Ordering;
    /// The revision its value last changed in, from the inputs `st` holds; `None` while absent.
    fn held(&self, st: &mut State) -> Option<u64>;
}

/// A read set's order: by input name, then key. Inputs sharing a name are ordered by type,
/// which varies by build, so a read set holding two is refused (`DbError::InputName`).
pub(super) fn order(a: &dyn InputKey, b: &dyn InputKey) -> Ordering {
    (a.name().cmp(b.name()))
        .then_with(|| a.input().cmp(&b.input()))
        .then_with(|| a.cmp_key(b.key()))
}

/// Adds `key` of type `t` to `seen`; whether it was new.
fn first<K: Eq + Hash + Clone + Send + 'static>(seen: &mut Dead, t: TypeId, key: &K) -> bool {
    let set = seen
        .entry(t)
        .or_insert_with(|| Box::new(HashSet::<K>::new()));
    set.downcast_mut::<HashSet<K>>()
        .is_some_and(|set| set.insert(key.clone()))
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
    fn walk(&self, st: &mut State, seen: &mut Dead) -> Option<Walk> {
        let t = TypeId::of::<Q>();
        if !first(seen, t, &self.0) {
            return None;
        }
        let settled = (Db::table::<Q::Key, Answer<Q>>(st, t).ok())
            .and_then(|t| t.get(&self.0))
            .filter(|m| m.provisional.is_none())
            .map(|m| m.deps.clone());
        Some(settled.map_or_else(
            || {
                Walk::Unsettled(DbError::Unsettled {
                    query: Q::NAME,
                    key: Shown::of(&self.0, &NoNames).text(),
                })
            },
            Walk::Reads,
        ))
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
        (I::NAME, Shown::of(&self.0, names))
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
    fn walk(&self, _: &mut State, seen: &mut Dead) -> Option<Walk> {
        first(seen, TypeId::of::<InputMarker<I>>(), &self.0)
            .then(|| Walk::Input(Arc::new(InputRead::<I>(self.0.clone()))))
    }
}

impl<I: Input> InputKey for InputRead<I> {
    fn name(&self) -> &'static str {
        I::NAME
    }
    fn input(&self) -> TypeId {
        TypeId::of::<I>()
    }
    fn key(&self) -> &dyn Any {
        &self.0
    }
    fn cmp_key(&self, other: &dyn Any) -> Ordering {
        other
            .downcast_ref::<I::Key>()
            .map_or(Ordering::Equal, |k| self.0.cmp(k))
    }
    fn held(&self, st: &mut State) -> Option<u64> {
        (Db::table::<I::Key, I::Value>(st, TypeId::of::<InputMarker<I>>()).ok())
            .and_then(|t| t.get(&self.0))
            .map(|m| m.changed)
    }
}
