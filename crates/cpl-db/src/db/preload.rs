//! Answers computed once and held as verified memos (plan/next/design/std-artifact.md §6):
//! [`Db::export`] gives a query's durable answers and every input they read, and [`Db::preload`]
//! holds them in a database whose inputs still read the same, as if it had computed them.

use super::dep::{self, InputKey, Walk};
use super::{rows, Answer, Db, DbError, Dep, Input, Memo, Query};
use cpl_base::show::{NoNames, Shown};
use std::any::{Any, TypeId};
use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::fmt;
use std::sync::Arc;

/// A set of input reads, each once, ordered by input name and then key: what a query's exported
/// answers read, and what their preloaded memos depend on.
#[derive(Clone, Default)]
pub struct Reads(Vec<Arc<dyn InputKey>>);

impl Reads {
    pub fn new() -> Reads {
        Reads::default()
    }

    /// This set with input `I`'s `key` read: how a stored set is rebuilt.
    pub fn input<I: Input>(mut self, key: I::Key) -> Reads {
        let read: Arc<dyn InputKey> = Arc::new(dep::InputRead::<I>(key));
        if let Err(at) = self.0.binary_search_by(|r| dep::order(&**r, &*read)) {
            self.0.insert(at, read);
        }
        self
    }

    /// Each read's input name (`Input::NAME`) and key, in order.
    pub fn inputs(&self) -> impl Iterator<Item = (&'static str, &dyn Any)> {
        self.0.iter().map(|r| (r.name(), r.key()))
    }

    fn sorted(mut reads: Vec<Arc<dyn InputKey>>) -> Reads {
        reads.sort_by(|a, b| dep::order(&**a, &**b));
        reads.dedup_by(|a, b| dep::order(&**a, &**b) == Ordering::Equal);
        Reads(reads)
    }

    /// Fails if two inputs read share a name, which would leave the order to the build.
    fn named_once(&self) -> Result<(), DbError> {
        match (self.0.windows(2))
            .find(|w| w[0].name() == w[1].name() && w[0].input() != w[1].input())
        {
            Some(w) => Err(DbError::InputName { name: w[0].name() }),
            None => Ok(()),
        }
    }
}

impl PartialEq for Reads {
    fn eq(&self, other: &Reads) -> bool {
        self.0.len() == other.0.len()
            && (self.0.iter().zip(&other.0)).all(|(a, b)| dep::order(&**a, &**b) == Ordering::Equal)
    }
}

impl Eq for Reads {}

impl fmt::Debug for Reads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|r| {
                let (input, key) = r.named(&NoNames);
                format!("{input}({})", key.text())
            }))
            .finish()
    }
}

/// What [`Db::export`] gives: answers of `Q` and what they read.
pub type Exported<Q> = (Vec<(<Q as Query>::Key, <Q as Query>::Value)>, Reads);

/// Why [`Db::preload`] held nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It ran outside [`Db::write`], where readers could see the memos arrive.
    OutsideWrite,
    /// An input read is absent.
    Absent { input: &'static str, key: String },
    /// An input read changed after the witnessed revision.
    Changed { input: &'static str, key: String },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::OutsideWrite => write!(f, "outside a write"),
            Refusal::Absent { input, key } => write!(f, "input {input}({key}) is absent"),
            Refusal::Changed { input, key } => write!(f, "input {input}({key}) changed"),
        }
    }
}

impl Db {
    /// The revision the inputs are at: the witness [`Db::preload`] checks reads against.
    pub fn revision(&self) -> u64 {
        self.lock().revision
    }

    /// The answers of `Q` at `keys`, in their order, with every input they read through any
    /// query; computes nothing. Each key must hold a settled `Ok` answer that read only durable
    /// inputs and is verified since the last durable edit: the exporter demanded every key
    /// first, so any other answer is a bug, refused naming the key. A failed answer gives its
    /// own error.
    pub fn export<Q: Query>(
        &self,
        keys: impl IntoIterator<Item = Q::Key>,
    ) -> Result<Exported<Q>, DbError> {
        let mut st = self.lock();
        let since = st.durable_changed;
        let mut answers = Vec::new();
        let mut todo: Vec<Dep> = Vec::new();
        let table = Self::table::<Q::Key, Answer<Q>>(&mut st, TypeId::of::<Q>())?;
        for key in keys {
            let refused = |e: fn(&'static str, String) -> DbError| {
                Err(e(Q::NAME, Shown::of(&key, &NoNames).text()))
            };
            let value = match table.get(&key) {
                None => refused(|query, key| DbError::NotHeld { query, key }),
                Some(m) if m.provisional.is_some() => {
                    refused(|query, key| DbError::Unsettled { query, key })
                }
                Some(m) if !m.durable => refused(|query, key| DbError::NotDurable { query, key }),
                Some(m) if m.verified < since => {
                    refused(|query, key| DbError::Stale { query, key })
                }
                Some(m) => {
                    todo.extend(m.deps.iter().cloned());
                    m.value.clone()
                }
            }?;
            answers.push((key, value));
        }
        let mut seen = dep::Dead::new();
        let mut reads = Vec::new();
        while let Some(d) = todo.pop() {
            match d.walk(&mut st, &mut seen) {
                None => {}
                Some(Walk::Input(read)) => reads.push(read),
                Some(Walk::Reads(deps)) => todo.extend(deps.iter().cloned()),
                Some(Walk::Unsettled(e)) => return Err(e),
            }
        }
        drop(st);
        let reads = Reads::sorted(reads);
        reads.named_once()?;
        Ok((answers, reads))
    }

    /// Inside [`Db::write`], holds each answer as a settled memo of `Q` verified and changed now,
    /// depending on `reads` and durable as they are, unless a memo of its key is held already;
    /// counts what it held. Holds nothing if a read input is absent or changed after revision
    /// `at`. Like a computed answer it shows in `rows`, but not in `computed`.
    pub fn preload<Q: Query>(
        &self,
        at: u64,
        answers: Vec<(Q::Key, Q::Value)>,
        reads: &Reads,
    ) -> Result<usize, DbError> {
        let mut st = self.lock();
        if !st.writing || st.readers > 0 {
            return Err(DbError::Refused(Refusal::OutsideWrite));
        }
        reads.named_once()?;
        for read in &reads.0 {
            let changed = read.held(&mut st);
            if changed.is_some_and(|c| c <= at) {
                continue;
            }
            let (input, key) = read.named(&NoNames);
            let key = key.text();
            return Err(DbError::Refused(match changed {
                None => Refusal::Absent { input, key },
                Some(_) => Refusal::Changed { input, key },
            }));
        }
        let deps: Arc<[Dep]> = reads.0.iter().cloned().map(|r| -> Dep { r }).collect();
        let durable = st.all_durable(&deps);
        let now = st.revision;
        let t = TypeId::of::<Q>();
        let table = Self::table::<Q::Key, Answer<Q>>(&mut st, t)?;
        let mut held = 0;
        for (key, value) in answers {
            if let Entry::Vacant(slot) = table.entry(key) {
                slot.insert(Memo {
                    value: Ok(value),
                    deps: deps.clone(),
                    verified: now,
                    changed: now,
                    durable,
                    provisional: None,
                    cycle: None,
                });
                held += 1;
            }
        }
        st.names.insert(t, Q::NAME);
        st.rows.insert(t, rows::rows_of::<Q>);
        Ok(held)
    }
}
