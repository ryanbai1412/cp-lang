//! Inputs: setting, removing and reading them. A durable input (`Db::set_durable`) changes
//! seldom, so an answer that read only durable inputs is reused with no walk of what it read
//! until one of them changes (db.md 2b).
use std::any::TypeId;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use super::{dep, Db, DbError, Dep, Input, InputMarker, Memo, RemovedMarker};

impl Db {
    /// Sets input `key`. A value equal to the one held changes nothing.
    pub fn set<I: Input>(&self, key: I::Key, value: I::Value) -> Result<(), DbError> {
        self.set_as::<I>(key, value, false)
    }

    /// Sets input `key` as durable, one that seldom changes, such as std's text: an answer that
    /// read only durable inputs is reused with no walk of what it read until one of them
    /// changes, so an edit to a program costs no check of std's answers.
    pub fn set_durable<I: Input>(&self, key: I::Key, value: I::Value) -> Result<(), DbError> {
        self.set_as::<I>(key, value, true)
    }

    fn set_as<I: Input>(&self, key: I::Key, value: I::Value, durable: bool) -> Result<(), DbError> {
        let mut st = self.lock();
        let t = TypeId::of::<InputMarker<I>>();
        let rev = st.revision + 1;
        let table = Self::table::<I::Key, I::Value>(&mut st, t)?;
        let held = table.get(&key);
        if held.is_some_and(|m| m.value == value && m.durable == durable) {
            return Ok(());
        }
        // An absent read is durable, so setting a key a query read as absent changes a durable
        // input.
        let was_durable = held.map(|m| m.durable);
        let touches_durable =
            durable || was_durable.unwrap_or_else(|| st.read_absent.contains(&(t, key_hash(&key))));
        let table = Self::table::<I::Key, I::Value>(&mut st, t)?;
        let memo = Memo {
            value,
            deps: Arc::new([]),
            verified: rev,
            changed: rev,
            durable,
            provisional: None,
            cycle: None,
        };
        table.insert(key, memo);
        st.revision = rev;
        if touches_durable {
            st.durable_changed = rev;
        }
        Ok(())
    }

    /// Removes input `key`: a query that read it reads it as absent. Every answer that read it,
    /// and every answer that read one of those, is dropped: a removed file's answers would
    /// otherwise be held for as long as the database (decisions.md 798).
    pub fn remove<I: Input>(&self, key: &I::Key) -> Result<(), DbError> {
        let mut st = self.lock();
        let t = TypeId::of::<InputMarker<I>>();
        if let Some(was) = Self::table::<I::Key, I::Value>(&mut st, t)?.remove(key) {
            st.revision += 1;
            let rev = st.revision;
            if was.durable {
                st.durable_changed = rev;
            }
            let gone = TypeId::of::<RemovedMarker<I>>();
            let memo = Memo {
                value: (),
                deps: Arc::new([]),
                verified: rev,
                changed: rev,
                durable: false,
                provisional: None,
                cycle: None,
            };
            Self::table::<I::Key, ()>(&mut st, gone)?.insert(key.clone(), memo);
            let mut dead = dep::Dead::new();
            dep::bury(&mut dead, t, vec![key.clone()]);
            let since = st.durable_changed;
            while (st.memos.iter_mut())
                .fold(false, |any, (t, m)| m.sweep(*t, &mut dead, since) | any)
            {}
        }
        Ok(())
    }

    /// Input `key`'s value, read by the query being computed. An absent key last changed when
    /// it was removed, or never if it never held a value.
    pub fn input<I: Input>(&self, key: &I::Key) -> Result<Option<I::Value>, DbError> {
        let t = TypeId::of::<InputMarker<I>>();
        let mut st = self.lock();
        let value =
            (Self::table::<I::Key, I::Value>(&mut st, t)?.get(key)).map(|m| m.value.clone());
        let dep: Dep = Arc::new(dep::InputRead::<I>(key.clone()));
        if let Some(f) = st.frame() {
            f.push(dep);
            if value.is_none() {
                st.read_absent.insert((t, key_hash(key)));
            }
        }
        Ok(value)
    }
}

/// `key`'s hash, the same in every database and run.
fn key_hash<K: Hash>(key: &K) -> u64 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}
