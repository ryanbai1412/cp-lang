//! Every settled answer a query holds, as an agent reads it (`cpl-next query`, signals.md 4.4).
//! Showing reads only held answers, so it computes and records nothing.
use super::{Answer, Db, DbNames, Memo, Query};
use cpl_next_base::log::Val;
use cpl_next_base::show::{Names, Shown};
use std::any::Any;
use std::collections::HashMap;

/// One held answer: its key and its value, as shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: Shown,
    pub value: Shown,
}

/// A table's answers, copied under the state lock and shown once it is released, since naming
/// an item reads the database again.
type Copied = Box<dyn FnOnce(&dyn Names) -> Vec<Row>>;

/// How a query's table is copied out; recorded with its name when it first computes.
pub(super) type Rows = fn(&mut dyn Any) -> Copied;

pub(super) fn rows_of<Q: Query>(t: &mut dyn Any) -> Copied {
    let held: Vec<(Q::Key, Answer<Q>)> = (t.downcast_mut::<HashMap<Q::Key, Memo<Answer<Q>>>>())
        .map(|m| {
            (m.iter())
                .filter(|(_, m)| m.provisional.is_none())
                .map(|(k, m)| (k.clone(), m.value.clone()))
                .collect()
        })
        .unwrap_or_default();
    Box::new(move |n| {
        (held.iter())
            .map(|(k, v)| Row {
                key: Shown::of(k, n),
                value: value::<Q>(v, n),
            })
            .collect()
    })
}

fn value<Q: Query>(v: &Answer<Q>, n: &dyn Names) -> Shown {
    let mut out = Shown::default();
    match v {
        Ok(v) => Q::show_value(v, n, &mut out),
        Err(e) => out.field("error", Val::Text(e.to_string())),
    }
    out
}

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
}
