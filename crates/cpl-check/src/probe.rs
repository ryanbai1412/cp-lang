//! Speculative checks: a probe checks a form, reads what it needs and leaves no trace in the
//! checker's output (editor/resolution.md §3). A probe, and a trial until it is decided, records
//! its name facts into a scratch sink of its own, so the body's facts are never written and then
//! cut back: a probe's sink is dropped, and a trial's is dropped or added whole. What the check
//! said (errors, obligations, refused names, defaulted ints) rolls back to a `Mark`.

use super::resolved::Recorded;
use super::*;

/// How far what the checker said reached at one point. It covers no name facts: those of a
/// check that may be discarded are held apart in a `Trial`.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    pub(super) errors: usize,
    pub(super) obligations: usize,
    tys: usize,
    refused: usize,
    default_int: usize,
    assigning: Option<Span>,
}

/// A check whose output is held back until its caller decides: `commit` adds its name facts to
/// the body's and keeps what it said, `discard` drops both.
#[must_use = "a trial is committed or discarded"]
pub(super) struct Trial {
    pub(super) mark: Mark,
    facts: Recorded,
}

impl Infer<'_> {
    pub(super) fn mark(&self) -> Mark {
        Mark {
            errors: self.errors.len(),
            obligations: self.b.obligations.len(),
            tys: self.b.tys.end(),
            refused: self.b.refused_names.len(),
            default_int: self.b.default_int.len(),
            assigning: self.b.assigning,
        }
    }
    /// Drops everything the checker said since `mark`.
    fn rewind(&mut self, mark: Mark) {
        self.drop_made(mark);
        self.errors.truncate(mark.errors);
        self.b.obligations.truncate(mark.obligations);
        self.b.refused_names.truncate(mark.refused);
        self.b.default_int.truncate(mark.default_int);
        self.b.assigning = mark.assigning;
    }
    /// Drops what the checker said since `mark` and keeps what it resolved: for the parts of a
    /// form it refuses, whose errors come from the types the form would have given them.
    pub(super) fn unsay(&mut self, mark: Mark) {
        self.drop_made(mark);
        self.errors.truncate(mark.errors);
        self.b.obligations.truncate(mark.obligations);
        self.b.refused_names.truncate(mark.refused);
    }
    /// Marks each variable made since `mark` as a dropped check's: no tree the body keeps holds
    /// it, so `close` settles it silently.
    pub(super) fn drop_made(&mut self, mark: Mark) {
        (mark.tys..self.b.tys.end()).for_each(|x| self.b.tys[x].dropped = true);
    }
    /// Checks `e` for its names alone (editor/recovery.md): no tree keeps it, so what it makes
    /// settles silently.
    pub(super) fn expr_dropped(&mut self, e: &next::Expr) {
        let mark = self.mark();
        self.expr(e, None);
        self.drop_made(mark);
    }
    /// Says nothing more about the unknown name `n` in this body.
    pub(super) fn refuse_name(&mut self, n: &str) {
        if !self.b.refused_names.iter().any(|r| r == n) {
            self.b.refused_names.push(n.to_string());
        }
    }
    pub(super) fn erred_since(&self, mark: Mark) -> bool {
        self.errors.len() > mark.errors
    }
    /// Whether a bound owed since `mark` is on a known type no impl of its trait fits.
    pub(super) fn unmet_since(&self, mark: Mark) -> bool {
        (self.b.obligations[mark.obligations..].iter()).any(|(t, r, ..)| {
            let t = self.shallow(t);
            !matches!(t, Ty::Var(_))
                && !(self.impls().impls_of(r.tr)).any(|im| self.impls().fits_impl(im, &t).is_some())
        })
    }
    /// `f`'s answer, with its name facts in a sink of their own until the trial is decided.
    pub(super) fn trial<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Trial) {
        let mark = self.mark();
        let scratch = self.b.recorded.scratch();
        let body = std::mem::replace(&mut self.b.recorded, scratch);
        let answer = f(self);
        let facts = std::mem::replace(&mut self.b.recorded, body);
        (answer, Trial { mark, facts })
    }
    /// Keeps all `t` output: its name facts join the body's, after those recorded before it.
    pub(super) fn commit(&mut self, t: Trial) {
        self.b.recorded.append(t.facts);
    }
    /// Keeps what `t` said and those of its name facts whose token lies in a span `keep` takes:
    /// for a check that reads written syntax a kept check already read, whose facts for that
    /// syntax would be the same tokens again (each token resolves once).
    pub(super) fn commit_where(
        &mut self,
        t: Trial,
        keep: impl Fn(&cpl_base::ids::NodeRef) -> bool,
    ) {
        self.b.recorded.append_where(t.facts, keep);
    }
    /// Drops all `t` output: its name facts, never the body's, and what it said.
    pub(super) fn discard(&mut self, t: Trial) {
        self.rewind(t.mark);
    }
    /// `f`'s answer, with nothing it output kept.
    pub(super) fn probe<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let (answer, t) = self.trial(f);
        self.discard(t);
        answer
    }
}
