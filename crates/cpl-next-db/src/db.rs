//! The query database (handbook/design/next/incremental.md, "The rule" and "Early cutoff"): the
//! snapshot sets inputs, and each query is a pure fn of the inputs and queries it reads. An
//! answer is kept with what it read and recomputed only when one of those changed since it was
//! last verified; a recomputed answer equal to the old one changes nothing downstream.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

/// Why the database could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbError {
    /// A query met its own key while computing it, and its answer may not depend on itself.
    Cycle { query: &'static str, key: String },
    /// A table held answers of another type than its query's.
    Table { of: &'static str },
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::Cycle { query, key } => write!(f, "query {query}({key}) reads its own answer"),
            DbError::Table { of } => write!(f, "the table of {of} holds another type"),
        }
    }
}

/// A query: a pure fn from a key to an answer, computed through `Db::get` alone.
pub trait Query: 'static {
    type Key: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static;
    type Value: Clone + Eq + Send + Sync + 'static;
    /// The name a count of recomputations reports.
    const NAME: &'static str;
    fn compute(db: &Db, key: &Self::Key) -> Result<Self::Value, DbError>;
    /// The least answer a cycle of this query's keys grows from, for a query whose answer may
    /// depend on itself. A cycle is every key between a key's two entries, and every key that
    /// read one of theirs before the cycle settled: whichever key was asked first, the same
    /// keys. They are recomputed, from this answer and then from each other's last answers,
    /// until none changes, so the result is the least fixpoint whatever the order; only for
    /// answers that only grow from it. `None`, the default, for every other query: a cycle
    /// through it is an error at each of its keys.
    fn bottom(_key: &Self::Key) -> Option<Self::Value> {
        None
    }
}

/// An input: a key the snapshot sets, read like a query.
pub trait Input: 'static {
    type Key: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static;
    type Value: Clone + Eq + Send + Sync + 'static;
}

/// The revision a read answer last changed in; `u64::MAX` when it can no longer be read.
type Dep = Arc<dyn Fn(&Db) -> u64 + Send + Sync>;

#[derive(Clone)]
struct Memo<V> {
    value: V,
    deps: Vec<Dep>,
    verified: u64,
    changed: u64,
    /// Set while the cycle it is in settles: the thread settling it and the depth of the
    /// cycle's first key on that thread's stack.
    provisional: Option<(ThreadId, usize)>,
}

#[derive(Default)]
struct State {
    revision: u64,
    /// By query or input type: `HashMap<Key, Memo<Value>>`.
    memos: HashMap<TypeId, Box<dyn Table>>,
    /// Per thread, the queries it is computing: threads that share one database each compute
    /// their own, so one thread's reads never land in another's frame.
    threads: HashMap<ThreadId, Stack>,
    computed: HashMap<&'static str, usize>,
    /// Each computed query's name, by type.
    names: HashMap<TypeId, &'static str>,
}

/// The queries one thread is computing, innermost last.
/// One query's or input's memo table, type-erased; `fork` copies it for `Db::fork`.
trait Table: Any + Send {
    fn fork(&self) -> Box<dyn Table>;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn len(&self) -> usize;
}

