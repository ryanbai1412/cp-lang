//! A body's type variables: each is made with the place and the reason it stands for, and
//! remembers a failure met while it was open, for `close` to read (check.md 4.2).

use super::*;

impl Infer<'_> {
    /// A fresh type variable standing for `kind` at `span`.
    pub(super) fn new_ty(&mut self, kind: VarKind, span: Span) -> Ty {
        let at = self.b.item.at(span);
        self.new_ty_at(kind, at)
    }
    /// `new_ty` at a place already made.
    pub(super) fn new_ty_at(&mut self, kind: VarKind, at: SourceId) -> Ty {
        let origin = VarOrigin { at, kind };
        Ty::Var(self.b.solver.tys.push(TyVar {
            solved: None,
            origin,
            failed: None,
            dropped: false,
        }))
    }
    /// Fresh variables for `g`'s type arguments `from..from + n`.
    pub(super) fn new_targs(&mut self, g: Generic, from: usize, n: usize, span: Span) -> Vec<Ty> {
        (from..from + n)
            .map(|k| self.new_ty(VarKind::TypeArg(g, k), span))
            .collect()
    }
    /// `ret`, the result `f` declares at `at`, as its own body reads it: each `_` the body
    /// fixes a variable (R02.9.3).
    pub(super) fn own_ret(&mut self, f: FnId, ret: Ty, at: &SourceId) -> Ty {
        if self.facts.ret_hole(f) && !unify::ground(&ret) {
            self.open_holes(&ret, at)
        } else {
            ret
        }
    }

    /// Remembers on open variable `x` that a type it was compared with had failed.
    pub(super) fn fail_var(&mut self, x: usize, cause: Cause) {
        self.own_var(x);
        self.log_var(x);
        if self.b.solver.tys[x].failed.is_none() {
            self.sink.failed(x);
        }
        self.b.solver.tys[x].failed.get_or_insert(cause);
        self.trace_var("var.failed", x);
    }
    /// Each variable still open in `t` remembers a failure.
    pub(super) fn fail_open(&mut self, t: &Ty, cause: &Cause) {
        let mut open = Vec::new();
        self.open_vars(t, &mut open);
        open.into_iter()
            .for_each(|x| self.fail_var(x, cause.clone()));
    }
    /// The variables still open in `t`, in the parts a bound looks through: a lowering-only
    /// `Lent`, a closure's own type and a walk's field hold none a body made.
    pub(super) fn open_vars(&self, t: &Ty, out: &mut Vec<usize>) {
        match self.shallow(t) {
            Ty::Var(x) => out.push(x),
            Ty::Raw(e) | Ty::Ref(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => self.open_vars(&e, out),
            Ty::Lends(e) => self.open_vars(&e, out),
            Ty::Struct(_, ts, _) => ts.iter().for_each(|t| self.open_vars(t, out)),
            Ty::Fn(ps, r, _) => {
                ps.iter().for_each(|t| self.open_vars(t, out));
                self.open_vars(&r, out);
            }
            Ty::Int | Ty::Range(..) | Ty::RangeOf(_) | Ty::AnyRange(_) | Ty::RangeEnds { .. } => {}
            Ty::Const(_) | Ty::Bool | Ty::Char | Ty::U64 | Ty::I128 | Ty::F64 | Ty::Unit => {}
            Ty::Lent(_) | Ty::Clo(_) | Ty::Param(_) | Ty::Dom(_) => {}
            Ty::Field(..) | Ty::Walked(..) => {}
            Ty::Error(_) | Ty::Hole => {}
        }
    }
    /// How many of the body's own variables are still open: none from `close` to the end of
    /// the body's check, or the checker has a bug (`check.no-open-after-close`). Only the
    /// editor's offers, made last, probe with variables of their own.
    pub(super) fn open_own(&self) -> usize {
        let own = |x: usize| !self.b.solver.tys.foreign(x);
        (0..self.b.solver.tys.end())
            .filter(|&x| own(x))
            .filter(|&x| matches!(self.shallow_var(&Ty::Var(x)), Ty::Var(r) if own(r)))
            .count()
    }
}
