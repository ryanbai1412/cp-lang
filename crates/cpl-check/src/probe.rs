//! Speculative checks: a probe checks a form, reads what it needs and leaves no trace in the
//! checker's output (editor/resolution.md §3). A probe, and a trial until it is decided, records
//! its name facts into a scratch sink of its own, so the body's facts are never written and then
//! cut back: a probe's sink is dropped, and a trial's is dropped or added whole. What the check
//! said (errors, obligations, refused names, defaulted ints) rolls back to a `Mark`.

use super::resolved::Recorded;
use super::solver::Undo;
use super::*;

/// How far what the checker said reached at one point. It covers no name facts: those of a
/// check that may be discarded are held apart in a `Trial`.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    pub(super) said: super::sink::Said,
    pub(super) obligations: usize,
    given: usize,
    tys: usize,
    refused: usize,
    default_int: usize,
    failed: usize,
    mode: Mode,
    undo: usize,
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
            said: self.sink.here(),
            obligations: self.b.close.obligations.len(),
            given: self.b.close.given.len(),
            tys: self.b.solver.tys.end(),
            refused: self.b.once.refused_names.len(),
            default_int: self.b.close.default_int.len(),
            failed: self.sink.failed_here(),
            mode: self.b.mode,
            undo: self.b.solver.undo.len(),
        }
    }
    /// Logs type variable `x` as it is before a write, inside a trial: `discard` puts it back.
    pub(super) fn log_var(&mut self, x: usize) {
        if self.b.solver.trials > 0 {
            let v = &self.b.solver.tys[x];
            let was = Undo::Var(x, v.solved.clone(), v.failed.clone());
            self.b.solver.undo.push(was);
        }
    }
    pub(super) fn log_set(&mut self, x: usize) {
        if self.b.solver.trials > 0 {
            let was = Undo::Set(x, self.b.solver.sets[x].clone());
            self.b.solver.undo.push(was);
        }
    }
    /// Puts back each write logged since `to`, newest first.
    fn roll_back(&mut self, to: usize) {
        while self.b.solver.undo.len() > to {
            match self.b.solver.undo.pop() {
                Some(Undo::Var(x, solved, failed)) => {
                    let v = &mut self.b.solver.tys[x];
                    (v.solved, v.failed) = (solved, failed);
                }
                Some(Undo::Set(x, was)) => self.b.solver.sets[x] = was,
                Some(Undo::ParamAdd(k, had)) => {
                    if let Some(ms) = self.sticky.body_adds.0.get_mut(&k) {
                        ms.truncate(had);
                    }
                }
                Some(Undo::GlobalAdd(k, had)) => {
                    if let Some(ms) = self.sticky.body_adds.1.get_mut(&k) {
                        ms.truncate(had);
                    }
                }
                Some(Undo::Decided(x)) => self.b.once.decided.forget(x),
                None => break,
            }
        }
    }
    /// Closes a trial; past the outermost one no write is put back, so none is logged.
    fn end_trial(&mut self) {
        self.b.solver.trials = self.b.solver.trials.saturating_sub(1);
        if self.b.solver.trials == 0 {
            self.b.solver.undo.clear();
        }
    }
    /// Drops everything the checker said since `mark`.
    fn rewind(&mut self, mark: Mark) {
        self.unsay(mark);
        self.b.close.default_int.truncate(mark.default_int);
        self.b.mode = mark.mode;
    }
    /// Drops what the checker said since `mark` and keeps what it resolved: for the parts of a
    /// form it refuses, whose errors come from the types the form would have given them.
    pub(super) fn unsay(&mut self, mark: Mark) {
        self.drop_made(mark);
        self.sink.rewind(mark.said);
        self.b.close.obligations.truncate(mark.obligations);
        self.b.close.given.truncate(mark.given);
        self.b.once.refused_names.truncate(mark.refused);
        // A failure whose diagnostic was unsaid is forgotten; another item's stays.
        for x in self.sink.forget_failed(mark.failed) {
            let unsaid = matches!(&self.b.solver.tys[x].failed, Some(Cause::Said(d))
                if d.layer == cpl_ty::ty::Layer::Body
                    && d.item == self.b.item
                    && d.k >= mark.said.k());
            if unsaid {
                self.b.solver.tys[x].failed = None;
            }
        }
    }
    /// Marks each variable made since `mark` as a dropped check's: no tree the body keeps holds
    /// it, so `close` settles it silently.
    pub(super) fn drop_made(&mut self, mark: Mark) {
        (mark.tys..self.b.solver.tys.end()).for_each(|x| self.b.solver.tys[x].dropped = true);
    }
    /// Checks `e` for its names alone (editor/recovery.md): no tree keeps it, so what it makes
    /// settles silently.
    pub(super) fn expr_dropped(&mut self, e: &next::Expr) {
        let mark = self.mark();
        self.expr(e, None);
        self.drop_made(mark);
    }
    /// Says nothing more about the unknown name `n` in this body: a use of it is `said`'s.
    pub(super) fn refuse_name(&mut self, n: &str, said: Cause) {
        if self.refused_cause(n).is_none() {
            cpl_base::ev!(
                self.log,
                Check,
                Debug,
                "name.refused",
                name = n,
                cause = format!("{said:?}")
            );
            self.b.once.refused_names.push((n.to_string(), said));
        }
    }
    /// Labels the diagnostic `said` names with a later use at `span` it explains (check.md 6.3).
    pub(super) fn also_used(&mut self, said: &Cause, span: Span) {
        if let Cause::Said(r) = said {
            (self.sink).also_at(r.k, self.b.item.at(span), "also used here");
        }
    }
    pub(super) fn refused_cause(&self, n: &str) -> Option<Cause> {
        (self.b.once.refused_names.iter())
            .find(|(r, _)| r == n)
            .map(|(_, c)| c.clone())
    }
    /// The cause of a bound said unmet inside `span`, the call being checked: that call
    /// is refused, as the call its bound fails.
    pub(super) fn unmet_within(&self, span: Span) -> Option<Cause> {
        let at = self.b.item.at(span);
        (self.b.once.unmet_said.iter())
            .filter(|((s, ..), _)| s.item == at.item)
            .filter(|((s, ..), _)| at.span.start <= s.span.start && s.span.end <= at.span.end)
            .min_by_key(|((s, ..), _)| (s.span.start, s.span.end))
            .map(|(_, c)| c.clone())
    }
    /// Whether a top-level domain no statement declared is left, other than one whose
    /// declaration was refused, and said, there.
    pub(super) fn undeclared_top_domain(&self) -> bool {
        let refused = |i: &DomId| {
            (self.doms.top_dom_name(i))
                .is_some_and(|n| self.refused_cause(self.items.text(n)).is_some())
        };
        (self.sticky.domains.iter()).any(|(i, d)| d.name.is_empty() && !refused(i))
    }
    pub(super) fn unmet(&mut self, t: &Ty, r: &TraitRef, span: SourceId, why: Origin) -> Cause {
        let said = self.miss(t, r, span.clone(), why);
        let key = (span, t.clone(), r.tr);
        self.b
            .once
            .unmet_said
            .entry(key)
            .or_insert_with(|| said.clone());
        said
    }
    /// `N` is bound to the error `said`: no later use of it says more.
    pub(super) fn domain_refused(&mut self, name: &str, said: Cause) -> Cause {
        let sym = self.b.env.syms.intern(self.syms, name);
        self.b.env.doms.insert(sym, Ty::Error(said.clone()));
        self.refuse_name(name, said.clone());
        said
    }
    pub(super) fn erred_since(&self, mark: Mark) -> bool {
        self.sink.said_since(mark.said)
    }
    /// Whether a bound owed since `mark` is on a known type no impl of its trait fits.
    pub(super) fn unmet_since(&self, mark: Mark) -> bool {
        (self.b.close.obligations[mark.obligations..].iter()).any(|(t, r, _, why)| {
            let t = self.shallow_ref(t);
            *why != Origin::Fields
                && !matches!(t, Ty::Var(_))
                && !(self.impls().impls_fitting(r.tr, t))
                    .any(|im| self.impls().fits_impl(im, t).is_some())
        })
    }
    /// `f`'s answer, with its name facts in a sink of their own until the trial is decided.
    pub(super) fn trial<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Trial) {
        let mark = self.mark();
        self.b.solver.trials += 1;
        let scratch = self.b.recorded.scratch();
        let body = std::mem::replace(&mut self.b.recorded, scratch);
        let answer = f(self);
        let facts = std::mem::replace(&mut self.b.recorded, body);
        (answer, Trial { mark, facts })
    }
    /// Keeps all `t` output: its name facts join the body's, after those recorded before it.
    pub(super) fn commit(&mut self, t: Trial) {
        self.b.recorded.append(t.facts);
        self.end_trial();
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
        self.end_trial();
    }
    /// Drops all `t` output: its name facts, never the body's, what it said and the variables
    /// it solved.
    pub(super) fn discard(&mut self, t: Trial) {
        self.roll_back(t.mark.undo);
        self.rewind(t.mark);
        self.end_trial();
    }
    /// The arguments of a call on the error `recv`, checked for their names alone: what they
    /// would say lacks the parameter types the error hides, and a lambda among them takes its
    /// parameters as the error.
    pub(super) fn args_on_error(&mut self, recv: &Ty, args: &[super::call::CallArg]) {
        let mark = self.mark();
        for a in args {
            self.arg_expr(a, Some(recv));
        }
        self.unsay(mark);
    }
    /// What the checked arguments of a call on an error leave open is that error's.
    pub(super) fn fail_args(&mut self, args: &[TArg], cause: &Cause) {
        for a in args {
            let (TArg::Value(a) | TArg::Mut(a)) = a;
            self.fail_open(&a.ty, cause);
        }
    }
    /// The current mode, with the one call that may be a generator or a lender allowed when `on`.
    pub(super) fn region_mode(&self, on: bool) -> Mode {
        Mode {
            allow_region: on,
            ..self.b.mode
        }
    }
    /// The current mode, with no view filling the value when `grown`: the callee may grow it.
    pub(super) fn view_mode(&self, grown: bool) -> Mode {
        Mode {
            no_view: grown,
            ..self.b.mode
        }
    }
    /// The current mode, with sets of values meeting in one place joined when `on`.
    pub(super) fn join_mode(&self, on: bool) -> Mode {
        Mode {
            joining: on,
            ..self.b.mode
        }
    }
    /// `f`'s answer, checked under `mode`; the mode before it is restored after.
    pub(super) fn with_mode<T>(&mut self, mode: Mode, f: impl FnOnce(&mut Self) -> T) -> T {
        let was = std::mem::replace(&mut self.b.mode, mode);
        let answer = f(self);
        self.b.mode = was;
        answer
    }
    /// `f` checked for its name facts alone: what it said and the variables it solved are
    /// dropped.
    pub(super) fn names_only(&mut self, f: impl FnOnce(&mut Self)) {
        let ((), Trial { mark, facts }) = self.trial(f);
        let none = self.b.recorded.scratch();
        self.discard(Trial { mark, facts: none });
        self.b.recorded.append(facts);
    }
    /// `f`'s answer, with nothing it output kept.
    pub(super) fn probe<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let (answer, t) = self.trial(f);
        self.discard(t);
        answer
    }
}