impl<K: Clone + Send + 'static, V: Clone + Send + 'static> Table for HashMap<K, Memo<V>> {
    fn fork(&self) -> Box<dyn Table> {
        Box::new(self.clone())
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn len(&self) -> usize {
        HashMap::len(self)
    }
}

#[derive(Default)]
struct Stack {
    /// What each has read so far.
    frames: Vec<Vec<Dep>>,
    active: Vec<Active>,
    /// Above zero while a cycle's answers are settled: a key met again then answers what it
    /// has so far, and joins no cycle.
    settling: usize,
}

/// A query being computed.
struct Active {
    t: TypeId,
    key: Box<dyn Any + Send>,
    /// The depth of the first key of a cycle this one is in; `usize::MAX` when in none.
    head: usize,
    /// The keys of its cycle that finished above it, settled when its head finishes.
    members: Vec<Box<dyn Member>>,
    /// The first error an answer it read held: its own answer then, whatever its compute
    /// made of the read.
    fault: Option<DbError>,
}

impl Active {
    fn new<K: Any + Send>(t: TypeId, key: K) -> Active {
        Active {
            t,
            key: Box::new(key),
            head: usize::MAX,
            members: Vec::new(),
            fault: None,
        }
    }
}

impl Stack {
    /// Puts every query from depth `d` up in the cycle that starts at `d`.
    fn mark(&mut self, d: usize) {
        self.active[d..]
            .iter_mut()
            .for_each(|a| a.head = a.head.min(d));
    }
}

/// A key of a cycle, settled once the cycle's first key finishes.
trait Member: Send {
    /// Its place among a cycle's keys: its query's name, then a hash of its key alone, so the
    /// least key is the same in every run and every demand order.
    fn order(&self) -> (&'static str, u64);
    fn fixpoint(&self) -> bool;
    /// Answers its key the cycle error.
    fn fall_back(&self, db: &Db);
    /// Recomputes its key from the others' answers; whether the answer changed.
    fn again(&self, db: &Db) -> bool;
    fn seal(&self, db: &Db);
}

struct MemberOf<Q: Query>(Q::Key);

fn cycle_error<Q: Query>(key: &Q::Key) -> DbError {
    DbError::Cycle {
        query: Q::NAME,
        key: format!("{key:?}"),
    }
}

impl State {
    fn stack(&mut self) -> &mut Stack {
        self.threads.entry(std::thread::current().id()).or_default()
    }
    /// The frame of the query this thread is computing, if any.
    fn frame(&mut self) -> Option<&mut Vec<Dep>> {
        let me = std::thread::current().id();
        self.threads.get_mut(&me)?.frames.last_mut()
    }
    /// Ends this thread's innermost query, forgetting the thread once it computes none: what
    /// it read, the query, and its depth.
    fn pop(&mut self) -> (Vec<Dep>, Option<Active>, usize) {
        let me = std::thread::current().id();
        let Some(stack) = self.threads.get_mut(&me) else {
            return (Vec::new(), None, 0);
        };
        let active = stack.active.pop();
        let depth = stack.active.len();
        let deps = stack.frames.pop().unwrap_or_default();
        if stack.active.is_empty() && stack.frames.is_empty() && stack.settling == 0 {
            self.threads.remove(&me);
        }
        (deps, active, depth)
    }
    /// Fails the query being computed on this thread with `e`, an error an answer it read held.
    fn fault(&mut self, e: &DbError) {
        let me = std::thread::current().id();
        if let Some(a) = self.threads.get_mut(&me).and_then(|s| s.active.last_mut()) {
            a.fault.get_or_insert_with(|| e.clone());
        }
    }
}

/// A compute's answer, failed by the first error an answer it read held.
fn faulted<V>(value: Result<V, DbError>, active: Option<&Active>) -> Result<V, DbError> {
    match active.and_then(|a| a.fault.clone()) {
        Some(e) if value.is_ok() => Err(e),
        _ => value,
    }
}

#[derive(Default)]
pub struct Db {
    state: Mutex<State>,
}

struct InputMarker<I>(std::marker::PhantomData<I>);
/// The revision each removed input key was removed in.
struct RemovedMarker<I>(std::marker::PhantomData<I>);

type Answer<Q> = Result<<Q as Query>::Value, DbError>;

impl Db {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn table<K: Clone + Eq + Hash + Send + 'static, V: Clone + Send + 'static>(
        st: &mut State,
        t: TypeId,
    ) -> Result<&mut HashMap<K, Memo<V>>, DbError> {
        (st.memos.entry(t))
            .or_insert_with(|| Box::new(HashMap::<K, Memo<V>>::new()))
            .as_any_mut()
            .downcast_mut()
            .ok_or(DbError::Table {
                of: std::any::type_name::<V>(),
            })
    }

