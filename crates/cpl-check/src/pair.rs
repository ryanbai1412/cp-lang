//! Place pairs: one name with a read and a `mut` form, both returning places, the call taking
//! the form its syntax asks for (R05.6.5); and the region a lender call opens on its place.
use super::call::CallArg;
use super::cell::{InCell, Level};
use super::index::unparen;
use super::*;

/// While checking the base of a method, a place pair in that base needs
/// the method's receiver mode before it checks arguments and defaults.
/// Keep the enclosing uses in order for chains like `p.row().last().push(x)`.
pub(super) struct ReceiverUse {
    root: Span,
    projections: Vec<Option<Sym>>,
    method: Sym,
    args: Vec<CallArg>,
    written: Vec<Ty>,
    span: Span,
    write: bool,
}

impl Infer<'_> {
    /// The first argument of an extension called by name can itself be a
    /// lender, just like the receiver in method syntax (R05.6.5).
    pub(super) fn free_receiver(
        &mut self,
        f: FnRef,
        st: Ty,
        first: &CallArg,
        args: &[CallArg],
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
                let root = self.lender_as_receiver(at, |cx| cx.expr(&call, None));
                if self.is_lender(&root) {
                    self.require_mut(first, marked, at);
                }
                return apply(self, root);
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
        call: Option<&[CallArg]>,
        span: Span,
        want: Option<&Ty>,
        written_targs: &[Ty],
    ) -> TExpr {
        // A `for` walks the outer call. Its base is an ordinary expression.
        let use_site =
            call.and_then(|args| self.receiver_use(base, name.sym?, args, written_targs, span));
        let pushed = use_site.is_some();
        self.b.env.place.receivers.extend(use_site);
        let recv = self.with_mode(self.region_mode(false), |cx| {
            if typed {
                cx.unrecorded(|cx| cx.expr(base, None))
            } else {
                cx.expr(base, None)
            }
        });
        if pushed {
            self.b.env.place.receivers.pop();
        }
        self.habit_call(base, name, call, &recv, span);
        let from = self.names_len().0;
        let out = self.member_on(recv, name, call, span, want, written_targs);
        if self.recording() && matches!(out.ty, Ty::Error(_)) {
            self.primitive_fallback(from, base, name);
        }
        out
    }

    fn receiver_use(
        &self,
        base: &next::Expr,
        method: Sym,
        args: &[CallArg],
        written: &[Ty],
        span: Span,
    ) -> Option<ReceiverUse> {
        let mut at = unparen(base.clone());
        let mut projections = Vec::new();
        loop {
            if let next::Expr::Field(f) = &at {
                projections.push(Some(self.syms.get(f.name()?.text())?));
                at = unparen(f.base()?);
            } else if let next::Expr::Unwrap(u) = &at {
                projections.push(None);
                at = unparen(u.inner()?);
            } else {
                break;
            }
        }
        matches!(at, next::Expr::Call(_)).then(|| ReceiverUse {
            root: self.at(&at),
            projections,
            method,
            args: args.to_vec(),
            written: written.to_vec(),
            span,
            write: self.writes_place(span),
        })
    }

    /// Check the call as a place, then use the lent element's type
    /// when looking up the next method. The call opens in through_lender.
    pub(super) fn lender_as_receiver(
        &mut self,
        span: Span,
        check: impl FnOnce(&mut Self) -> TExpr,
    ) -> TExpr {
        let mut mode = self.region_mode(true);
        if mode.projected_write.is_some() {
            mode.projected_write = Some(span);
        }
        let mut call = self.with_mode(mode, check);
        if self.is_lender(&call) {
            if let Some(elem) = self.lent_type(&call) {
                call.ty = elem;
            }
        }
        call
    }

    /// Select a method before checking its arguments. In particular the
    /// two forms can supply different defaults for the same label.
    pub(super) fn receiver_form(
        &self,
        ty: &Ty,
        method: (FnId, Vec<Ty>, Vec<SetTy>),
        written: &[Ty],
        span: Span,
    ) -> (FnId, Vec<Ty>, Vec<SetTy>, bool) {
        let (m, ts, ss) = method;
        let ordinary = self.form_of(m, span);
        let mut uses = self.b.env.place.receivers.iter().rev();
        let Some(site) = uses.next().filter(|site| site.root == span) else {
            return (ordinary, ts, ss, false);
        };
        let fd = self.items.f(m);
        let indexed = self.index_pair(ty, Sym::of(&fd.name), None, true);
        let write = if let Some(decls::Member::Method(id, ..)) = &indexed {
            Some(*id)
        } else if matches!(fd.region, Some((true, _))) {
            Some(m)
        } else {
            self.facts.place_pair(m)
        };
        let Some(write) = write else {
            return (ordinary, ts, ss, false);
        };
        let mut given = ts.clone();
        given.extend_from_slice(written);
        let result = self.place_result(m, given, &ss);
        if !self.needs_mut_receiver(result, site, uses) {
            return (ordinary, ts, ss, false);
        }
        if let Some(decls::Member::Method(id, types, sets)) = indexed {
            return (id, types, sets, true);
        }
        (write, ts, ss, true)
    }

    /// Only receiver and explicit type arguments are available before
    /// argument checking. Keep method parameters symbolic until then.
    fn place_result(&self, method: FnId, mut types: Vec<Ty>, sets: &[SetTy]) -> Ty {
        let fd = self.items.f(method);
        types.extend((types.len()..fd.generics.len()).map(Ty::Param));
        let result = fd.region.as_ref().map_or(&fd.ret, |(_, elem)| elem);
        Subst { tys: &types, sets }.ty(result)
    }

    /// A chain of place pairs takes its mode from the first ordinary
    /// method, or the assignment or mutable argument at its end.
    fn needs_mut_receiver<'b>(
        &self,
        mut result: Ty,
        mut site: &'b ReceiverUse,
        mut uses: impl Iterator<Item = &'b ReceiverUse>,
    ) -> bool {
        loop {
            let Some(projected) = self.receiver_projection(result, site) else {
                return false;
            };
            let ty = self.recv_ty(&projected);
            let sym = site.method;
            let args = Some(site.args.as_slice());
            let indexed = self.index_pair(&ty, sym, args, false);
            let pair = indexed.is_some();
            let member = indexed.or_else(|| self.member_called(&ty, Some(sym), args, site.span));
            let (method, ts, ss) = match member {
                Some(decls::Member::Method(m, ts, ss)) => (m, ts, ss),
                Some(_) => return false,
                None => {
                    let name =
                        super::member::Called::made(self.syms, self.syms.text(sym), site.span);
                    return matches!(self.extension(&ty, name), Some(decls::Named::Fn(m)) if self.items.f(m).self_mode == SelfMode::Mut);
                }
            };
            if !pair && self.facts.place_pair(method).is_none() {
                return self.items.f(method).self_mode == SelfMode::Mut;
            }
            if site.write {
                return true;
            }
            let Some(outer) = uses.next().filter(|outer| outer.root == site.span) else {
                return false;
            };
            let mut types = ts;
            types.extend_from_slice(&site.written);
            result = self.place_result(method, types, &ss);
            site = outer;
        }
    }

    fn receiver_projection(&self, mut ty: Ty, site: &ReceiverUse) -> Option<Ty> {
        for field in site.projections.iter().rev() {
            ty = if let Some(sym) = field {
                let decls::Member::Field(_, part) =
                    self.member_named(&self.recv_ty(&ty), Some(*sym))?
                else {
                    return None;
                };
                part
            } else {
                self.optional_of(&ty)?
            };
        }
        Some(ty)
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
    pub(super) fn assigned_lender(&mut self, target: &next::Expr) -> Result<TExpr, Cause> {
        let mode = Mode {
            projected_write: Some(self.at(target)),
            ..self.b.mode
        };
        self.with_mode(mode, |cx| cx.lender_root(target))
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
        matches!(&e.after_setup().kind, TK::Call { f, .. } if matches!(self.items.f(f.decl).region, Some((true, _))))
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
        let TK::Call { f, .. } = &call.after_setup().kind else {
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
    pub(super) fn read_lent(&mut self, pre: Vec<TStmt>, call: TExpr) -> TExpr {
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
        let call = super::expr::block(pre, call);
        let mut pre = vec![TStmt::Let(tmp, unset)];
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
        let mut setup = Vec::new();
        let call = self.args_first(call, &mut setup);
        let Ok(receiver) = self.receiver_lend(&call, &mut setup) else {
            return;
        };
        out.extend(setup);
        if let Some(lend) = receiver {
            let nested = Box::new(move |cx: &mut Self, call, body: &mut Vec<TStmt>| {
                cx.through_lender(call, span, body, inner);
            });
            return self.with_lend(lend, call, out, nested);
        }
        let Some(elem) = self.lent_type(&call) else {
            return inner(self, call, out);
        };
        let TK::Call { f, recv, args } = call.kind else {
            return inner(self, call, out);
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
pub(super) fn lent_index(a: &CallArg) -> Option<(next::Expr, bool, usize)> {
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
