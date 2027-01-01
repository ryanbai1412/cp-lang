//! Place pairs: one name with a read and a `mut` form, both returning places, the call taking
//! the form its syntax asks for (R05.6.5); and the region a lender call opens on its place.
use super::cell::{InCell, Level, Step};
use super::index::unparen;
use super::probe::Trial;
use super::*;

/// How a `mut self` method's receiver is lent, not read as a value.
enum Lend {
    /// `a[i].pop()`: the cells the index lends.
    Index(next::IndexExpr),
    /// `s[i].key.take()`: a field path of the cell `s`'s `IndexedMut` lends.
    Cell(next::IndexExpr, Vec<(Step, Ty, Span)>),
    /// `r.last().push(x)`: the place a place pair's `mut` form lends.
    Paired(next::Expr),
}

impl Infer<'_> {
    /// The form of `m`'s place pair this call takes: the `mut` form where the call is written,
    /// the read form elsewhere (R05.6.5).
    pub(super) fn form_of(&self, m: FnId) -> FnId {
        let Some(other) = self.facts.place_pair(m) else {
            return m;
        };
        let writes = matches!(self.items.f(m).region, Some((true, _)));
        if writes == self.b.mode.allow_region {
            m
        } else {
            other
        }
    }
    /// `f` and its receiver as the form of `f`'s place pair the call takes (R05.6.5).
    pub(super) fn place_form(
        &mut self,
        f: FnRef,
        recv: Option<TArg>,
        span: Span,
    ) -> (FnRef, Option<TArg>) {
        let m = self.form_of(f.decl);
        if m == f.decl {
            return (f, recv);
        }
        let write = self.items.f(m).self_mode == SelfMode::Mut;
        let recv = match recv {
            Some(TArg::Value(e)) if write => Some(self.mut_recv(e, span)),
            Some(TArg::Mut(e)) if !write => Some(TArg::Value(e)),
            r => r,
        };
        (FnRef { decl: m, ..f }, recv)
    }
    /// The root and levels of place `x`, an index, a field path from an index (`s[i].f`) or a
    /// lender call (R05.6.5).
    pub(super) fn hoist_place(
        &mut self,
        x: &next::Expr,
        out: &mut Vec<TStmt>,
    ) -> Result<(TExpr, Vec<Level>), Cause> {
        if let next::Expr::Index(ix) = x {
            return self.hoist_indices(ix, out);
        }
        if let Some((ix, n)) = super::cell::cell_path(x) {
            let probe = self.probe(|cx| cx.expr_as_typed(x, None));
            let Some(fields) = super::cell::lent_fields(&probe, n) else {
                return Ok((self.place(x), Vec::new()));
            };
            return self.hoist_indices(&ix, out).map(|(root, mut keys)| {
                keys.push(Level {
                    fields,
                    keys: Vec::new(),
                });
                (root, keys)
            });
        }
        Ok((self.lender_root(x)?, Vec::new()))
    }
    /// Where `base.m()` lends its receiver to a `mut self` method `taker`: through the cells
    /// an index lends (`a[i].pop()`, R05.3.3) or the place a place pair's `mut` form lends
    /// (`r.last().push(x)`). `None` when `base` is read as a value, which keeps `trial`, its
    /// check as a value; `Some(Err(..))` with the cause when diagnosed. A lent receiver is checked again as a
    /// place, so `trial` is discarded.
    pub(super) fn lent_recv(
        &mut self,
        base: &next::Expr,
        recv: &TExpr,
        taker: Option<FnId>,
        trial: Trial,
        pre: &mut Vec<TStmt>,
    ) -> Option<Result<(TExpr, Vec<Level>), Cause>> {
        let Some(lend) = self.lending(base, recv, taker, &trial) else {
            self.commit(trial);
            return None;
        };
        self.discard(trial);
        Some(match lend {
            Lend::Index(ix) => self.hoist_indices(&ix, pre),
            Lend::Cell(ix, fields) => self.hoist_indices(&ix, pre).map(|(root, mut keys)| {
                keys.push(Level {
                    fields,
                    keys: Vec::new(),
                });
                (root, keys)
            }),
            Lend::Paired(base) => self.lender_root(&base).map(|root| (root, Vec::new())),
        })
    }
    /// How `base.m()` lends its receiver `recv`, checked as a value in `trial`, to `taker`;
    /// `None` when it is read as a value.
    fn lending(
        &self,
        base: &next::Expr,
        recv: &TExpr,
        taker: Option<FnId>,
        trial: &Trial,
    ) -> Option<Lend> {
        let m = taker?;
        if self.items.f(m).self_mode != SelfMode::Mut || self.erred_since(trial.mark) {
            return None;
        }
        let base = unparen(base.clone());
        if let next::Expr::Index(ix) = base {
            return self.view_source(recv).is_none().then_some(Lend::Index(ix));
        }
        // `s[i].key.take()`: a field of the cell `s`'s `IndexedMut` lends.
        let cell = super::cell::cell_path(&base).filter(|(ix, _)| ix.indices().next().is_some());
        if let Some((ix, n)) = cell {
            return Some(Lend::Cell(ix, super::cell::lent_fields(recv, n)?));
        }
        let paired =
            matches!(&recv.kind, TK::Call { f, .. } if self.facts.place_pair(f.decl).is_some());
        (paired && matches!(base, next::Expr::Call(_))).then_some(Lend::Paired(base))
    }
    /// Whether `e` calls a lender, so it names the place the lender lends (R05.6.5).
    pub(super) fn is_lender(&self, e: &TExpr) -> bool {
        matches!(&e.kind, TK::Call { f, .. } if matches!(self.items.f(f.decl).region, Some((true, _))))
    }
    /// `call` checked where its place is used (`r.last() += 1`, `mut r.last()`): the `mut` form
    /// of a place pair. `None` when it lends no place, said here.
    pub(super) fn lender_root(&mut self, call: &next::Expr) -> Result<TExpr, Cause> {
        let span = self.at(call);
        let mode = self.region_mode(true);
        let root = self.with_mode(mode, |cx| cx.expr(call, None));
        if self.is_error(&root.ty) || self.is_lender(&root) {
            return Ok(root);
        }
        let code = cpl_diag::codes::TYPE_MISMATCH;
        let text = "this call does not lend a place, so it cannot be assigned or lent `mut`";
        Err(self.fail(span, Msg::verdict(code, text)))
    }
    /// Lender call `call` used as a value, after `pre`: the place it lends, read while it is
    /// lent into a temporary (decision 757: without `mut`, `c.at(i)` is read).
    pub(super) fn read_lent(&mut self, mut pre: Vec<TStmt>, call: TExpr) -> TExpr {
        let span = call.span;
        let lender = |f: &FnRef| {
            let sub = Subst {
                tys: &f.targs,
                sets: &f.sets,
            };
            (self.items.f(f.decl).region.as_ref()).map(|(_, elem)| sub.ty(elem))
        };
        let elem = if let TK::Call { f, .. } = &call.kind {
            lender(f)
        } else {
            None
        };
        let Some(elem) = elem else {
            return Self::error_said(span, self.unsaid(span));
        };
        // A place that holds storage is read as a lend held through the binding's last use
        // (`place_of`): only a scalar is read into a temporary, so nothing is copied.
        if !scalar(&elem) && self.b.mode.held_read == Some(span) {
            return super::expr::block(pre, call);
        }
        if !scalar(&elem) {
            let TK::Call { f, .. } = &call.kind else {
                return Self::error_said(span, self.unsaid(span));
            };
            let name = self.items.f(f.decl).name.clone();
            return Self::error_said(span, self.fail(span, Unbuilt::GeneratorAsValue { name }));
        }
        let tmp = self.temp("$read", elem.clone());
        let read = TExpr {
            kind: TK::Var(tmp),
            ty: elem.clone(),
            span,
        };
        let unset = TExpr {
            kind: TK::Unset,
            ty: elem,
            span,
        };
        pre.push(TStmt::Let(tmp, unset));
        let into = read.clone();
        let assign: InCell<'_, Self> =
            Box::new(move |_, lent, out| out.push(TStmt::Assign(into, lent)));
        self.through_lender(call, span, &mut pre, assign);
        TExpr {
            kind: TK::Block(pre, Some(Box::new(read.clone()))),
            ty: read.ty.clone(),
            span,
        }
    }
    /// Runs `inner` on the place lender call `call` lends, inside the region it opens.
    pub(super) fn through_lender(
        &mut self,
        call: TExpr,
        span: Span,
        out: &mut Vec<TStmt>,
        inner: InCell<'_, Self>,
    ) {
        let at = call.span;
        let TK::Call { f, recv, args } = call.kind else {
            return inner(self, call, out);
        };
        let Some((true, elem)) = self.items.f(f.decl).region.clone() else {
            return;
        };
        let elem = Subst {
            tys: &f.targs,
            sets: &f.sets,
        }
        .ty(&elem);
        self.b.env.scopes.push(Default::default());
        let var = self.temp("$lent", elem.clone());
        let lent = TExpr {
            kind: TK::Var(var),
            ty: elem,
            span: at,
        };
        let mut body = Vec::new();
        inner(self, lent, &mut body);
        self.b.env.scopes.pop();
        let body = TExpr {
            kind: TK::Block(body, None),
            ty: Ty::Unit,
            span,
        };
        out.push(TStmt::Region {
            callee: Callee::Fn(f),
            recv,
            args,
            var,
            lend: true,
            bound: false,
            body,
        });
    }
}

/// An argument that names a place reached through a lend, an index, a field of one or a lender
/// call: that place, whether it is marked `mut`, and how many `!`s take its payload (decision 776).
pub(super) fn lent_index(a: &super::call::CallArg) -> Option<(next::Expr, bool, usize)> {
    let x = a.written()?;
    let marked = matches!(x, next::Expr::Mut(_));
    let mut inner = match x {
        next::Expr::Mut(m) => unparen(m.inner()?),
        x => unparen(x.clone()),
    };
    let mut unwraps = 0;
    while let next::Expr::Unwrap(u) = &inner {
        inner = unparen(u.inner()?);
        unwraps += 1;
    }
    let place = matches!(inner, next::Expr::Index(_) | next::Expr::Call(_))
        || super::cell::cell_path(&inner).is_some_and(|(ix, _)| ix.indices().next().is_some());
    place.then_some((inner, marked, unwraps))
}

/// Whether `t` is a scalar: a number, `Bool`, `Char` or `()`, which holds no storage.
pub(super) fn scalar(t: &Ty) -> bool {
    matches!(
        t,
        Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
    )
}