    /// An independent database holding every input and answer this one holds now: what a
    /// warm std is shared by (a test process, a conformance worker, an editor session).
    /// Asked while a query runs, it forks what is settled and drops the rest.
    pub fn fork(&self) -> Db {
        let st = self.lock();
        let memos = (st.memos.iter()).map(|(t, m)| (*t, m.fork())).collect();
        let state = State {
            revision: st.revision,
            memos,
            threads: HashMap::new(),
            computed: st.computed.clone(),
            names: st.names.clone(),
        };
        Db {
            state: Mutex::new(state),
        }
    }

    /// Sets input `key`. A value equal to the one held changes nothing.
    pub fn set<I: Input>(&self, key: I::Key, value: I::Value) -> Result<(), DbError> {
        let mut st = self.lock();
        let t = TypeId::of::<InputMarker<I>>();
        let rev = st.revision + 1;
        let table = Self::table::<I::Key, I::Value>(&mut st, t)?;
        if table.get(&key).is_some_and(|m| m.value == value) {
            return Ok(());
        }
        let memo = Memo {
            value,
            deps: Vec::new(),
            verified: rev,
            changed: rev,
            provisional: None,
        };
        table.insert(key, memo);
        st.revision = rev;
        Ok(())
    }

    /// Removes input `key`: a query that read it reads it as absent.
    pub fn remove<I: Input>(&self, key: &I::Key) -> Result<(), DbError> {
        let mut st = self.lock();
        let t = TypeId::of::<InputMarker<I>>();
        if Self::table::<I::Key, I::Value>(&mut st, t)?
            .remove(key)
            .is_some()
        {
            st.revision += 1;
            let rev = st.revision;
            let gone = TypeId::of::<RemovedMarker<I>>();
            let memo = Memo {
                value: (),
                deps: Vec::new(),
                verified: rev,
                changed: rev,
                provisional: None,
            };
            Self::table::<I::Key, ()>(&mut st, gone)?.insert(key.clone(), memo);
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
        let k = key.clone();
        let dep: Dep = Arc::new(move |db: &Db| {
            let mut st = db.lock();
            match Self::table::<I::Key, I::Value>(&mut st, TypeId::of::<InputMarker<I>>()) {
                Ok(t) if t.contains_key(&k) => t.get(&k).map_or(u64::MAX, |m| m.changed),
                Ok(_) => match Self::table::<I::Key, ()>(&mut st, TypeId::of::<RemovedMarker<I>>())
                {
                    Ok(gone) => gone.get(&k).map_or(0, |m| m.changed),
                    Err(_) => u64::MAX,
                },
                Err(_) => u64::MAX,
            }
        });
        if let Some(f) = st.frame() {
            f.push(dep);
        }
        Ok(value)
    }

    /// Query `Q`'s answer for `key`, recomputed only if something it read changed.
    pub fn get<Q: Query>(&self, key: &Q::Key) -> Answer<Q> {
        let value = self.read_cycle::<Q>(key);
        if let Err(e) = &value {
            self.lock().fault(e);
        }
        value
    }

    /// `key`'s answer, as `get` gives it, for a reader that says a cycle through `Q` itself: a
    /// cycle error it reads leaves the reader's own answer as its compute makes it.
    pub fn read_cycle<Q: Query>(&self, key: &Q::Key) -> Answer<Q> {
        let (value, _) = self.fetch::<Q>(key);
        let k = key.clone();
        let dep: Dep = Arc::new(move |db: &Db| db.fetch::<Q>(&k).1);
        if let Some(f) = self.lock().frame() {
            f.push(dep);
        }
        value
    }

    /// How many times each query was computed, by name.
    pub fn computed(&self) -> HashMap<&'static str, usize> {
        self.lock().computed.clone()
    }

