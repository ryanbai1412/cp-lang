//! Every settled answer a query holds, as an agent reads it (`cpl-dev query`, signals.md 4.4).
//! Showing reads only held answers, so it computes and records nothing.
use super::{Answer, Db, DbError, DbNames, Dep, Memo, Query};
use cpl_base::log::Val;
use cpl_base::show::{Names, Show, Shown};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

/// One held answer: its key, its value, and each query or input it read in order, as shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: Shown,
    pub value: Shown,
    pub read: Vec<(&'static str, Shown)>,
}

/// A table's answers, copied under the state lock and shown once it is released, since naming
/// an item reads the database again.
type Copied = Box<dyn FnOnce(&dyn Names) -> Vec<Row>>;

/// How a query's table is copied out; recorded with its name when it first computes.
pub(super) type Rows = fn(&mut dyn Any) -> Copied;

pub(super) fn rows_of<Q: Query>(t: &mut dyn Any) -> Copied {
    type Held<Q> = (<Q as Query>::Key, Answer<Q>, Arc<[Dep]>);
    let held: Vec<Held<Q>> = (t.downcast_mut::<HashMap<Q::Key, Memo<Answer<Q>>>>())
        .map(|m| {
            (m.iter())
                .filter(|(_, m)| m.provisional.is_none())
                .map(|(k, m)| (k.clone(), m.value.clone(), m.deps.clone()))
                .collect()
        })
        .unwrap_or_default();
    Box::new(move |n| {
        (held.iter())
            .map(|(k, v, deps)| Row {
                key: Shown::of(k, n),
                value: value::<Q>(v, n),
                read: deps.iter().map(|d| d.named(n)).collect(),
            })
            .collect()
    })
}

fn value<Q: Query>(v: &Answer<Q>, n: &dyn Names) -> Shown {
    let mut out = Shown::default();
    match v {
        Ok(v) => v.show(n, &mut out),
        Err(e) => out.field("error", Val::Text(e.to_string())),
    }
    out
}

/// An answer `Db::answers` gives: its key, the key's text and the answer.
pub type Held<Q> = (
    <Q as Query>::Key,
    Shown,
    Result<<Q as Query>::Value, DbError>,
);

impl Db {
    /// Every query that has computed an answer, by name.
    pub fn queries(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self.lock().names.values().copied().collect();
        names.sort_unstable();
        names
    }

    /// Every settled answer query `name` holds, by key text; `None` for a query that has
    /// computed none.
    pub fn rows(&self, name: &str) -> Option<Vec<Row>> {
        let copied = {
            let mut st = self.lock();
            let t = *st.names.iter().find(|(_, n)| **n == name)?.0;
            let rows = *st.rows.get(&t)?;
            rows(st.memos.get_mut(&t)?.as_any_mut())
        };
        let mut rows = copied(&DbNames(self));
        rows.sort_by_cached_key(|r| r.key.text());
        Some(rows)
    }

    /// Every settled answer query `Q` holds, typed, with its key and the key's text, by that
    /// text: for a tool that compares answers across builds (`cargo xtask same-ir --stage
    /// generic`); an agent reads `rows`.
    pub fn answers<Q: Query>(&self) -> Vec<Held<Q>> {
        let held: Vec<(Q::Key, Answer<Q>)> = {
            let mut st = self.lock();
            (st.memos.get_mut(&TypeId::of::<Q>()))
                .and_then(|t| {
                    t.as_any_mut()
                        .downcast_mut::<HashMap<Q::Key, Memo<Answer<Q>>>>()
                })
                .map(|m| {
                    (m.iter())
                        .filter(|(_, m)| m.provisional.is_none())
                        .map(|(k, m)| (k.clone(), m.value.clone()))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut out: Vec<_> = (held.into_iter())
            .map(|(k, v)| (Shown::of(&k, &DbNames(self)), k, v))
            .map(|(shown, k, v)| (k, shown, v))
            .collect();
        out.sort_by_cached_key(|(_, k, _)| k.text());
        out
    }
}
