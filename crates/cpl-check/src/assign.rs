//! Assignment, one path for `=`, `op=`, `f=` and `min=`/`max=` (R01.6.4), and `min=`/`max=`
//! as a condition (R02.4.6).

use super::call::CallArg;
use super::cell::{InCell, Then};
use super::lambda::{LamBody, LamParam};
use super::*;
use cpl_syntax::NodeKind;

impl<'a> Infer<'a> {
    /// A write to the place `target` is, `step` the statement on the place: through the cell
    /// an index lends (R12.4.6), inside the region a lending call opens (`t.at(i) = v`), or on
    /// the place itself.
    pub(super) fn write(
        &mut self,
        target: &next::Expr,
        span: Span,
        out: &mut Vec<TStmt>,
        step: impl FnOnce(&mut Self, TExpr) -> TStmt,
    ) {
        match super::index::unparen(target.clone()) {
            next::Expr::Index(ix) => {
                let Ok((root, keys)) = self.hoist_indices(&ix, out) else {
                    return;
                };
                let inner = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                    let s = step(cx, cell);
                    out.push(s)
                };
                self.through_cell(root, keys, span, out, Box::new(inner));
            }
            next::Expr::Call(_) => {
                // `t.at(i) = v`: `at` lends a place; the write runs while it is lent.
                let Ok(root) = self.assigned_lender(target) else {
                    return;
                };
                let inner = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                    let s = step(cx, cell);
                    out.push(s)
                };
                self.through_cell(root, Vec::new(), span, out, Box::new(inner));
            }
            _ => {
                // `s[i].cnt = v`: `cnt` is written in the cell `s`'s `IndexedMut` lends.
                let lent = super::cell::cell_path(target).and_then(|(ix, n)| {
                    let probe = self.probe(|cx| cx.expr_as_typed(target, None));
                    Some((ix, super::cell::lent_fields(&probe, n)?))
                });
                let path = if let Some((ix, fields)) = lent {
                    let Ok((root, mut keys)) = self.hoist_indices(&ix, out) else {
                        return;
                    };
                    keys.push(super::cell::Level {
                        fields,
                        keys: Vec::new(),
                    });
                    Some((root, keys))
                } else {
                    self.projected_lender(target)
                };
                if let Some((root, keys)) = path {
                    let target = target.clone();
                    let inner = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                        let place = cx.assign_place(&target, Some(cell));
                        let s = step(cx, place);
                        out.push(s)
                    };
                    return self.through_cell(root, keys, span, out, Box::new(inner));
                }
                let place = self.assign_place(target, None);
                let s = step(self, place);
                out.push(s);
            }
        }
    }
    /// A range naming a view writes its cells in walk order. A container
    /// keyed by ranges keeps its ordinary single-cell setter (R07.4.17).
    fn write_slice(
        &mut self,
        ix: &next::IndexExpr,
        value: &next::Expr,
        op: &next::AssignOp,
        span: Span,
    ) -> Option<TExpr> {
        let mut indices = ix.indices();
        let key = super::index::unparen(indices.next()?);
        if indices.next().is_some() || matches!(key, next::Expr::Literal(_)) {
            return None;
        }
        // Open ranges need the receiver's key type. For other expressions
        // distinguish a range value from a scalar before probing the view.
        if !matches!(key, next::Expr::Range(_)) {
            let ty = self.named_place_ty(&key)?;
            if !self.is_range(&ty) {
                return None;
            }
        }
        let decl = self.rows.role_fn(Role::WriteSlice)?;
        let target = &next::Expr::Index(ix.clone());
        let elem = self.probe(|cx| {
            let view = cx.expr_as_typed(target, None);
            cx.view_source(&view)?;
            let cell = cx.cell_of(&view.ty)?;
            Some(cx.concrete(&cell))
        })?;
        let param = || LamParam {
            pat: None,
            ty: Some(elem.clone()),
            mutable: false,
        };
        let body = LamBody::Built(Box::new(|cx, args, _| {
            let mut args = args.into_iter();
            let (Some(old), Some(rhs)) = (args.next(), args.next()) else {
                return cx.unsaid_node(span);
            };
            cx.combine(op, old, rhs, span)
        }));
        let combine = self.lambda(vec![param(), param()], None, body, None, span);
        let mut dest = CallArg::plain(target);
        dest.mutable = true;
        let args = [
            dest,
            CallArg::plain(value),
            CallArg::held(None, combine, span),
        ];
        let f = self.fnref(decl, Vec::new(), Vec::new(), span);
        Some(self.call_fn(f, None, &args, span, Some(&Ty::Unit)))
    }
    /// `place = v` with `v` already read: `[]=` on an indexed container that has one (spec 12,
    /// W8), else the write through the cell.
    fn set_place(&mut self, target: &next::Expr, v: TExpr, span: Span, out: &mut Vec<TStmt>) {
        if let next::Expr::Index(ix) = super::index::unparen(target.clone()) {
            let Ok((root, keys)) = self.hoist_indices(&ix, out) else {
                return;
            };
            let write = (next::AssignOp::Set, v, self.at(target));
            return self.cell_set(root, keys, write, span, out);
        }
        let why = Why::Place(self.at(target));
        self.write(target, span, out, |cx, p| {
            let ty = p.ty.clone();
            let v = cx.coerce(v, &ty, why);
            TStmt::Assign(p, v)
        })
    }
    /// A compound assignment checks the operand as in `p op rhs` (R01.6.4).
    /// A struct may declare several right operand types, unlike a plain store.
    fn assignment_hint<'t>(
        &self,
        op: &next::AssignOp,
        place: &'t Ty,
        value: &next::Expr,
    ) -> Option<&'t Ty> {
        match op {
            next::AssignOp::Fn(_) => None,
            next::AssignOp::Op(op) if self.declares_operators(place) => {
                // A list accepts any sequence of its element type. A literal needs
                // that type before its elements default to Int (e.g. List<0..n>).
                let ty = self.shallow_ref(place);
                let list = matches!(value, next::Expr::List(_) | next::Expr::Comp(_))
                    && matches!(ty, Ty::Struct(id, ..) if Some(*id) == self.role_structs.role_struct(Role::List));
                (list || self.op_rhs(*op, ty).as_ref() == Some(ty)).then_some(place)
            }
            next::AssignOp::Set | next::AssignOp::Op(_) => Some(place),
        }
    }
    /// `p = v` and `p op= v` to a place with no index: a bare name being set is told it was
    /// never declared when it resolves to nothing.
    fn assign_unindexed(
        &mut self,
        (target, value, op): (&next::Expr, &next::Expr, next::AssignOp),
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let target_at = self.at(target);
        // `s[i].f = v`: the value runs before the index lends the cell (R11).
        let v = super::cell::cell_path(target).map(|_| {
            let probe = self.probe_ty(target);
            let want = self.assignment_hint(&op, &probe, value);
            self.hoist(value, (want, true), "$rhs", out)
        });
        let bare = matches!(op, next::AssignOp::Set)
            && matches!(super::index::unparen(target.clone()), next::Expr::Name(_));
        let declarable = (target.syntax().parent().and_then(|stmt| stmt.parent()))
            .is_some_and(|at| matches!(at.kind(), NodeKind::Block | NodeKind::Item));
        let assigning = super::Assigning {
            at: target_at,
            declarable,
        };
        let mode = Mode {
            assigning: bare.then_some(assigning),
            ..self.b.mode
        };
        self.with_mode(mode, |cx| {
            cx.write(target, span, out, |cx, p| {
                cx.b.mode.assigning = None;
                let v = v.unwrap_or_else(|| cx.expr(value, cx.assignment_hint(&op, &p.ty, value)));
                let v = match &op {
                    next::AssignOp::Set => v,
                    how => cx.combine(how, p.clone(), v, target_at),
                };
                let ty = p.ty.clone();
                let v = cx.coerce(v, &ty, Why::Place(target_at));
                let stored = matches!(op, next::AssignOp::Set).then_some(value);
                let v = cx.spelled_store(&p, v, stored);
                TStmt::Assign(p, v)
            })
        })
    }
    /// `p = v`, `p op= v` and `(a, b) = (b, a)` (R01.6.4): the indices, then the value, are
    /// read once, before the place is written.
    pub(super) fn assign(&mut self, a: &next::AssignStmt, out: &mut Vec<TStmt>) {
        let span = self.at(a);
        let (Some(target), Some(op), Some(value)) = (a.target(), a.op(), a.value()) else {
            // `= v` with no place: the value still checks, so its names resolve.
            if let (None, Some(value)) = (a.target(), a.value()) {
                self.expr_dropped(&value);
            }
            return;
        };
        if matches!(op, next::AssignOp::Op(BinOp::Coalesce)) {
            return self.fill_place(&target, &value, span, out, None);
        }
        let indexed = match super::index::unparen(target.clone()) {
            next::Expr::Tuple(t) if matches!(op, next::AssignOp::Set) => {
                return self.assign_parts(&t, &value, span, out);
            }
            next::Expr::Index(ix) => {
                if let Some(write) = self.write_slice(&ix, &value, &op, span) {
                    out.push(TStmt::Expr(write));
                    return;
                }
                match self.hoist_indices(&ix, out) {
                    Ok(path) => Some(path),
                    Err(_) => return,
                }
            }
            next::Expr::Unwrap(u)
                if matches!(
                    u.inner().map(super::index::unparen),
                    Some(next::Expr::Call(_) | next::Expr::Field(_))
                ) =>
            {
                self.hit_path(&target, out)
            }
            _ => None,
        };
        let Some((root, keys)) = indexed else {
            return self.assign_unindexed((&target, &value, op), span, out);
        };
        // The cell's type, so `out[v] = j..i` of cuts is a piece (R04.4.4) and `a[i][j] = None`
        // is an optional of the inner element.
        let mut cell = Some(root.ty.clone());
        for _ in &keys {
            cell = cell.and_then(|t| self.cell_of(&t));
        }
        // The value is read whole before the cell is written (R01.6.4).
        let want = cell
            .as_ref()
            .and_then(|t| self.assignment_hint(&op, t, &value));
        let v = self.hoist(&value, (want, true), "$rhs", out);
        self.cell_set(root, keys, (op, v, self.at(&target)), span, out)
    }
    /// `place ??= init` (decision 1.10): `init` runs only when the place holds nothing, the
    /// place then holds it, and `then` runs on the place of what it holds, as the `push` of
    /// `(m[k] ??= []).push(x)` does. A keyed container (`Map`) holds nothing at a key it lacks;
    /// any other place is an optional. Indices are read once, before any cell is lent.
    pub(super) fn fill_place(
        &mut self,
        target: &next::Expr,
        value: &next::Expr,
        span: Span,
        out: &mut Vec<TStmt>,
        then: Option<Then<'_, Self>>,
    ) {
        let value = value.clone();
        let next::Expr::Index(ix) = super::index::unparen(target.clone()) else {
            return self.write(target, span, out, move |cx, p| {
                let mut stmts = Vec::new();
                cx.fill_optional(p, &value, span, &mut stmts, then);
                let kind = TK::Block(stmts, None);
                TStmt::Expr(TExpr {
                    kind,
                    ty: Ty::Unit,
                    span,
                })
            });
        };
        let Ok((root, mut keys)) = self.hoist_indices(&ix, out) else {
            return;
        };
        let Some(last) = keys.pop() else {
            return;
        };
        let fill = move |cx: &mut Self, c: TExpr, out: &mut Vec<TStmt>| {
            let c = super::cell::on_fields(c, &last.fields);
            let Ok(k) = cx.level_key(&c.ty, last.keys, span) else {
                return;
            };
            let Some(m) = cx.set_method(&c.ty) else {
                let opt = move |cx: &mut Self, cell: TExpr, out: &mut Vec<TStmt>| {
                    cx.fill_optional(cell, &value, span, out, then)
                };
                return cx.lend_cell(c, k, span, out, Box::new(opt));
            };
            let mk = |kind, ty| TExpr { kind, ty, span };
            let ty = (cx.cell_of(&c.ty)).unwrap_or_else(|| Ty::Error(cx.error_of(&c.ty, span)));
            let init = cx.expr(&value, Some(&ty));
            let init = cx.coerce(init, &ty, Why::Place(c.span));
            let has = cx.membership(k.clone(), c.clone(), span);
            let set = cx.index_set_held(m, c.clone(), k.clone(), init, span);
            let set = mk(TK::Block(vec![TStmt::Expr(set)], None), Ty::Unit);
            let kept = Box::new(mk(TK::Unit, Ty::Unit));
            out.push(TStmt::Expr(mk(
                TK::If(Box::new(has), kept, Box::new(set)),
                Ty::Unit,
            )));
            if let Some(then) = then {
                let on = then(cx, out);
                cx.lend_cell(c, k, span, out, on)
            }
        };
        self.through_cell(root, keys, span, out, Box::new(fill));
    }
    /// `cell ??= init` on an optional place, then `then` on the place of what it holds.
    fn fill_optional(
        &mut self,
        cell: TExpr,
        value: &next::Expr,
        span: Span,
        out: &mut Vec<TStmt>,
        then: Option<Then<'_, Self>>,
    ) {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let Some(inner) = self.optional_of(&cell.ty) else {
            let clash = self.clash_in(&cell.ty);
            let ty = self.show(&cell.ty);
            self.report(span, Unbuilt::Coalesce { ty }, clash);
            return;
        };
        let init = self.expr(value, Some(&inner));
        let init = self.coerce(init, &inner, Why::Place(cell.span));
        let init = self.some(init, cell.ty.clone());
        let has = mk(TK::Field(Box::new(cell.clone()), 0), Ty::Bool);
        let set = mk(
            TK::Block(vec![TStmt::Assign(cell.clone(), init)], None),
            Ty::Unit,
        );
        let kept = Box::new(mk(TK::Unit, Ty::Unit));
        out.push(TStmt::Expr(mk(
            TK::If(Box::new(has), kept, Box::new(set)),
            Ty::Unit,
        )));
        if let Some(then) = then {
            let on = then(self, out);
            on(self, mk(TK::Field(Box::new(cell), 1), inner), out);
        }
    }
    /// `(place ??= init)` where a value is wanted: the fill, then a copy of what the place
    /// holds, kept in an optional made before any cell is lent.
    pub(super) fn fill_expr(
        &mut self,
        target: &next::Expr,
        value: &next::Expr,
        span: Span,
    ) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let ty = self.filled_ty(target);
        let opt = self.optional_ty(ty.clone(), span);
        let t = self.temp("$filled", opt.clone());
        let none = [mk(TK::Bool(false), Ty::Bool), mk(TK::Unset, ty.clone())];
        let mut out = vec![TStmt::Let(t, mk(TK::Struct(none.into()), opt.clone()))];
        let keep = move |cx: &mut Self, place: TExpr, out: &mut Vec<TStmt>| {
            let held = TExpr {
                kind: TK::Owned(Box::new(place)),
                ty: ty.clone(),
                span,
            };
            let v = cx.some(held, opt.clone());
            let var = TExpr {
                kind: TK::Var(t),
                ty: opt,
                span,
            };
            out.push(TStmt::Assign(var, v))
        };
        let then = move |_: &mut Self, _: &mut Vec<TStmt>| -> InCell<'_, Self> { Box::new(keep) };
        self.fill_place(target, value, span, &mut out, Some(Box::new(then)));
        let ty = self.filled_ty(target);
        let read = mk(TK::Var(t), self.optional_ty(ty.clone(), span));
        let val = mk(TK::Field(Box::new(read), 1), ty.clone());
        mk(TK::Block(out, Some(Box::new(val))), ty)
    }
    /// The type of what `place` holds once filled: a keyed container's element, or what the
    /// optional holds. Read from a probe whose diagnostics are dropped; the fill says them.
    fn filled_ty(&mut self, place: &next::Expr) -> Ty {
        let (probe, keyed) = self.probe(|cx| {
            let probe = cx.expr(place, None);
            let keyed = match super::index::unparen(place.clone()) {
                next::Expr::Index(ix) => ix.base().is_some_and(|b| {
                    let b = cx.expr(&b, None);
                    cx.set_method(&b.ty).is_some()
                }),
                _ => false,
            };
            (probe, keyed)
        });
        match self.optional_of(&probe.ty) {
            Some(inner) if !keyed => inner,
            _ if keyed => probe.ty,
            _ => Ty::Error(self.error_of(&probe.ty, probe.span)),
        }
    }
    /// The new value of `old` under a compound assignment: `p op= e` is `p op e`, and `p f= e`
    /// is `f(p, e)` with `f` any two-argument fn in scope (R01.6.4).
    pub(super) fn combine(
        &mut self,
        how: &next::AssignOp,
        old: TExpr,
        v: TExpr,
        at: Span,
    ) -> TExpr {
        match how {
            next::AssignOp::Set => v,
            next::AssignOp::Op(b) => self.binary(*b, old, v, at),
            next::AssignOp::Fn(f) => {
                let want = old.ty.clone();
                let args = [
                    CallArg::held(None, old, at),
                    CallArg::held(None, v.clone(), v.span),
                ];
                self.call_named(CalleeName::unwritten(f.text()), &[], &args, at, Some(&want))
            }
        }
    }
    /// `(a, b) = v`: the right side is built first, then each place takes its part. A written
    /// tuple's parts are each read into a copy of their own before any place is written, so
    /// no part borrows a place the writes change.
    fn assign_parts(
        &mut self,
        places: &next::TupleExpr,
        value: &next::Expr,
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let places: Vec<next::Expr> = places.elems().collect();
        let held = |cx: &mut Self, k: usize, v: TExpr, out: &mut Vec<TStmt>| {
            let (ty, at) = (v.ty.clone(), v.span);
            let var = cx.temp(&format!("$parts{}_{k}", span.start), ty.clone());
            let kind = TK::Owned(Box::new(v));
            out.push(TStmt::Let(
                var,
                TExpr {
                    kind,
                    ty: ty.clone(),
                    span: at,
                },
            ));
            TExpr {
                kind: TK::Var(var),
                ty,
                span: at,
            }
        };
        let parts: Vec<TExpr> = match super::index::unparen(value.clone()) {
            next::Expr::Tuple(t) if t.elems().count() == places.len() => {
                let mut parts = Vec::new();
                for (k, (e, place)) in t.elems().zip(&places).enumerate() {
                    let want = self.named_place_ty(place);
                    let v = self.expr(&e, want.as_ref());
                    parts.push(held(self, k, v, out));
                }
                parts
            }
            _ => {
                let v = self.expr(value, None);
                let whole = held(self, places.len(), v, out);
                let tys = match self.field_tys(&whole.ty) {
                    Some((_, tys)) if tys.len() == places.len() => tys,
                    _ => {
                        let clash = self.clash_in(&whole.ty);
                        let (t, n) = (self.show(&whole.ty), places.len());
                        let code = cpl_diag::codes::TYPE_MISMATCH;
                        let text = format!(
                            "these {n} places take the parts of `{t}`, which has another number"
                        );
                        self.report(span, Msg::verdict(code, text), clash);
                        return;
                    }
                };
                (tys.into_iter().enumerate())
                    .map(|(k, ty)| TExpr {
                        kind: TK::Field(Box::new(whole.clone()), k),
                        ty,
                        span: whole.span,
                    })
                    .collect()
            }
        };
        for (place, v) in places.iter().zip(parts) {
            let at = self.at(place);
            self.set_place(place, v, at, out);
        }
    }
    /// The type of a place written as a name, a local or a field of `self`: what its part of
    /// `(lines, left) = ([None], [0])` is built as, before any place is written.
    fn named_place_ty(&mut self, place: &next::Expr) -> Option<Ty> {
        let Some(n) = super::member::bare_name(place) else {
            // `a[i]` or `s.f`: its type, probed with no diagnostics.
            let ty = self.probe_ty(place);
            return (!self.mentions_error(&ty)).then_some(ty);
        };
        if let Some((_, ty)) = self.lookup(&n) {
            return Some(ty);
        }
        let i = self.self_field(&n)?;
        let s = self.self_expr(Span::new(0, 0))?;
        self.field_tys(&s.ty)?.1.get(i).cloned()
    }
    /// The place an assignment writes, after checking that it may be written.
    /// `lent` is the place when a cell it is in is already lent.
    pub(super) fn assign_place(&mut self, target: &next::Expr, lent: Option<TExpr>) -> TExpr {
        let span = self.at(target);
        let place = lent.unwrap_or_else(|| self.place(target));
        // A place that is the error was said where it was made.
        if self.is_error(&place.ty) {
            return place;
        }
        let mut root = &place;
        let mut cache = false;
        while let TK::Field(b, _) | TK::Unwrapped(b) = &root.kind {
            if let (TK::Field(_, i), Ty::Struct(sid, ..)) = (&root.kind, self.shallow(&b.ty)) {
                {
                    let sd = self.items.s(sid);
                    cache |= sd.cached.get(*i).copied().unwrap_or(false);
                    if !cache && !sd.var_fields.get(*i).copied().unwrap_or(true) {
                        let (st, f) = (
                            sd.name.clone(),
                            self.items.text(sd.fields[*i].0).to_string(),
                        );
                        self.err(
                            span,
                            Msg::verdict(
                                cpl_diag::codes::ASSIGN_FIXED_FIELD,
                                format!(
                                    "field `{st}.{f}` is fixed (not `var`) and cannot be assigned"
                                ),
                            ),
                        );
                    }
                }
            }
            root = b;
        }
        let cannot = " and cannot be assigned";
        let fixed = self.fixed_root(&place, cpl_diag::codes::ASSIGN_TO_LET, cannot);
        if let Some(msg) = fixed {
            self.err(span, msg);
        }
        place
    }

    /// The type `target` reads as, checked and then forgotten: a value read before the target's
    /// cell is lent takes it.
    fn probe_ty(&mut self, target: &next::Expr) -> Ty {
        self.probe(|cx| cx.expr_as_typed(target, None)).ty
    }

    /// `place min= v` (`max=` when `max`) as a `Bool`: true when the place strictly
    /// improved. A `None` place takes a present value; a `None` value changes nothing.
    fn keep(&mut self, place: TExpr, max: bool, v: TExpr, span: Span) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let op = if max { CmpOp::Gt } else { CmpOp::Lt };
        let v = self.coerce(v, &place.ty, Why::Place(place.span));
        let tmp = self.temp("$keep", place.ty.clone());
        let read = mk(TK::Var(tmp), place.ty.clone());
        let better = match self.optional_of(&place.ty) {
            Some(inner) => {
                let part = |e: &TExpr, i, ty| mk(TK::Field(Box::new(e.clone()), i), ty);
                let (has, had) = (part(&read, 0, Ty::Bool), part(&place, 0, Ty::Bool));
                let (new, old) = (part(&read, 1, inner.clone()), part(&place, 1, inner));
                let lt = self.ordered(op, new, old, span);
                let over = TK::If(
                    Box::new(had),
                    Box::new(lt),
                    Box::new(mk(TK::Bool(true), Ty::Bool)),
                );
                let no = mk(TK::Bool(false), Ty::Bool);
                mk(
                    TK::If(Box::new(has), Box::new(mk(over, Ty::Bool)), Box::new(no)),
                    Ty::Bool,
                )
            }
            None => self.ordered(op, read.clone(), place.clone(), span),
        };
        let yes = Some(Box::new(mk(TK::Bool(true), Ty::Bool)));
        let set = mk(TK::Block(vec![TStmt::Assign(place, read)], yes), Ty::Bool);
        let no = mk(TK::Bool(false), Ty::Bool);
        let pick = mk(
            TK::If(Box::new(better), Box::new(set), Box::new(no)),
            Ty::Bool,
        );
        mk(
            TK::Block(vec![TStmt::Let(tmp, v)], Some(Box::new(pick))),
            Ty::Bool,
        )
    }

    /// `place min= value` where a value is wanted: the statement, checked as any assignment is,
    /// leaves its `Bool` in a new variable.
    pub(super) fn keep_expr(
        &mut self,
        target: &next::Expr,
        max: bool,
        value: &next::Expr,
        span: Span,
    ) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let t = self.temp("$kept", Ty::Bool);
        let mut out = vec![TStmt::Let(t, mk(TK::Bool(false), Ty::Bool))];
        // A cell's value is read whole before the cell is lent (R01.6.4, R11).
        let in_cell = matches!(super::index::unparen(target.clone()), next::Expr::Index(_))
            || super::cell::cell_path(target).is_some();
        let held = in_cell.then(|| {
            let want = self.probe_ty(target);
            self.hoist(value, (Some(&want), true), "$rhs", &mut out)
        });
        let mode = Mode {
            kept: Some(t),
            ..self.b.mode
        };
        self.with_mode(mode, |cx| {
            cx.write(target, span, &mut out, |cx, place| {
                let v = held.unwrap_or_else(|| cx.expr(value, Some(&place.ty)));
                let k = cx.keep(place, max, v, span);
                Self::kept(cx.b.mode.kept, k)
            })
        });
        mk(
            TK::Block(out, Some(Box::new(mk(TK::Var(t), Ty::Bool)))),
            Ty::Bool,
        )
    }

    /// A checked `min=` / `max=` as a statement: kept in `into` when it is a condition.
    pub(super) fn kept(into: Option<VarRef>, k: TExpr) -> TStmt {
        match into {
            Some(t) => {
                let span = k.span;
                TStmt::Assign(
                    TExpr {
                        kind: TK::Var(t),
                        ty: Ty::Bool,
                        span,
                    },
                    k,
                )
            }
            None => TStmt::Expr(k),
        }
    }
}