    /// How many keys each query holds answers for, by name. Unlike `computed` it does not
    /// vary with thread order, which decides how many rounds a cycle takes to settle.
    pub fn keys(&self) -> HashMap<&'static str, usize> {
        let st = self.lock();
        (st.memos.iter())
            .filter_map(|(t, m)| Some((*st.names.get(t)?, m.len())))
            .collect()
    }

    /// The answer and the revision it last changed in.
    fn fetch<Q: Query>(&self, key: &Q::Key) -> (Answer<Q>, u64) {
        let t = TypeId::of::<Q>();
        let me = std::thread::current().id();
        let (rev, held) = {
            let mut st = self.lock();
            let stack = st.stack();
            let again = stack
                .active
                .iter()
                .position(|a| a.t == t && a.key.downcast_ref::<Q::Key>() == Some(key));
            if let Some(d) = again {
                if stack.settling == 0 {
                    stack.mark(d);
                }
                let Some(first) = Q::bottom(key) else {
                    drop(st);
                    return (Err(cycle_error::<Q>(key)), u64::MAX);
                };
                let so_far = (Self::table::<Q::Key, Answer<Q>>(&mut st, t).ok())
                    .and_then(|table| table.get(key))
                    .filter(|m| m.provisional.is_some())
                    .map(|m| m.value.clone());
                return (so_far.unwrap_or(Ok(first)), u64::MAX);
            }
            let rev = st.revision;
            let held = match Self::table::<Q::Key, Answer<Q>>(&mut st, t) {
                Ok(table) => (table.get(key)).map(|m| {
                    (
                        m.value.clone(),
                        m.deps.clone(),
                        m.verified,
                        m.changed,
                        m.provisional,
                    )
                }),
                Err(e) => return (Err(e), u64::MAX),
            };
            match held {
                // An answer of a cycle still settling: on its thread, the reader joins the
                // cycle; another thread computes its own.
                Some((value, _, _, changed, Some((owner, head)))) if owner == me => {
                    let stack = st.stack();
                    if stack.settling == 0 && head < stack.active.len() {
                        stack.mark(head);
                    }
                    return (value, changed);
                }
                Some((.., Some(_))) => (rev, None),
                Some((value, deps, verified, changed, None)) => {
                    (rev, Some((value, deps, verified, changed)))
                }
                None => (rev, None),
            }
        };
        if let Some((value, deps, verified, changed)) = &held {
            if *verified == rev {
                return (value.clone(), *changed);
            }
            let mut st = self.lock();
            st.stack().frames.push(Vec::new());
            st.stack().active.push(Active::new(t, key.clone()));
            drop(st);
            let fresh = deps.iter().all(|d| d(self) <= *verified);
            self.lock().pop();
            if fresh {
                let mut st = self.lock();
                if let Ok(Some(m)) =
                    Self::table::<Q::Key, Answer<Q>>(&mut st, t).map(|t| t.get_mut(key))
                {
                    m.verified = rev;
                }
                return (value.clone(), *changed);
            }
        }
        {
            let mut st = self.lock();
            st.stack().frames.push(Vec::new());
            st.stack().active.push(Active::new(t, key.clone()));
            *st.computed.entry(Q::NAME).or_default() += 1;
            st.names.insert(t, Q::NAME);
        }
        let value = Q::compute(self, key);
        let mut st = self.lock();
        let (deps, active, depth) = st.pop();
        let value = faulted(value, active.as_ref());
        let changed = match &held {
            Some((old, _, _, changed)) if *old == value => *changed,
            _ => rev,
        };
        let head = active.as_ref().map_or(usize::MAX, |a| a.head);
        let memo = Memo {
            value: value.clone(),
            deps,
            verified: rev,
            changed,
            provisional: (head <= depth).then_some((me, head)),
        };
        if let Err(e) =
            Self::table::<Q::Key, Answer<Q>>(&mut st, t).map(|t| t.insert(key.clone(), memo))
        {
            return (Err(e), u64::MAX);
        }
        let Some(active) = active.filter(|_| head <= depth) else {
            return (value, changed);
        };
        let mut members = active.members;
        members.push(Box::new(MemberOf::<Q>(key.clone())));
        if head < depth {
            // Its cycle began below it: the query under it settles it.
            if let Some(under) = st.stack().active.last_mut() {
                under.head = under.head.min(head);
                under.members.extend(members);
            }
            return (value, changed);
        }
        drop(st);
        self.settle(members);
        let mut st = self.lock();
        match Self::table::<Q::Key, Answer<Q>>(&mut st, t)
            .map(|t| t.get(key).map(|m| (m.value.clone(), m.changed)))
        {
            Ok(Some(settled)) => settled,
            Ok(None) => (value, changed),
            Err(e) => (Err(e), u64::MAX),
        }
    }

