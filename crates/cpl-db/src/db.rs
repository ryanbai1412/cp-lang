//! The query database (handbook/design/next/incremental.md, "The rule" and "Early cutoff"): the
//! snapshot sets inputs, and each query is a pure fn of the inputs and queries it reads. An
//! answer is kept with what it read and recomputed only when one of those changed since it was
//! last verified; a recomputed answer equal to the old one changes nothing downstream.
use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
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
    /// The settled cycle it is a key of, whose keys are verified together.
    cycle: Option<Arc<cycle::Cycle>>,
}

impl<V> Memo<V> {
    /// Whether it is fresh with no walk of its reads: settled, durable, and verified since
    /// `since`, the last durable change. Then it read no ordinary input.
    fn durably_fresh(&self, since: u64) -> bool {
        self.durable && self.provisional.is_none() && self.verified >= since
    }
}

/// An answer to hold: its value, what it read, when verified and changed, and its cycle.
type Stored<Q> = (Answer<Q>, Vec<Dep>, u64, u64, Option<(ThreadId, usize)>);

#[derive(Default)]
struct State {
    revision: u64,
    /// At the next collection, keep ordinary answers verified since this revision.
    last_collection: u64,
    /// The last revision a durable input changed in, or an absent input a query read was set in.
    durable_changed: u64,
    /// The input keys a query read as absent, by input type and key hash: an absent read is
    /// durable, so setting one of these keys is a durable change. A shared hash only makes
    /// one more durable change.
    read_absent: HashSet<(TypeId, u64)>,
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
    /// Values by type and the hash of their content, which a key names them by: never
    /// changed once kept, so any query reads one back as it reads its own key.
    interned: HashMap<(TypeId, u64), Arc<dyn Any + Send + Sync>>,
}

/// The queries one thread is computing, innermost last.
/// One query's or input's memo table, type-erased; `fork` copies it for `Db::fork`.
trait Table: Any + Send {
    fn fork(&self) -> Box<dyn Table>;
    /// Drops the answers of cycles `owner` was settling.
    fn unsettle(&mut self, owner: ThreadId);
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn len(&self) -> usize;
    /// Only for query tables, never inputs or removal timestamps.
    fn collect_before(&mut self, before: u64);
    /// Drops the answers that read a key of `dead`, adding their keys to it under `me`;
    /// whether it dropped any. `dead` holds only ordinary inputs and the answers above them,
    /// so an answer durably fresh since `since` is kept with no look at its reads.
    fn sweep(&mut self, me: TypeId, dead: &mut dep::Dead, since: u64) -> bool;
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
    fn collect_before(&mut self, before: u64) {
        self.retain(|_, m| m.durable || m.verified >= before);
        // Release the high-water allocation after a large paste and undo.
        if self.capacity() / 4 > self.len() {
            self.shrink_to_fit();
        }
    }
    fn sweep(&mut self, me: TypeId, dead: &mut dep::Dead, since: u64) -> bool {
        let gone: Vec<K> = (self.iter())
            .filter(|(_, m)| !m.durably_fresh(since) && m.deps.iter().any(|d| d.dead(dead)))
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
    /// Each settling cycle's depth, innermost last, where it computes its keys again, and the
    /// least depth under it whose key one of them read: the cycle then reaches down to there.
    settles: Vec<(usize, Option<usize>)>,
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
    /// Marks the keys that read an unsettled answer of the key at depth `d` as in its cycle;
    /// while a cycle settles, those above the key it computes again join that cycle, and a
    /// read under it says the cycle reaches down to `d`.
    fn join(&mut self, d: Option<usize>) {
        let Some((b, under)) = self.settles.last_mut() else {
            return d.into_iter().for_each(|d| self.mark(d));
        };
        let b = *b;
        if let Some(d) = d.filter(|&d| d < b) {
            *under = Some(under.map_or(d, |u| u.min(d)));
        }
        self.mark(d.map_or(b, |d| d.max(b)));
    }
    fn mark(&mut self, d: usize) {
        self.active[d..]
            .iter_mut()
            .for_each(|a| a.head = a.head.min(d));
    }
}

struct MemberOf<Q: Query>(Q::Key);

fn cycle_error<Q: Query>(key: &Q::Key) -> DbError {
    DbError::Cycle {
        query: Q::NAME,
        key: Shown::of(key, &NoNames).text(),
    }
}

impl State {
    /// Moves a cycle's keys to the query this thread computes, to settle when it does: the
    /// cycle now begins at depth `head`, so a key that reads one of them joins it there.
    fn hold(&mut self, head: usize, members: Vec<Box<dyn Member>>) {
        members.iter().for_each(|m| m.rehead(self, head));
        if let Some(under) = self.stack().active.last_mut() {
            under.head = under.head.min(head);
            under.members.extend(members);
        }
    }
    /// Takes the keys of a cycle that read the key at depth `d` under it while settling into
    /// that key's cycle, to settle with it.
    fn widen(&mut self, wider: Option<(usize, Vec<Box<dyn Member>>)>) {
        let Some((d, members)) = wider else {
            return;
        };
        self.stack().join(Some(d));
        let head = self.stack().active.last().map_or(d, |a| a.head);
        self.hold(head, members);
    }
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

