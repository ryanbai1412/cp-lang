//! Place pairs: one name with a read and a `mut` form, both returning places, the call taking
//! the form its syntax asks for (R05.6.5); and the region a lender call opens on its place.
use super::cell::{InCell, Level};
use super::index::unparen;
use super::probe::Trial;
use super::*;

/// A receiver call can select the other form of a place pair.
pub(super) fn may_lend(base: &next::Expr) -> bool {
    matches!(unparen(base.clone()), next::Expr::Call(_)) || projected_call(base).is_some()
}

impl Infer<'_> {
    /// The first argument of an extension called by name can itself be a
    /// lender, just like the receiver in method syntax (R05.6.5).
    pub(super) fn free_receiver(
        &mut self,
        f: FnRef,
        st: Ty,
        first: &super::call::CallArg,
        args: &[super::call::CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let fd = self.items.f(f.decl);
        let apply = |cx: &mut Self, e| {
            let e = cx.coerce_recv(f.decl, e, &st, false);
            let recv = cx.recv_arg(f.decl, e, span);
            cx.call_fn(f, Some(recv), args, span, want)
        };
        if fd.self_mode == SelfMode::Mut {
            if let Some((call @ next::Expr::Call(_), marked, 0)) = lent_index(first) {
                let at = self.at(&call);
                let (root, trial) = self.trial(|cx| cx.lender_root(&call));
                if let Ok(root) = root {
                    self.commit(trial);
                    self.require_mut(first, marked, at);
                    return self.on_lent_receiver(
                        Ok((root, Vec::new())),
                        Vec::new(),
                        at,
                        span,
                        apply,
                    );
                }
                self.discard(trial);
            }
        }
        let e = self.sequence_arg(fd, first, &st);
        apply(self, e)
    }

    /// `base.name` once `base` is known to be a value. `typed` says its
    /// name facts are already recorded, as for `P.mk` of a struct `P`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn member_of(
        &mut self,
        base: &next::Expr,
        typed: bool,
        name: super::member::Called<'_>,
        call: Option<&[super::call::CallArg]>,
        span: Span,
        want: Option<&Ty>,
        written_targs: &[Ty],
    ) -> TExpr {
        // A `for` walks `base.name`, not `base`. A plain receiver can
        // commit its name facts directly and needs just one member lookup.
        let walk = std::mem::take(&mut self.b.mode.allow_region);
        let check = |cx: &mut Self| match typed {
            true => cx.unrecorded(|cx| cx.expr(base, None)),
            false => cx.expr(base, None),
        };
        let (recv, trial) = if walk || may_lend(base) {
            let (recv, trial) = self.trial(check);
            (recv, Some(trial))
        } else {
            (check(self), None)
        };
        self.b.mode.allow_region = walk;
        self.habit_call(base, name, call, &recv, span);
        if let Some(trial) = trial {
            if walk && self.nested_lender(&recv, name, call, span) {
                let root = self.lender_receiver(base, trial, span);
                return self.member_on(root, name, call, span, want, written_targs);
            }
            let taker = self.receiver_method(&recv.ty, name);
            if let Some(lent) = self.lent_recv(base, &recv, taker, trial, call.map(|_| name)) {
                return self.on_lent_receiver(lent, Vec::new(), self.at(base), span, |cx, cell| {
                    cx.member_on(cell, name, call, span, want, written_targs)
                });
            }
        }
        let from = self.names_len().0;
        let out = self.member_on(recv, name, call, span, want, written_targs);
        if self.recording() && matches!(out.ty, Ty::Error(_)) {
            self.primitive_fallback(from, base, name);
        }
        out
    }

    pub(super) fn on_lent_receiver(
        &mut self,
        lent: Result<(TExpr, Vec<Level>), Cause>,
        mut pre: Vec<TStmt>,
        at: Span,
        span: Span,
        apply: impl FnOnce(&mut Self, TExpr) -> TExpr,
    ) -> TExpr {
        let (root, keys) = match lent {
            Ok(lent) => lent,
            Err(said) => return Self::error_said(span, said),
        };
        let mut got = None;
        let inner: super::cell::InCell<'_, Self> = Box::new(|this, cell, body| {
            let v = apply(this, cell);
            let ty = v.ty.clone();
            let tmp = (!matches!(this.shallow_ref(&ty), Ty::Unit))
                .then(|| this.temp("$lent", ty.clone()));
            body.push(match tmp {
                Some(t) => TStmt::Assign(
                    TExpr {
                        kind: TK::Var(t),
                        ty: ty.clone(),
                        span,
                    },
                    v,
                ),
                None => TStmt::Expr(v),
            });
            got = Some((tmp, ty));
        });
        let here = pre.len();
        self.through_cell(root, keys, at, &mut pre, inner);
        let v = match got {
            Some((Some(t), ty)) => {
                let unset = TExpr {
                    kind: TK::Unset,
                    ty: ty.clone(),
                    span,
                };
                pre.insert(here, TStmt::Let(t, unset));
                TExpr {
                    kind: TK::Var(t),
                    ty,
                    span,
                }
            }
            Some((None, _)) | None => TExpr {
                kind: TK::Unit,
                ty: Ty::Unit,
                span,
            },
        };
        super::expr::block(pre, v)
    }

    pub(super) fn writes_place(&self, span: Span) -> bool {
        self.b.mode.allow_region || self.b.mode.projected_write == Some(span)
    }
    /// The form of `m`'s place pair this call takes: the `mut` form where the call is written,
    /// the read form elsewhere (R05.6.5).
    pub(super) fn form_of(&self, m: FnId, span: Span) -> FnId {
        let Some(other) = self.facts.place_pair(m) else {
            return m;
        };
        let writes = matches!(self.items.f(m).region, Some((true, _)));
        if writes == self.writes_place(span) {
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
        let m = self.form_of(f.decl, span);
        if m == f.decl {
            return (f, recv);
        }
        let write = self.items.f(m).self_mode == SelfMode::Mut;
        let recv = match recv {
            Some(TArg::Value(_, e)) if write => Some(self.mut_recv(e, span)),
            Some(TArg::Mut(e)) if !write => Some(TArg::read(e)),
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
        if projected_call(x).is_some() {
            return Ok(self
                .projected_lender(x)
                .unwrap_or_else(|| (self.place(x), Vec::new())));
        }
        Ok((self.lender_root(x)?, Vec::new()))
    }
    /// Select the mutable form of a receiver call or a projection of it.
    pub(super) fn lent_recv(
        &mut self,
        base: &next::Expr,
        recv: &TExpr,
        taker: Option<FnId>,
        trial: Trial,
        method: Option<super::resolved::Called<'_>>,
    ) -> Option<Result<(TExpr, Vec<Level>), Cause>> {
        if let Some(name) = method {
            // A lender without a read twin may have failed as a value.
            // Resolve the method against the actual lent type before retrying.
            if matches!(base, next::Expr::Call(_)) && self.is_error(&recv.ty) {
                let writes = self.probe(|cx| {
                    let root = cx.lender_root(base).ok()?;
                    let ty = cx.lent_type(&root)?;
                    let m = cx.receiver_method(&ty, name)?;
                    Some(cx.items.f(m).self_mode == SelfMode::Mut)
                });
                if writes == Some(true) {
                    self.discard(trial);
                    return Some(self.lender_root(base).map(|root| (root, Vec::new())));
                }
            }
            if self.writes_projection(base, recv, taker, name) {
                self.discard(trial);
                return Some(
                    self.projected_lender(base)
                        .ok_or_else(|| self.unsaid(self.at(base))),
                );
            }
        }
        let call = unparen(base.clone());
        if matches!(call, next::Expr::Call(_))
            && taker.is_some_and(|m| self.items.f(m).self_mode == SelfMode::Mut)
            && !self.erred_since(trial.mark)
            && self.paired_read(recv)
        {
            self.discard(trial);
            return Some(self.lender_root(&call).map(|root| (root, Vec::new())));
        }
        self.commit(trial);
        None
    }

    pub(super) fn assigned_lender(&mut self, target: &next::Expr) -> Result<TExpr, Cause> {
        let mode = Mode {
            projected_write: Some(self.at(target)),
            ..self.b.mode
        };
        self.with_mode(mode, |cx| cx.lender_root(target))
    }

    /// A second lending method needs the first loan to stay open until
    /// both methods finish. Keep both calls for through_lender.
    pub(super) fn nested_lender(
        &self,
        recv: &TExpr,
        name: super::resolved::Called<'_>,
        args: Option<&[super::call::CallArg]>,
        span: Span,
    ) -> bool {
        if !self.paired_read(recv) {
            return false;
        }
        let Some(decls::Member::Method(m, ..)) =
            self.member_called(&self.recv_ty(&recv.ty), name.sym, args, span)
        else {
            return false;
        };
        matches!(self.items.f(self.form_of(m, span)).region, Some((true, _)))
    }

    pub(super) fn lender_receiver(&mut self, base: &next::Expr, trial: Trial, span: Span) -> TExpr {
        // Discard restores the mode of the receiver trial, where only
        // the receiver was read. The enclosing call still lends a place.
        self.discard(trial);
        self.b.mode.allow_region = true;
        let source = if self.b.mode.projected_write == Some(span) {
            self.assigned_lender(base)
        } else {
            self.lender_root(base)
        };
        let mut root = match source {
            Ok(root) => root,
            Err(said) => return Self::error_said(span, said),
        };
        if let Some(elem) = self.lent_type(&root) {
            root.ty = elem;
        }
        root
    }

    fn paired_read(&self, call: &TExpr) -> bool {
        let TK::Call { f, recv, .. } = &call.kind else {
            return false;
        };
        if self.facts.place_pair(f.decl).is_some() {
            return true;
        }
        let Some(TArg::Value(_, source)) = recv.as_deref() else {
            return false;
        };
        let name = self.syms.get(&self.items.f(f.decl).name);
        let read = name.and_then(|n| self.index_pair(&self.recv_ty(&source.ty), n, None, false));
        matches!(read, Some(decls::Member::Method(m, ..)) if m == f.decl)
    }
    /// A place pair already gave the receiver its read type. Only a
    /// mutable-only lender needs a second lookup to see the method.
    fn writes_projection(
        &mut self,
        base: &next::Expr,
        recv: &TExpr,
        taker: Option<FnId>,
        name: super::resolved::Called<'_>,
    ) -> bool {
        let Some((call, n)) = projected_call(base) else {
            return false;
        };
        if !self.is_error(&recv.ty) {
            let root = recv.projection_root();
            return root.span == self.at(&call)
                && self.paired_read(root)
                && super::cell::lent_fields(recv, n).is_some()
                && taker.is_some_and(|m| self.items.f(m).self_mode == SelfMode::Mut);
        }
        self.probe(|cx| {
            let Some((_, levels)) = cx.projected_lender(base) else {
                return false;
            };
            levels
                .last()
                .and_then(|level| level.fields.last())
                .and_then(|(_, ty, _)| cx.receiver_method(ty, name))
                .is_some_and(|m| cx.items.f(m).self_mode == SelfMode::Mut)
        })
    }

    /// Resolve the field path with the call held in place. Only a lender
    /// opens a region. Ordinary calls keep their normal value semantics.
    pub(super) fn projected_lender(&mut self, place: &next::Expr) -> Option<(TExpr, Vec<Level>)> {
        let (base, n) = projected_call(place)?;
        let mode = Mode {
            held_read: Some(self.at(&base)),
            projected_write: Some(self.at(&base)),
            ..self.b.mode
        };
        let (path, trial) = self.trial(|cx| cx.with_mode(mode, |cx| cx.expr_as_typed(place, None)));
        let root = path.projection_root();
        if self.is_lender(root) && root.span == self.at(&base) {
            if let Some(fields) = super::cell::lent_fields(&path, n) {
                self.commit(trial);
                return Some((
                    root.clone(),
                    vec![Level {
                        fields,
                        keys: Vec::new(),
                    }],
                ));
            }
        }
        self.discard(trial);
        None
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
    pub(super) fn lent_type(&self, call: &TExpr) -> Option<Ty> {
        let TK::Call { f, .. } = &call.kind else {
            return None;
        };
        let (_, elem) = self.items.f(f.decl).region.as_ref()?;
        Some(
            Subst {
                tys: &f.targs,
                sets: &f.sets,
            }
            .ty(elem),
        )
    }
    /// Lender call `call` used as a value, after `pre`: the place it lends, read while it is
    /// lent into a temporary (decision 757: without `mut`, `c.at(i)` is read).
    pub(super) fn read_lent(&mut self, mut pre: Vec<TStmt>, call: TExpr) -> TExpr {
        let span = call.span;
        let Some(elem) = self.lent_type(&call) else {
            return Self::error_said(span, self.unsaid(span));
        };
        // A place that holds storage is read as a lend held through the binding's last use
        // (`place_of`): only a scalar is read into a temporary, so nothing is copied.
        if !scalar(&elem) && self.b.mode.held_read == Some(span) {
            return super::expr::block(pre, TExpr { ty: elem, ..call });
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
        let Some(elem) = self.lent_type(&call) else {
            return inner(self, call, out);
        };
        let TK::Call { f, recv, args } = call.kind else {
            return inner(self, call, out);
        };
        // Open the outer loan first and use its cell as the next receiver.
        let recv = if let Some(receiver) = recv {
            match *receiver {
                TArg::Mut(root) if self.is_lender(&root) => {
                    return self.through_lender(
                        root,
                        span,
                        out,
                        Box::new(move |cx, cell, out| {
                            let recv = Some(Box::new(TArg::Mut(cell)));
                            let nested = TExpr {
                                kind: TK::Call { f, recv, args },
                                ..call
                            };
                            cx.through_lender(nested, span, out, inner);
                        }),
                    )
                }
                TArg::Value(_, _) | TArg::Mut(_) => Some(receiver),
            }
        } else {
            None
        };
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

fn projected_call(place: &next::Expr) -> Option<(next::Expr, usize)> {
    super::cell::projection(place).filter(|(e, _)| matches!(e, next::Expr::Call(_)))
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
        || projected_call(&inner).is_some()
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