    /// Answers a finished cycle's keys the same whichever was asked first: a key of a query
    /// with a `bottom` answer is recomputed from the others until none changes, and any other
    /// key is the cycle error.
    fn settle(&self, mut members: Vec<Box<dyn Member>>) {
        members.sort_by_cached_key(|m| m.order());
        members.dedup_by_key(|m| m.order());
        self.lock().stack().settling += 1;
        for m in members.iter().filter(|m| !m.fixpoint()) {
            m.fall_back(self);
        }
        while (members.iter().filter(|m| m.fixpoint()))
            .fold(false, |changed, m| m.again(self) | changed)
        {}
        members.iter().for_each(|m| m.seal(self));
        let mut st = self.lock();
        let stack = st.stack();
        stack.settling -= 1;
        if stack.active.is_empty() && stack.frames.is_empty() && stack.settling == 0 {
            st.threads.remove(&std::thread::current().id());
        }
    }

    /// Sets `key`'s answer while its cycle settles; whether it changed.
    fn put<Q: Query>(&self, key: &Q::Key, value: Answer<Q>, deps: Option<Vec<Dep>>) -> bool {
        let mut st = self.lock();
        let rev = st.revision;
        let Ok(Some(m)) =
            Self::table::<Q::Key, Answer<Q>>(&mut st, TypeId::of::<Q>()).map(|t| t.get_mut(key))
        else {
            return false;
        };
        let changed = m.value != value;
        if changed {
            m.value = value;
            m.changed = rev;
        }
        if let Some(deps) = deps {
            m.deps = deps;
        }
        changed
    }
}

impl<Q: Query> Member for MemberOf<Q> {
    fn order(&self) -> (&'static str, u64) {
        let mut h = cpl_next_base::ids::StableHasher::new(0);
        self.0.hash(&mut h);
        (Q::NAME, std::hash::Hasher::finish(&h))
    }
    fn fixpoint(&self) -> bool {
        Q::bottom(&self.0).is_some()
    }
    fn fall_back(&self, db: &Db) {
        db.put::<Q>(&self.0, Err(cycle_error::<Q>(&self.0)), None);
    }
    fn again(&self, db: &Db) -> bool {
        {
            let mut st = db.lock();
            st.stack().frames.push(Vec::new());
            st.stack()
                .active
                .push(Active::new(TypeId::of::<Q>(), self.0.clone()));
            *st.computed.entry(Q::NAME).or_default() += 1;
        }
        let value = Q::compute(db, &self.0);
        let (deps, active, _) = db.lock().pop();
        db.put::<Q>(&self.0, faulted(value, active.as_ref()), Some(deps))
    }
    fn seal(&self, db: &Db) {
        let mut st = db.lock();
        if let Ok(Some(m)) =
            Db::table::<Q::Key, Answer<Q>>(&mut st, TypeId::of::<Q>()).map(|t| t.get_mut(&self.0))
        {
            m.provisional = None;
        }
    }
}

/// A value the snapshot shares, compared by what it holds, so an equal recompute leaves its
/// readers' answers (early cutoff). A float that is not equal to itself only reruns readers.
pub struct Shared<T>(pub std::sync::Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl<T: PartialEq> Eq for Shared<T> {}

#[cfg(test)]
// Tests run the database from several threads; stage purity binds the library, not its tests.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    struct Num;
    impl Input for Num {
        type Key = u32;
        type Value = i64;
    }
    struct Total;
    impl Query for Total {
        type Key = ();
        type Value = i64;
        const NAME: &'static str = "total";
        fn compute(db: &Db, _: &()) -> Result<i64, DbError> {
            Ok(db.input::<Num>(&1)?.unwrap_or(0) + db.input::<Num>(&2)?.unwrap_or(0))
        }
    }
    struct Twice;
    impl Query for Twice {
        type Key = ();
        type Value = i64;
        const NAME: &'static str = "twice";
        fn compute(db: &Db, _: &()) -> Result<i64, DbError> {
            Ok(db.get::<Total>(&())? * 2)
        }
    }
    struct Loop;
    impl Query for Loop {
        type Key = u32;
        type Value = u32;
        const NAME: &'static str = "loop";
        fn compute(db: &Db, k: &u32) -> Result<u32, DbError> {
            Ok(db.get::<Loop>(&(k ^ 1))? + 1)
        }
    }
    /// Reads `Loop`'s cycle as no answer: by `get`, or by `read_cycle`, as a reader that says
    /// the cycle itself.
    struct Swallow;
    impl Query for Swallow {
        type Key = bool;
        type Value = u32;
        const NAME: &'static str = "swallow";
        fn compute(db: &Db, says: &bool) -> Result<u32, DbError> {
            let got = match says {
                true => db.read_cycle::<Loop>(&0),
                false => db.get::<Loop>(&0),
            };
            Ok(got.unwrap_or(0))
        }
    }
    /// The nodes reachable from a node of the graph 0 -> 1, 1 -> 0, 1 -> 2, 3 -> 1.
    struct Reach;
    impl Query for Reach {
        type Key = u32;
        type Value = Vec<u32>;
        const NAME: &'static str = "reach";
        fn compute(db: &Db, k: &u32) -> Result<Vec<u32>, DbError> {
            let next: &[u32] = match k {
                0 => &[1],
                1 => &[0, 2],
                3 => &[1],
                _ => &[],
            };
            let mut out = vec![*k];
            for n in next {
                out.extend(db.get::<Reach>(n)?);
            }
            out.sort();
            out.dedup();
            Ok(out)
        }
        fn bottom(_: &u32) -> Option<Vec<u32>> {
            Some(Vec::new())
        }
    }

    #[test]
    fn a_removed_input_is_read_as_absent() {
        let db = Db::default();
        db.set::<Num>(1, 5).unwrap();
        db.set::<Num>(2, 7).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(12));
        db.remove::<Num>(&2).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        db.remove::<Num>(&2).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        assert_eq!(db.computed().get(Total::NAME), Some(&2));
    }