    /// Keeps `v` under `id`, the hash of its content, for any key to name it by (a context
    /// copy's ask): what a key holds by hash, read back with [`Db::interned`].
    pub fn intern<T: Send + Sync + 'static>(&self, id: u64, v: T) {
        let mut st = self.lock();
        let at = (TypeId::of::<T>(), id);
        st.interned.entry(at).or_insert_with(|| Arc::new(v));
    }
    /// The `T` kept under `id`, if one was.
    pub fn interned<T: Clone + Send + Sync + 'static>(&self, id: u64) -> Option<T> {
        let st = self.lock();
        let v = st.interned.get(&(TypeId::of::<T>(), id))?;
        v.downcast_ref::<T>().cloned()
    }

    /// An independent database holding every input and answer this one holds now: what a
    /// warm std is shared by (a test process, a conformance worker, an editor session).
    /// Asked while a query runs, it forks what is settled and drops the rest.
    pub fn fork(&self) -> Db {
        let st = self.lock();
        let memos = (st.memos.iter()).map(|(t, m)| (*t, m.fork())).collect();
        let state = State {
            revision: st.revision,
            last_collection: st.last_collection,
            durable_changed: st.durable_changed,
            read_absent: st.read_absent.clone(),
            memos,
            threads: HashMap::new(),
            computed: st.computed.clone(),
            readers: 0,
            writing: false,
            names: st.names.clone(),
            rows: st.rows.clone(),
            waits: flight::Waits::default(),
            interned: st.interned.clone(),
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

    /// A new database with query logging enabled.
    pub fn logged(sink: Arc<dyn Sink + Send + Sync>) -> Db {
        Db::default().with_log(sink)
    }

    /// Trace subsequent reads and computations, keeping the current memo tables.
    pub fn with_log(self, sink: Arc<dyn Sink + Send + Sync>) -> Db {
        Db {
            log: Some(sink),
            ..self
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

    /// `key`'s answer, as `get` gives it, but recording no read: the reader's answer must not
    /// change when this one does except through parts it reads by other queries
    /// (`cpl-driver`'s `decl_read` covers every part of `decls` a check uses).
    pub fn get_covered<Q: Query>(&self, key: &Q::Key) -> Answer<Q> {
        let (value, _) = self.fetch::<Q>(key);
        if let Err(e) = &value {
            self.lock().fault(e);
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
                stack.join(Some(d));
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
                    if m.durably_fresh(durable_since) {
                        m.verified = rev;
                    }
                    (
                        m.value.clone(),
                        m.deps.clone(),
                        m.verified,
                        m.changed,
                        m.provisional,
                        m.cycle.clone(),
                    )
                }),
                Err(e) => return (Err(e), u64::MAX),
            };
            match held {
                // An answer of a cycle still settling: on its thread, the reader joins the
                // cycle; another thread computes its own.
                Some((value, _, _, changed, Some((owner, head)), _)) if owner == me => {
                    let stack = st.stack();
                    let d = (head < stack.active.len()).then_some(head);
                    stack.join(d);
                    return (value, changed);
                }
                Some((_, _, _, _, Some(_), _)) => (rev, None),
                Some((value, deps, verified, changed, None, cycle)) => {
                    (rev, Some((value, deps, verified, changed, cycle)))
                }
                None => (rev, None),
            }
        };
        if let Some(read) = held.as_ref().and_then(|h| self.reused::<Q>(key, h, rev)) {
            return read;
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
            Some((old, _, _, changed, _)) if *old == value => *changed,
            _ => rev,
        };
        let head = active.as_ref().map_or(usize::MAX, |a| a.head);
        let provisional = (head <= depth).then_some((me, head));
        let memo = (value.clone(), deps, rev, changed, provisional);
        let (value, changed, mine) = match Self::store::<Q>(&mut st, key, memo) {
            Ok(None) => (value, changed, true),
            Ok(Some((value, changed))) => (value, changed, false),
            Err(e) => return (Err(e), u64::MAX),
        };
        // A key of a cycle stays in flight until its cycle settles, so another thread waits
        // for its settled answer instead of reading or settling one still moving.
        if provisional.is_none() || !mine {
            st.waits.land(t, key);
            self.landed.notify_all();
        }
        landing.done = true;
        let Some(active) = active.filter(|_| head <= depth) else {
            return (value, changed);
        };
        let mut members = active.members;
        if mine {
            members.push(Box::new(MemberOf::<Q>(key.clone())));
        }
        if head < depth {
            // Its cycle began below it: the query under it settles it.
            st.hold(head, members);
            return (value, changed);
        }
        drop(st);
        let wider = self.settle(members);
        let mut st = self.lock();
        st.widen(wider);
        settle::held::<Q>(&mut st, key).map_or((value, changed), |m| (m.value.clone(), m.changed))
    }

    /// Holds `key`'s answer, durable when it settled and read only durable answers and inputs.
    /// If another thread answered it at this revision meanwhile, that answer stands, settled
    /// with what it read, and is returned instead.
    fn store<Q: Query>(
        st: &mut State,
        key: &Q::Key,
        memo: Stored<Q>,
    ) -> Result<Option<(Answer<Q>, u64)>, DbError> {
        let (value, deps, verified, changed, provisional) = memo;
        let durable = provisional.is_none() && st.all_durable(&deps);
        let table = Self::table::<Q::Key, Answer<Q>>(st, TypeId::of::<Q>())?;
        let standing = table
            .get(key)
            .filter(|m| m.verified == verified && m.provisional.is_none());
        if let Some(m) = standing {
            return Ok(Some((m.value.clone(), m.changed)));
        }
        let memo = Memo {
            value,
            deps: deps.into(),
            verified,
            changed,
            durable,
            provisional,
            cycle: None,
        };
        table.insert(key.clone(), memo);
        Ok(None)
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
        let Some(mut st) = self.finish_verification(fresh) else {
            return false;
        };
        // What it read may have stopped being durable with no change of value.
        let durable = st.all_durable(deps);
        if let Ok(Some(m)) = Self::table::<Q::Key, Answer<Q>>(&mut st, t).map(|t| t.get_mut(key)) {
            m.verified = rev;
            m.durable = durable;
        }
        true
    }

    /// Ends a walk of one key's reads or a settled cycle's external reads.
    /// Either can close a new cycle. Its members must settle with their
    /// readers even when a changed read already ruled out reuse.
    fn finish_verification(&self, fresh: bool) -> Option<std::sync::MutexGuard<'_, State>> {
        let mut st = self.lock();
        let (_, active, depth) = st.pop();
        if let Some(a) = active.filter(|a| a.head <= depth || !a.members.is_empty()) {
            if a.head < depth {
                st.hold(a.head, a.members);
            } else {
                drop(st);
                let wider = self.settle(a.members);
                self.lock().widen(wider);
            }
            return None;
        }
        fresh.then_some(st)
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
}

mod cancel;
mod cycle;
mod dep;
mod flight;
mod inputs;
mod preload;
mod rows;
mod settle;
mod shared;
mod trace;
pub use cancel::{Cancelled, Lease};
use cancel::{Frame, Settling};
use dep::Dep;
pub use flight::Spawn;
use flight::{Ask, Landing};
pub use preload::{Exported, Reads, Refusal};
pub use rows::{Held, Row};
use settle::{held, Member};
pub use shared::Shared;
use trace::{computing, DbNames};

#[cfg(test)]
// Tests run the database from several threads; stage purity binds the library, not its tests.
#[allow(clippy::disallowed_methods)]
mod tests;
