//! Speculative checks: a probe checks a form, reads what it needs and leaves no trace in the
//! checker's output (editor/resolution.md §3). A probe, and a trial until it is decided, records
//! its name facts into a scratch sink of its own, so the body's facts are never written and then
//! cut back: a probe's sink is dropped, and a trial's is dropped or added whole. What the check
//! said (errors, obligations, refused names, defaulted ints) rolls back to a `Mark`.

use super::resolved::Recorded;
use super::solver::Checkpoint;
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
    unmet: usize,
    default_int: usize,
    failed: usize,
    mode: Mode,
}

/// A check whose output is held back until its caller decides: `commit` adds its name facts to
/// the body's and keeps what it said, `discard` drops both.
#[must_use = "a trial is committed or discarded"]
pub(super) struct Trial {
    pub(super) mark: Mark,
    facts: Recorded,
    point: Checkpoint,
}

impl Infer<'_> {
    pub(super) fn mark(&self) -> Mark {
        Mark {
            said: self.sink.here(),
            obligations: self.b.close.obligations.len(),
            given: self.b.close.given.len(),
            tys: self.b.solver.tys.end(),
            refused: self.b.once.refused_names.len(),
            unmet: self.b.once.unmet_said.len(),
            default_int: self.b.close.default_int.len(),
            failed: self.sink.failed_here(),
            mode: self.b.mode,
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
        self.b.once.unmet_said.truncate(mark.unmet);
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
        self.b.once.first_unmet(&self.b.item.at(span), |_| true)
    }
    /// Whether a top-level domain no statement declared is left, other than one whose
    /// declaration was refused, and said, there.
    /// Tool roots omit the solution's runtime declarations, including
    /// domains whose bounds come from its input.
    pub(super) fn undeclared_top_domain(&self, left_out: impl Fn(&ItemId) -> bool) -> bool {
        let refused = |i: &DomId| {
            (self.doms.top_dom_name(i))
                .is_some_and(|n| self.refused_cause(self.items.text(n)).is_some())
        };
        (self.sticky.domains.iter())
            .any(|(i, d)| d.name.is_empty() && !left_out(&i.item) && !refused(i))
    }
    pub(super) fn unmet(&mut self, t: &Ty, r: &TraitRef, span: SourceId, why: Origin) -> Cause {
        let said = self.miss(t, r, span.clone(), why);
        self.b.once.remember_unmet(span, t, r.tr, &said);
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
    /// Check a candidate counted domain and only the bounds its expression owes.
    pub(super) fn domain_trial(&mut self, def: &next::Expr) -> ((TExpr, bool), Trial) {
        // Member lookup can solve and remove pending bounds. Keep earlier
        // obligations outside this trial so discard restores the original queue.
        self.trial(|cx| {
            let mut earlier = std::mem::take(&mut cx.b.close.obligations);
            let v = cx.expr_as_typed(def, None);
            let unmet = cx.has_unmet_bound();
            earlier.append(&mut cx.b.close.obligations);
            cx.b.close.obligations = earlier;
            (v, unmet)
        })
    }

    /// Whether a pending bound is on a known type no impl of its trait fits.
    fn has_unmet_bound(&self) -> bool {
        self.b.close.obligations.iter().any(|(t, r, _, why)| {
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
        let point = self.b.solver.begin();
        let scratch = self.b.recorded.scratch();
        let body = std::mem::replace(&mut self.b.recorded, scratch);
        let answer = f(self);
        let facts = std::mem::replace(&mut self.b.recorded, body);
        (answer, Trial { mark, facts, point })
    }
    /// Keeps all `t` output: its name facts join the body's, after those recorded before it.
    pub(super) fn commit(&mut self, t: Trial) {
        self.b.recorded.append(t.facts);
        self.b.solver.commit(t.point);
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
        self.b.solver.commit(t.point);
    }
    /// Drops all `t` output: its name facts, never the body's, what it said and the variables
    /// it solved.
    pub(super) fn discard(&mut self, t: Trial) {
        self.b.solver.rollback(t.point);
        self.rewind(t.mark);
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
            self.fail_open(&a.expr().ty, cause);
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
        let ((), Trial { mark, facts, point }) = self.trial(f);
        let none = self.b.recorded.scratch();
        self.discard(Trial {
            mark,
            facts: none,
            point,
        });
        self.b.recorded.append(facts);
    }
    /// `f`'s answer, with nothing it output kept.
    pub(super) fn probe<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let locals = self.b.env.locals.len();
        let globals = self.tops.globals.len();
        let (answer, t) = self.trial(f);
        // A probe can bind a default lambda while checking a computed key.
        // No tree or name facts keep those bindings. Preserve slot numbers,
        // but drop their types before rolling back the solutions they use.
        for slot in self
            .b
            .env
            .locals
            .iter_mut()
            .skip(locals)
            .chain(self.tops.globals.iter_mut().skip(globals))
        {
            slot.ty = Ty::Unit;
        }
        self.discard(t);
        answer
    }
}

pub(super) struct Unmet {
    at: SourceId,
    pub(super) root: Ty,
    pub(super) tr: TraitId,
    cause: Cause,
}

impl Once {
    /// Earliest contained site, then first reported bound at that site.
    /// A call can fail several bounds at exactly the same span.
    pub(super) fn first_unmet(
        &self,
        at: &SourceId,
        accepts: impl Fn(&Unmet) -> bool,
    ) -> Option<Cause> {
        self.unmet_said
            .iter()
            .filter(|u| u.at.item == at.item)
            .filter(|u| at.span.start <= u.at.span.start && u.at.span.end <= at.span.end)
            .filter(|u| accepts(u))
            .min_by_key(|u| (u.at.span.start, u.at.span.end))
            .map(|u| u.cause.clone())
    }

    pub(super) fn remember_unmet(&mut self, at: SourceId, root: &Ty, tr: TraitId, cause: &Cause) {
        if self
            .unmet_said
            .iter()
            .any(|u| u.at == at && u.root == *root && u.tr == tr)
        {
            return;
        }
        self.unmet_said.push(Unmet {
            at,
            root: root.clone(),
            tr,
            cause: cause.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_base::ids::{FileId, ItemNo};
    use cpl_ty::ty::{DiagRef, Layer};

    #[test]
    fn same_site_bound_failures_follow_report_order() {
        let item = ItemId::file(FileId::new("bounds.cp"), "program".into());
        let at = item.at(Span::new(3, 9));
        let mut once = Once::default();
        for (k, tr) in [(0, 9), (1, 2), (2, 9)] {
            let cause = Cause::Said(DiagRef {
                item: item.clone(),
                layer: Layer::Body,
                k,
            });
            once.remember_unmet(at.clone(), &Ty::Int, TraitId(ItemNo(tr)), &cause);
        }
        assert_eq!(once.unmet_said.len(), 2);
        let first = once.first_unmet(&at, |_| true);
        assert!(matches!(first, Some(Cause::Said(DiagRef { k: 0, .. }))));
        let specific = once.first_unmet(&at, |u| u.tr == TraitId(ItemNo(2)));
        assert!(matches!(specific, Some(Cause::Said(DiagRef { k: 1, .. }))));
    }
}
