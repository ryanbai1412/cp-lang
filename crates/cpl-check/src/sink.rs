//! What a body's check says: its diagnostics, in the order said (check.md 5.1 `Sink`). Only the
//! sink touches them: a caller asks where it stands (`here`), whether a scope said anything since
//! (`said_since`), or takes a scope's diagnostics to keep, relabel or drop (`take_since`).
use super::*;

#[derive(Default)]
pub(super) struct Sink {
    said: Vec<Msg>,
    /// Where the body being checked began saying: what it said is everything since.
    body: Said,
    /// The nodes whose syntax the parser repaired, such as a call whose `)` is never written:
    /// what is said at one is that damage's echo (check.md 4.3).
    damaged: std::collections::BTreeSet<SourceId>,
    /// Places whose open types an earlier error explains: a call on a value holding it.
    explained: std::collections::BTreeMap<SourceId, Cause>,
    /// Each variable that came to remember a failure, in order: a rewind forgets those it
    /// made with the diagnostics their causes name.
    failed: Vec<usize>,
    /// What an instance's field walk said, labelled with its field, said once the instance is
    /// done (R08.2.13).
    held: Vec<Msg>,
}

/// How far a sink had said at one point: where a scope began.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Said(usize);

impl Said {
    /// The index the next diagnostic said takes: its `DiagRef::k`.
    pub(super) fn k(self) -> u32 {
        u32::try_from(self.0).expect("a body says fewer than 2^32 things")
    }
}

impl Sink {
    /// Holds `msg` until the instance being checked is done.
    pub(super) fn hold(&mut self, msg: Msg) {
        self.held.push(msg);
    }
    /// What was held, to say.
    pub(super) fn take_held(&mut self) -> Vec<Msg> {
        std::mem::take(&mut self.held)
    }
    /// Remembers that variable `x` came to hold a failure's cause.
    pub(super) fn failed(&mut self, x: usize) {
        self.failed.push(x);
    }
    pub(super) fn failed_here(&self) -> usize {
        self.failed.len()
    }
    /// The variables that came to hold a failure since `at`, forgotten here.
    pub(super) fn forget_failed(&mut self, at: usize) -> Vec<usize> {
        self.failed.split_off(at)
    }
    pub(super) fn here(&self) -> Said {
        Said(self.said.len())
    }
    /// Whether all said since `at` is what `f` takes.
    pub(super) fn all_since(&self, at: Said, f: impl Fn(&Msg) -> bool) -> bool {
        self.said[at.0..].iter().all(f)
    }
    pub(super) fn said_since(&self, at: Said) -> bool {
        self.said.len() > at.0
    }
    /// Opens a body's scope: what is said from here is the body's. The scope it opened in
    /// comes back, for `leave_body` to reopen once the body is checked.
    pub(super) fn enter_body(&mut self) -> Said {
        let here = self.here();
        std::mem::replace(&mut self.body, here)
    }
    pub(super) fn leave_body(&mut self, outer: Said) {
        self.body = outer;
    }
    /// Whether the body being checked said anything, a body it checked on demand included.
    pub(super) fn body_said(&self) -> bool {
        self.said_since(self.body)
    }
    pub(super) fn said_nothing(&self) -> bool {
        self.said.is_empty()
    }
    pub(super) fn damage(&mut self, at: SourceId) {
        self.damaged.insert(at);
    }
    pub(super) fn explain(&mut self, at: SourceId, cause: Cause) {
        self.explained.entry(at).or_insert(cause);
    }
    /// The error that explains what is open at `at`, if `at` lies in a place one does.
    pub(super) fn explained_over(&self, at: &SourceId) -> Option<&Cause> {
        (self.explained.iter())
            .find(|(d, _)| {
                d.item == at.item && d.span.start <= at.span.start && at.span.end <= d.span.end
            })
            .map(|(_, c)| c)
    }
    /// The damage `at` lies in, if any.
    pub(super) fn damage_over(&self, at: &SourceId) -> Option<&SourceId> {
        (self.damaged.iter()).find(|d| {
            d.item == at.item && d.span.start <= at.span.start && at.span.end <= d.span.end
        })
    }
    pub(super) fn say(&mut self, msg: Msg) {
        self.said.push(msg);
    }
    /// Says `msg`: its index among the body's diagnostics.
    pub(super) fn say_kth(&mut self, msg: Msg) -> u32 {
        let k = self.here().k();
        self.said.push(msg);
        k
    }
    /// Labels the `k`-th thing said with `at`, a later place it explains, once.
    pub(super) fn also_at(&mut self, k: u32, at: SourceId, text: &str) {
        let Some(m) = self.said.get_mut(k as usize) else {
            return;
        };
        if m.at.as_ref() != Some(&at) && !m.labels.iter().any(|(s, _)| *s == at) {
            m.labels.push((at, text.into()));
        }
    }
    /// Says `msg` outside the body being checked: an item's, which no body said.
    pub(super) fn say_aside(&mut self, msg: Msg) {
        self.said.push(msg);
        self.body.0 += 1;
    }
    /// Says `msg` unless an equal one was said.
    pub(super) fn say_once(&mut self, msg: Msg) {
        if !self.said.contains(&msg) {
            self.said.push(msg);
        }
    }
    /// Says `msg` unless one with its code was said where it is.
    pub(super) fn say_new(&mut self, msg: Msg) {
        if !(self.said.iter()).any(|x| x.at == msg.at && x.code == msg.code) {
            self.said.push(msg);
        }
    }
    pub(super) fn say_all(&mut self, msgs: impl IntoIterator<Item = Msg>) {
        self.said.extend(msgs);
    }
    /// What was said since `at`, taken out for the caller to keep, relabel or drop.
    pub(super) fn take_since(&mut self, at: Said) -> Vec<Msg> {
        self.said.split_off(at.0)
    }
    /// Unsays everything since `at`.
    pub(super) fn rewind(&mut self, at: Said) {
        self.said.truncate(at.0);
    }
    pub(super) fn take(&mut self) -> Vec<Msg> {
        std::mem::take(&mut self.said)
    }
    pub(super) fn msgs(&self) -> &[Msg] {
        &self.said
    }
    pub(super) fn last(&self) -> Option<&Msg> {
        self.said.last()
    }
    pub(super) fn last_mut(&mut self) -> Option<&mut Msg> {
        self.said.last_mut()
    }
    /// The latest diagnostic `is` picks, to add help or fixes to.
    pub(super) fn latest_mut(&mut self, is: impl Fn(&Msg) -> bool) -> Option<&mut Msg> {
        self.said.iter_mut().rev().find(|m| is(m))
    }
}
