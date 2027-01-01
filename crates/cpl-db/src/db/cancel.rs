//! One writer and its readers (plan/next/design/editor/core.md §3). A reader holds a [`Lease`]
//! while it asks; [`Db::write`] marks a change pending, which unwinds every query computing
//! for a lease at its next check with [`Cancelled`], waits until every lease is back, and only
//! then sets inputs. So no answer mixes two revisions, and a cancelled compute writes no memo:
//! it unwinds past the write, and the guards here leave no frame, flight or unsettled cycle
//! answer of its thread behind.
use super::{Db, State};
use std::sync::atomic::Ordering::SeqCst;
use std::thread::ThreadId;

/// What a cancelled query unwinds with; only the api boundary catches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

/// A reader's hold on the database: while any is held, no input changes.
pub struct Lease<'a>(&'a Db);

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.0.lock().readers -= 1;
        self.0.released.notify_all();
    }
}

/// Ends a write, even one whose setting unwinds.
struct Writing<'a>(&'a Db);

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        self.0.lock().writing = false;
        self.0.released.notify_all();
    }
}

impl Db {
    /// A lease to ask questions under; it waits while a write is under way.
    pub fn lease(&self) -> Lease<'_> {
        let st = self.lock();
        let mut st = (self.released)
            .wait_while(st, |s| s.writing)
            .unwrap_or_else(|e| e.into_inner());
        st.readers += 1;
        Lease(self)
    }

    /// Runs `f`, which sets inputs, once every lease is back; the queries computing for a lease
    /// unwind with [`Cancelled`] at their next check. The calling thread holds no lease.
    pub fn write<R>(&self, f: impl FnOnce(&Db) -> R) -> R {
        let st = self.lock();
        let mut st = (self.released)
            .wait_while(st, |s| s.writing)
            .unwrap_or_else(|e| e.into_inner());
        st.writing = true;
        self.cancelling.store(true, SeqCst);
        let mut st = (self.released)
            .wait_while(st, |s| s.readers > 0)
            .unwrap_or_else(|e| e.into_inner());
        st.collect_idle();
        self.cancelling.store(false, SeqCst);
        drop(st);
        let _writing = Writing(self);
        f(self)
    }

    /// Unwinds with [`Cancelled`] while a write waits: what every `get` does first, and what a
    /// long query calls between its waves.
    pub fn checkpoint(&self) {
        if self.cancelling.load(SeqCst) {
            std::panic::resume_unwind(Box::new(Cancelled));
        }
    }
}

/// Pops this thread's innermost frame if the compute it guards unwinds.
pub(super) struct Frame<'a> {
    pub(super) db: &'a Db,
    pub(super) done: bool,
}

impl<'a> Frame<'a> {
    pub(super) fn on(db: &'a Db) -> Frame<'a> {
        Frame { db, done: false }
    }
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        if !self.done && std::thread::panicking() {
            let mut st = self.db.lock();
            st.pop();
            st.forget_if_idle();
            self.db.landed.notify_all();
        }
    }
}

/// Leaves a cycle's settling if it unwinds.
pub(super) struct Settling<'a>(pub(super) &'a Db);

impl Drop for Settling<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut st = self.0.lock();
            st.stack().settling -= 1;
            st.forget_if_idle();
            self.0.landed.notify_all();
        }
    }
}

impl State {
    /// At a writer boundary all readers have returned, including threads settling
    /// cycles. A non-durable answer verifies its reads with it (a cycle as one),
    /// so retaining recently verified answers also retains their dependencies.
    /// A later request for a cold key computes it again through the normal miss path.
    fn collect_idle(&mut self) {
        // Batch table walks and keep one full interval for undo and queries
        // requested less often than diagnostics.
        const INTERVAL: u64 = 16;
        if self.revision - self.last_collection < INTERVAL {
            return;
        }
        for t in self.names.keys() {
            if let Some(table) = self.memos.get_mut(t) {
                table.collect_before(self.last_collection);
            }
        }
        self.last_collection = self.revision;
    }

    /// Forgets this thread once it computes nothing, with the answers of cycles it was
    /// settling: unsettled, they are no other thread's to read.
    pub(super) fn forget_if_idle(&mut self) {
        let me: ThreadId = std::thread::current().id();
        let idle = (self.threads.get(&me))
            .is_none_or(|s| s.active.is_empty() && s.frames.is_empty() && s.settling == 0);
        if idle {
            self.threads.remove(&me);
            self.memos.values_mut().for_each(|t| t.unsettle(me));
            self.waits.forget(me);
        }
    }
}
