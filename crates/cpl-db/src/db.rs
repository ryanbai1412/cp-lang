//! The query database (handbook/design/next/incremental.md, "The rule" and "Early cutoff"): the
//! snapshot sets inputs, and each query is a pure fn of the inputs and queries it reads. An
//! answer is kept with what it read and recomputed only when one of those changed since it was
//! last verified; a recomputed answer equal to the old one changes nothing downstream.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;

use cpl_base::ids::ItemNo;
use cpl_base::log::{Log, Sink, Topic};
use cpl_base::show::{NoNames, Show, Shown};

/// Why the database could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbError {
    /// A query met its own key while computing it, and its answer may not depend on itself.
    Cycle { query: &'static str, key: String },
    /// A table held answers of another type than its query's.
    Table { of: &'static str },
    /// [`Db::export`] was given a key with no answer held.
    NotHeld { query: &'static str, key: String },
    /// [`Db::export`] was given a key whose answer was verified before the last durable edit.
    Stale { query: &'static str, key: String },
    /// [`Db::export`] was given a key whose answer read an input set by `Db::set`: a program's
    /// answer, which no library artifact may hold.
    NotDurable { query: &'static str, key: String },
    /// [`Db::export`] was given, or walked to, a key whose answer has not settled.
    Unsettled { query: &'static str, key: String },
    /// Two inputs share a name, which would leave a read set's order to the build.
    InputName { name: &'static str },
    /// [`Db::preload`] held nothing.
    Refused(Refusal),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::Cycle { query, key } => write!(f, "query {query}({key}) reads its own answer"),
            DbError::Table { of } => write!(f, "the table of {of} holds another type"),
            DbError::NotHeld { query, key } => write!(f, "query {query}({key}) holds no answer"),
            DbError::Stale { query, key } => {
                write!(
                    f,
                    "query {query}({key}) is not verified since the last durable edit"
                )
            }
            DbError::NotDurable { query, key } => {
                write!(f, "query {query}({key}) read an input that is not durable")
            }
            DbError::Unsettled { query, key } => {
                write!(f, "query {query}({key}) holds no settled answer")
            }
            DbError::InputName { name } => write!(f, "two inputs are named {name}"),
            DbError::Refused(why) => write!(f, "preload refused: {why}"),
        }
    }
}

/// The database as `Q::compute` sees it. Only `Db` makes one, for the query it is computing, so
/// no code computes a query around the cache and the trace (arch.traced).
pub struct Computing<'a, Q: ?Sized>(&'a Db, std::marker::PhantomData<fn(&Q)>);

impl<Q: ?Sized> std::ops::Deref for Computing<'_, Q> {
    type Target = Db;
    fn deref(&self) -> &Db {
        self.0
    }
}

/// A query: a pure fn from a key to an answer, computed through `Db::get` alone.
pub trait Query: 'static {
    /// `Show`, never `Debug`: a key reads to an agent by item path (signals.md 1a).
    type Key: Clone + Eq + Hash + Show + Send + Sync + 'static;
    /// `Show` too: `cpl-dev query` prints an answer by its parts, never as `Debug` text.
    type Value: Clone + Eq + Show + Send + Sync + 'static;
    /// The name a count of recomputations reports.
    const NAME: &'static str;
    /// The stage whose work this is, as `perf --by stage` and query trace events report it.
    const STAGE: Topic;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError>;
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
    /// `Ord` orders a read set's keys without hashing ([`Reads`]).
    type Key: Clone + Eq + Ord + Hash + Show + Send + Sync + 'static;
    type Value: Clone + Eq + Send + Sync + 'static;
    /// The name a read set and `cpl-dev query --deps` give it: fixed, unlike a type's path.
    const NAME: &'static str;
}

#[derive(Clone)]
struct Memo<V> {
    value: V,
    deps: Arc<[Dep]>,
    verified: u64,
    changed: u64,
    /// A durable input, or an answer that read only durable ones, through queries: it is still
    /// fresh while no durable input changes, with no walk of what it read.
    durable: bool,
    /// Set while the cycle it is in settles: the thread settling it and the depth of the
    /// cycle's first key on that thread's stack.
    provisional: Option<(ThreadId, usize)>,
}

/// An answer to hold: its value, what it read, when verified and changed, and its cycle.
type Stored<Q> = (Answer<Q>, Vec<Dep>, u64, u64, Option<(ThreadId, usize)>);

#[derive(Default)]
struct State {
    revision: u64,
    /// The last revision a durable input changed in, or an absent input was set in.
    durable_changed: u64,
    /// By query or input type: `HashMap<Key, Memo<Value>>`.
    memos: HashMap<TypeId, Box<dyn Table>>,
    /// Per thread, the queries it is computing: threads that share one database each compute
    /// their own, so one thread's reads never land in another's frame.
    threads: HashMap<ThreadId, Stack>,
    computed: HashMap<&'static str, usize>,
    /// The leases out ([`Db::lease`]).
    readers: usize,
    /// A [`Db::write`] is under way: no new lease starts.
    writing: bool,
    /// Each computed query's name, by type.
    names: HashMap<TypeId, &'static str>,
    /// How each computed query's table is shown, by type.
    rows: HashMap<TypeId, rows::Rows>,
    waits: flight::Waits,
}

/// The queries one thread is computing, innermost last.
/// One query's or input's memo table, type-erased; `fork` copies it for `Db::fork`.
trait Table: Any + Send {
    fn fork(&self) -> Box<dyn Table>;
    /// Drops the answers of cycles `owner` was settling.
    fn unsettle(&mut self, owner: ThreadId);
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn len(&self) -> usize;
    /// Drops the answers that read a key of `dead`, adding their keys to it under `me`;
    /// whether it dropped any.
    fn sweep(&mut self, me: TypeId, dead: &mut dep::Dead) -> bool;
}

impl<K: Clone + Eq + Hash + Send + 'static, V: Clone + Send + 'static> Table
    for HashMap<K, Memo<V>>
{
    fn fork(&self) -> Box<dyn Table> {
        Box::new(self.clone())
    }
    fn unsettle(&mut self, owner: ThreadId) {
        self.retain(|_, m| m.provisional.is_none_or(|(o, _)| o != owner));
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn len(&self) -> usize {
        HashMap::len(self)
    }
    fn sweep(&mut self, me: TypeId, dead: &mut dep::Dead) -> bool {
        let gone: Vec<K> = (self.iter())
            .filter(|(_, m)| m.deps.iter().any(|d| d.dead(dead)))
            .map(|(k, _)| k.clone())
            .collect();
        for k in &gone {
            self.remove(k);
        }
        dep::bury(dead, me, gone)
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
    /// Settles its answer, durable until [`Member::derive_durable`] finds otherwise.
    fn seal(&self, db: &Db);
    /// Lands its key, settled, for the threads waiting on it.
    fn land(&self, st: &mut State);
    /// Derives its answer's durability from what it read, as `store` does; whether it changed.
    fn derive_durable(&self, db: &Db) -> bool;
}

struct MemberOf<Q: Query>(Q::Key);

fn cycle_error<Q: Query>(key: &Q::Key) -> DbError {
    DbError::Cycle {
        query: Q::NAME,
        key: Shown::of(key, &NoNames).text(),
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
    /// Whether every read of `deps` is durable: then so is a settled answer that made them.
    fn all_durable(&mut self, deps: &[Dep]) -> bool {
        deps.iter().all(|d| d.durable(self))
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
    /// Signalled when a key in flight is answered.
    landed: Condvar,
    /// Signalled when a lease or a write ends.
    released: Condvar,
    /// A write waits for the leases: their queries unwind at their next check.
    cancelling: AtomicBool,
    /// Where computing queries log (plan/next/design/signals.md 4.2); `None` logs nothing.
    log: Option<Arc<dyn Sink + Send + Sync>>,
    /// Item paths for logged keys; `None` shows item numbers.
    names: Option<Namer>,
    /// The driver's threads, which `each` runs on; `None` runs it in order.
    spawn: Option<Arc<dyn Spawn>>,
}

/// Item `no`'s path, from answers `db` already holds.
pub type Namer = Arc<dyn Fn(&Db, ItemNo) -> Option<String> + Send + Sync>;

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
            durable_changed: st.durable_changed,
            memos,
            threads: HashMap::new(),
            computed: st.computed.clone(),
            readers: 0,
            writing: false,
            names: st.names.clone(),
            rows: st.rows.clone(),
            waits: flight::Waits::default(),
        };
        Db {
            state: Mutex::new(state),
            landed: Condvar::new(),
            released: Condvar::new(),
            cancelling: AtomicBool::new(false),
            log: self.log.clone(),
            names: self.names.clone(),
            spawn: self.spawn.clone(),
        }
    }

    /// This database, running `each` on `spawn`'s threads.
    pub fn spawning(self, spawn: Arc<dyn Spawn>) -> Db {
        Db {
            spawn: Some(spawn),
            ..self
        }
    }

    /// This database, naming logged keys' items through `names`.
    pub fn named(self, names: Namer) -> Db {
        Db {
            names: Some(names),
            ..self
        }
    }

    /// `t` as a log field shows it, items named by this database's namer.
    pub fn shown<T: Show + ?Sized>(&self, t: &T) -> Shown {
        Shown::of(t, &DbNames(self))
    }

    /// Every settled answer `Q` holds, computing and recording nothing: what a namer reads.
    pub fn peek_all<Q: Query>(&self) -> Vec<Q::Value> {
        let mut st = self.lock();
        let Some(t) = st.memos.get_mut(&TypeId::of::<Q>()) else {
            return Vec::new();
        };
        let Some(table) = t
            .as_any_mut()
            .downcast_mut::<HashMap<Q::Key, Memo<Answer<Q>>>>()
        else {
            return Vec::new();
        };
        (table.values())
            .filter(|m| m.provisional.is_none())
            .filter_map(|m| m.value.clone().ok())
            .collect()
    }

    /// A database whose computations log to `sink`. Only computing a query emits: a memo hit
    /// says nothing, so a dump that must see a stage starts from a database without its answers.
    pub fn logged(sink: Arc<dyn Sink + Send + Sync>) -> Db {
        Db {
            log: Some(sink),
            ..Db::default()
        }
    }

    /// The log a query's computation emits to.
    pub fn log(&self) -> Log<'_> {
        match &self.log {
            Some(s) => Log::to(&**s),
            None => Log::OFF,
        }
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
        let hit = trace::held::<Q>(self, key);
        let (value, _) = self.fetch::<Q>(key);
        if hit {
            trace::hit::<Q>(self, key);
        }
        let dep: Dep = Arc::new(dep::QueryRead::<Q>(key.clone()));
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
        self.checkpoint();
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
            let durable_since = st.durable_changed;
            let held = match Self::table::<Q::Key, Answer<Q>>(&mut st, t) {
                Ok(table) => (table.get_mut(key)).map(|m| {
                    if m.durable && m.provisional.is_none() && m.verified >= durable_since {
                        m.verified = rev;
                    }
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
            if *verified == rev || self.still_fresh::<Q>(key, deps, *verified, rev) {
                return (value.clone(), *changed);
            }
        }
        if let Some(read) = self.claim::<Q>(key, rev) {
            return read;
        }
        let mut landing = Landing {
            db: self,
            t,
            key,
            done: false,
        };
        let mut frame = Frame::on(self);
        let value = {
            let _scope = computing::<Q>(self, key);
            Q::compute(&Computing(self, std::marker::PhantomData), key)
        };
        frame.done = true;
        let mut st = self.lock();
        let (deps, active, depth) = st.pop();
        let value = faulted(value, active.as_ref());
        let changed = match &held {
            Some((old, _, _, changed)) if *old == value => *changed,
            _ => rev,
        };
        let head = active.as_ref().map_or(usize::MAX, |a| a.head);
        let provisional = (head <= depth).then_some((me, head));
        // A key of a cycle stays in flight until its cycle settles, so another thread waits
        // for its settled answer instead of reading or settling one still moving.
        if provisional.is_none() {
            st.waits.land(t, key);
            self.landed.notify_all();
        }
        landing.done = true;
        let memo = (value.clone(), deps, rev, changed, provisional);
        if let Err(e) = Self::store::<Q>(&mut st, key, memo) {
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

    /// Holds `key`'s answer, durable when it settled and read only durable answers and inputs.
    fn store<Q: Query>(st: &mut State, key: &Q::Key, memo: Stored<Q>) -> Result<(), DbError> {
        let (value, deps, verified, changed, provisional) = memo;
        let durable = provisional.is_none() && st.all_durable(&deps);
        let memo = Memo {
            value,
            deps: deps.into(),
            verified,
            changed,
            durable,
            provisional,
        };
        Self::table::<Q::Key, Answer<Q>>(st, TypeId::of::<Q>()).map(|t| {
            t.insert(key.clone(), memo);
        })
    }

    /// Whether nothing `key`'s answer read changed since `verified`; then it is verified at `rev`.
    fn still_fresh<Q: Query>(&self, key: &Q::Key, deps: &[Dep], verified: u64, rev: u64) -> bool {
        let t = TypeId::of::<Q>();
        let mut st = self.lock();
        st.stack().frames.push(Vec::new());
        st.stack().active.push(Active::new(t, key.clone()));
        drop(st);
        let mut frame = Frame::on(self);
        let fresh = deps.iter().all(|d| d.changed(self) <= verified);
        frame.done = true;
        let mut st = self.lock();
        st.pop();
        if fresh {
            if let Ok(Some(m)) =
                Self::table::<Q::Key, Answer<Q>>(&mut st, t).map(|t| t.get_mut(key))
            {
                m.verified = rev;
            }
        }
        fresh
    }

    /// Starts computing `key` on this thread, or the answer to read instead: another thread's,
    /// once it lands, or the cycle error when the thread computing it waits for this one.
    fn claim<Q: Query>(&self, key: &Q::Key, rev: u64) -> Option<(Answer<Q>, u64)> {
        let t = TypeId::of::<Q>();
        let mut st = self.lock();
        // Another thread may have answered it since this one looked.
        let answered = (Self::table::<Q::Key, Answer<Q>>(&mut st, t).ok())
            .and_then(|table| table.get(key))
            .is_some_and(|m| m.verified == rev && m.provisional.is_none());
        if answered {
            drop(st);
            return Some(self.fetch::<Q>(key));
        }
        match st.waits.ask(t, key) {
            Ask::Compute | Ask::Alone => {}
            Ask::Cycle => return Some((Err(cycle_error::<Q>(key)), u64::MAX)),
            Ask::Wait(owner) => {
                self.wait_for(st, owner, t, key);
                return Some(self.fetch::<Q>(key));
            }
        }
        st.stack().frames.push(Vec::new());
        st.stack().active.push(Active::new(t, key.clone()));
        *st.computed.entry(Q::NAME).or_default() += 1;
        st.names.insert(t, Q::NAME);
        st.rows.insert(t, rows::rows_of::<Q>);
        None
    }

    /// Answers a finished cycle's keys the same whichever was asked first: a key of a query
    /// with a `bottom` answer is recomputed from the others until none changes, and any other
    /// key is the cycle error.
    fn settle(&self, mut members: Vec<Box<dyn Member>>) {
        members.sort_by_cached_key(|m| m.order());
        members.dedup_by_key(|m| m.order());
        self.lock().stack().settling += 1;
        let _settling = Settling(self);
        for m in members.iter().filter(|m| !m.fixpoint()) {
            m.fall_back(self);
        }
        while (members.iter().filter(|m| m.fixpoint()))
            .fold(false, |changed, m| m.again(self) | changed)
        {}
        members.iter().for_each(|m| m.seal(self));
        // The keys read each other, so their durability is a fixpoint: from all durable, a key
        // that read a non-durable answer or input outside the cycle makes every reader of it not.
        while (members.iter()).fold(false, |changed, m| m.derive_durable(self) | changed) {}
        let mut st = self.lock();
        members.iter().for_each(|m| m.land(&mut st));
        self.landed.notify_all();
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
    fn again(&self, db: &Db) -> bool {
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
        let (deps, active, _) = db.lock().pop();
        db.put::<Q>(&self.0, faulted(value, active.as_ref()), Some(deps))
    }
    fn land(&self, st: &mut State) {
        st.waits.land(TypeId::of::<Q>(), &self.0);
    }
    fn seal(&self, db: &Db) {
        let mut st = db.lock();
        if let Ok(Some(m)) =
            Db::table::<Q::Key, Answer<Q>>(&mut st, TypeId::of::<Q>()).map(|t| t.get_mut(&self.0))
        {
            m.provisional = None;
            m.durable = true;
        }
    }
    fn derive_durable(&self, db: &Db) -> bool {
        fn held<'a, Q: Query>(st: &'a mut State, key: &Q::Key) -> Option<&'a mut Memo<Answer<Q>>> {
            Db::table::<Q::Key, Answer<Q>>(st, TypeId::of::<Q>())
                .ok()?
                .get_mut(key)
        }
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

mod cancel;
mod dep;
mod flight;
mod inputs;
mod preload;
mod rows;
mod shared;
mod trace;
pub use cancel::{Cancelled, Lease};
use cancel::{Frame, Settling};
use dep::Dep;
pub use flight::Spawn;
use flight::{Ask, Landing};
pub use preload::{Exported, Reads, Refusal};
pub use rows::{Held, Row};
pub use shared::Shared;
use trace::{computing, DbNames};

#[cfg(test)]
// Tests run the database from several threads; stage purity binds the library, not its tests.
#[allow(clippy::disallowed_methods)]
mod tests;