    /// A key read as absent stays read until it is set: other inputs changing reruns nothing,
    /// and setting it, or removing it once set, does.
    #[test]
    fn an_absent_input_read_is_fresh_until_it_is_set() {
        let db = Db::default();
        db.set::<Num>(1, 5).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        db.set::<Num>(3, 1).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        assert_eq!(db.computed().get(Total::NAME), Some(&1));
        db.set::<Num>(2, 7).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(12));
        db.remove::<Num>(&2).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        db.set::<Num>(3, 2).unwrap();
        assert_eq!(db.get::<Total>(&()), Ok(5));
        assert_eq!(db.computed().get(Total::NAME), Some(&3));
    }

    /// An answer is recomputed only when what it read changed, and one whose new answer equals
    /// the old stops there: its readers are not recomputed.
    #[test]
    fn a_query_reruns_only_when_what_it_read_changed() {
        let db = Db::default();
        assert_eq!(db.set::<Num>(1, 2), Ok(()));
        assert_eq!(db.set::<Num>(2, 3), Ok(()));
        assert_eq!(db.get::<Twice>(&()), Ok(10));
        assert_eq!(db.get::<Twice>(&()), Ok(10));
        let n = |db: &Db, q| db.computed().get(q).copied().unwrap_or(0);
        assert_eq!((n(&db, "total"), n(&db, "twice")), (1, 1));
        assert_eq!(db.set::<Num>(1, 2), Ok(()));
        assert_eq!(db.get::<Twice>(&()), Ok(10));
        assert_eq!((n(&db, "total"), n(&db, "twice")), (1, 1));
        assert_eq!(db.set::<Num>(1, 3), Ok(()));
        assert_eq!(db.set::<Num>(2, 2), Ok(()));
        assert_eq!(db.get::<Twice>(&()), Ok(10));
        assert_eq!((n(&db, "total"), n(&db, "twice")), (2, 1));
        assert_eq!(db.set::<Num>(2, 4), Ok(()));
        assert_eq!(db.get::<Twice>(&()), Ok(14));
        assert_eq!((n(&db, "total"), n(&db, "twice")), (3, 2));
    }

    /// A cycle of a query with a `bottom` answer is recomputed until it stops growing, to the same answers
    /// whichever key was asked first, and a key outside the cycle reads the settled answers.
    #[test]
    fn a_fixpoint_cycle_settles_to_the_same_answers_in_any_order() {
        for first in [0, 1, 3] {
            let db = Db::default();
            db.get::<Reach>(&first).unwrap();
            let all = [0, 1, 3].map(|k| db.get::<Reach>(&k));
            assert_eq!(
                all,
                [Ok(vec![0, 1, 2]), Ok(vec![0, 1, 2]), Ok(vec![0, 1, 2, 3])],
                "asked {first} first"
            );
        }
    }

    /// A cycle through a query that may not read itself is an error at each of its keys,
    /// whichever key was asked first.
    #[test]
    fn a_cycle_is_an_error_at_each_key_whichever_is_asked_first() {
        let cycle = |k: u32| {
            Err(DbError::Cycle {
                query: "loop",
                key: k.to_string(),
            })
        };
        for first in [0, 1] {
            let db = Db::default();
            assert_eq!(db.get::<Loop>(&first), cycle(first));
            assert_eq!(
                [db.get::<Loop>(&0), db.get::<Loop>(&1)],
                [cycle(0), cycle(1)]
            );
        }
    }

    #[test]
    fn a_cycle_error_read_fails_its_reader_unless_the_reader_says_it() {
        let db = Db::default();
        let cycle = Err(DbError::Cycle {
            query: "loop",
            key: "0".to_string(),
        });
        assert_eq!(db.get::<Swallow>(&false), cycle);
        assert_eq!(db.get::<Swallow>(&true), Ok(0));
    }

    /// Holds its first caller inside `compute` until a second thread has read the same key.
    struct Held;
    static ENTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static RELEASED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    impl Query for Held {
        type Key = ();
        type Value = u32;
        const NAME: &'static str = "held";
        fn compute(_: &Db, _: &()) -> Result<u32, DbError> {
            use std::sync::atomic::Ordering::SeqCst;
            if !ENTERED.swap(true, SeqCst) {
                while !RELEASED.load(SeqCst) {
                    std::thread::yield_now();
                }
            }
            Ok(7)
        }
    }

    /// A key one thread is computing is not a cycle for another thread that reads it.
    #[test]
    fn another_threads_query_is_not_a_cycle() {
        use std::sync::atomic::Ordering::SeqCst;
        let db = Db::default();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| db.get::<Held>(&()));
            while !ENTERED.load(SeqCst) {
                std::thread::yield_now();
            }
            let second = db.get::<Held>(&());
            RELEASED.store(true, SeqCst);
            assert_eq!(second, Ok(7));
            assert_eq!(first.join().unwrap(), Ok(7));
        });
    }
}
