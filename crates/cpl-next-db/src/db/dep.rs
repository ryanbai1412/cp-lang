//! What an answer read: each read says when it last changed, so an answer is reused only while
//! nothing it read has, and names itself, so `cpl-next query --deps` lists it (signals.md 4.4).
use super::{Db, Input, InputMarker, Query, RemovedMarker};
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Shown};
use std::any::TypeId;
use std::sync::Arc;

pub(super) trait Read: Send + Sync {
    /// The revision it last changed in; `u64::MAX` when it can no longer be read.
    fn changed(&self, db: &Db) -> u64;
    /// The query or input read, and its key as shown.
    fn named(&self, names: &dyn Names) -> (&'static str, Shown);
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
    fn named(&self, _names: &dyn Names) -> (&'static str, Shown) {
        let name = std::any::type_name::<I>();
        let mut key = Shown::default();
        key.field("debug", Val::Text(format!("{:?}", self.0)));
        (name.rsplit("::").next().unwrap_or(name), key)
    }
}
