//! Replacing solved variables in the finished tree.

use super::*;

impl<'a> Infer<'a> {
    pub(super) fn zonk(&self, t: &Ty) -> Ty {
        self.zonk_in(t, &mut Zonking::default())
    }
    pub(super) fn zonk_set(&self, s: &SetTy) -> SetTy {
        self.zonk_set_in(s, &mut Zonking::default())
    }
    pub(super) fn zonk_fnref(&self, f: &FnRef) -> FnRef {
        self.zonk_fnref_in(f, &mut Zonking::default())
    }
    /// What `f` writes out for the finished tree, with a set it met inside its own closures
    /// kept to be said once the check is over.
    pub(super) fn written<T>(&mut self, f: impl FnOnce(&Self, &mut Zonking) -> T) -> T {
        let mut z = Zonking {
            out: true,
            ..Zonking::default()
        };
        let out = f(self, &mut z);
        if z.cyclic {
            self.sink.say_once(Msg::internal("a variable holding a function is assigned a function built from its own old value, so the set of functions it can hold contains itself; bind the new function to a new name"));
        }
        out
    }
    pub(super) fn zonk_in(&self, t: &Ty, z: &mut Zonking) -> Ty {
        match self.shallow_ref(t) {
            Ty::Param(i) if z.out => self.walked_out(Ty::Param(*i)),
            // A constant that does not evaluate is said where it is written (`const_errors`).
            Ty::Const(c) => match (super::unify::const_int(self.values, c), c) {
                (Some(k), _) => Ty::Const(cpl_ty::ty::ConstArg::Int(k)),
                (None, cpl_ty::ty::ConstArg::At(at)) => Ty::Error(Cause::Unobserved(at.clone())),
                (None, cpl_ty::ty::ConstArg::Int(_)) => unreachable!("an integer is its value"),
            },
            Ty::RangeEnds { lo, hi, inclusive } => {
                use cpl_ty::ty::End;
                let mut end = |e: &End| match e {
                    End::Of(t) => match self.zonk_in(t, z) {
                        Ty::Const(cpl_ty::ty::ConstArg::Int(k)) => End::Lit(k),
                        t => End::Of(Box::new(t)),
                    },
                    e => e.clone(),
                };
                Ty::range_ends(end(lo), end(hi), *inclusive)
            }
            // Open stays open: only `close` settles a variable (check.md 4.2).
            Ty::Raw(e) => Ty::Raw(Box::new(self.zonk_in(e, z))),
            Ty::RangeTo(e, m, lo, k) => Ty::RangeTo(Box::new(self.zonk_in(e, z)), *m, *lo, *k),
            Ty::Mut(e) => Ty::Mut(Box::new(self.zonk_in(e, z))),
            Ty::Lends(e) => Ty::Lends(Box::new(self.zonk_in(e, z))),
            Ty::Struct(d, ts, ss) => Ty::Struct(
                *d,
                ts.iter().map(|t| self.zonk_in(t, z)).collect(),
                ss.iter().map(|s| self.zonk_set_in(s, z)).collect(),
            ),
            Ty::Fn(ps, r, s) => Ty::Fn(
                ps.iter().map(|t| self.zonk_in(t, z)).collect(),
                Box::new(self.zonk_in(r, z)),
                self.zonk_set_in(s, z),
            ),
            Ty::Clo(c) => Ty::Clo(Box::new(self.zonk_clo_in(c, z))),
            Ty::Dom(c) => {
                let c = self.sticky.domains.evaluated(c);
                let doms = &self.b.close.as_body.doms;
                Ty::Dom(
                    (doms.iter())
                        .find_map(|(r, j)| (r == c).then(|| j.clone()))
                        .unwrap_or_else(|| c.clone()),
                )
            }
            other => other.clone(),
        }
    }
    /// `t` with its solved variables followed, its unknown ones and its sets left as they are.
    pub(super) fn followed(&self, t: &Ty) -> Ty {
        match self.shallow_ref(t) {
            Ty::Raw(e) => Ty::Raw(Box::new(self.followed(e))),
            Ty::RangeTo(e, m, lo, k) => Ty::RangeTo(Box::new(self.followed(e)), *m, *lo, *k),
            Ty::Mut(e) => Ty::Mut(Box::new(self.followed(e))),
            Ty::Lends(e) => Ty::Lends(Box::new(self.followed(e))),
            Ty::Ref(e) => Ty::Ref(Box::new(self.followed(e))),
            Ty::Struct(d, ts, ss) => Ty::Struct(
                *d,
                ts.iter().map(|t| self.followed(t)).collect(),
                ss.clone(),
            ),
            Ty::Fn(ps, r, s) => Ty::Fn(
                ps.iter().map(|t| self.followed(t)).collect(),
                Box::new(self.followed(r)),
                s.clone(),
            ),
            other => other.clone(),
        }
    }
    pub(super) fn zonk_fnref_in(&self, f: &FnRef, z: &mut Zonking) -> FnRef {
        FnRef {
            targs: f.targs.iter().map(|t| self.zonk_in(t, z)).collect(),
            sets: f.sets.iter().map(|s| self.zonk_set_in(s, z)).collect(),
            lent: (f.lent.iter())
                .map(|t| t.as_ref().map(|t| self.zonk_in(t, z)))
                .collect(),
            ..f.clone()
        }
    }
    fn zonk_clo_in(&self, c: &CloRef, z: &mut Zonking) -> CloRef {
        match c {
            CloRef::Item(f) => CloRef::Item(self.zonk_fnref_in(f, z)),
            CloRef::Lambda(id, ts, ss) => CloRef::Lambda(
                *id,
                ts.iter().map(|t| self.zonk_in(t, z)).collect(),
                ss.iter().map(|s| self.zonk_set_in(s, z)).collect(),
            ),
        }
    }
    pub(super) fn zonk_set_in(&self, s: &SetTy, z: &mut Zonking) -> SetTy {
        // A variable solved to a set that names it again is a cycle, like one met in its own closures.
        if let SetTy::Var(v) = s {
            let r = self.root(*v);
            if let SetVar::Bound(b) = &self.b.solver.sets[r] {
                if z.at.contains(&r) {
                    z.cyclic = true;
                    return SetTy::Closed(Vec::new());
                }
                z.at.push(r);
                let out = self.zonk_set_in(&b.clone(), z);
                z.at.retain(|x| *x != r);
                return out;
            }
        }
        match self.shallow_set(s) {
            SetTy::Var(r) => {
                if z.at.contains(&r) {
                    z.cyclic = true;
                    return SetTy::Closed(Vec::new());
                }
                // Everything this variable includes, through "includes that variable" edges, is one group.
                let mark = z.at.len();
                let mut group = vec![r];
                let mut at = 0;
                let mut closures = Vec::new();
                let mut subs = Vec::new();
                while at < group.len() {
                    if let SetVar::Root(ms) = &self.b.solver.sets[group[at]] {
                        for m in ms {
                            match m {
                                Member::Clo(c) => closures.push(c.clone()),
                                Member::Sub(s) => match self.shallow_set(s) {
                                    SetTy::Var(v) => {
                                        if !group.contains(&v) {
                                            group.push(v);
                                        }
                                    }
                                    other => subs.push(other),
                                },
                            }
                        }
                    }
                    at += 1;
                }
                // Only this variable is "being written out": meeting it again inside one of its own closures is a real cycle.
                z.at.push(r);
                let mut out: Vec<Member> = closures
                    .iter()
                    .map(|c| Member::Clo(self.zonk_clo_in(c, z)))
                    .collect();
                out.extend(subs.iter().map(|s| Member::Sub(self.zonk_set_in(s, z))));
                cpl_ty::order::sort_in(&mut out, self.items);
                out.dedup();
                z.at.truncate(mark);
                SetTy::Closed(out)
            }
            SetTy::Closed(ms) => SetTy::Closed(ms),
            p => p,
        }
    }
    /// `t` written out for the finished tree.
    pub(super) fn zonk_out(&mut self, t: &Ty) -> Ty {
        self.written(|cx, z| cx.zonk_in(t, z))
    }
    /// Both generated and written calls arrive here in parameter order.
    /// A function value only declares read and mutable parameters (R05.10).
    fn zonk_args(&mut self, target: Option<FnId>, recv: Option<&mut TArg>, args: &mut [TArg]) {
        let decl = target.map(|f| self.items.f(f));
        let mut finish = |arg: &mut TArg, owned: bool| {
            let e = match arg {
                TArg::Value(mode, e) => {
                    *mode = if owned { ByValue::Own } else { ByValue::Read };
                    e
                }
                TArg::Mut(e) => e,
            };
            self.zonk_expr(e);
        };
        if let Some(receiver) = recv {
            finish(receiver, decl.is_some_and(|d| d.self_owned));
        }
        for (i, arg) in args.iter_mut().enumerate() {
            let param = decl.and_then(|d| d.params.get(i));
            finish(arg, param.is_some_and(|p| p.owned));
        }
    }
    pub(super) fn zonk_stmt(&mut self, s: &mut TStmt) {
        match s {
            TStmt::Let(_, e) | TStmt::Expr(e) => self.zonk_expr(e),
            TStmt::Assert(e, _, _, _, m) => {
                self.zonk_expr(e);
                if let Some(m) = m {
                    self.zonk_expr(m);
                }
            }
            TStmt::Assign(a, b) | TStmt::While(a, b) => {
                self.zonk_expr(a);
                self.zonk_expr(b);
            }
            TStmt::For(_, a, b, c, _) => {
                self.zonk_expr(a);
                self.zonk_expr(b);
                self.zonk_expr(c);
            }
            TStmt::Return(e) => {
                if let Some(e) = e {
                    self.zonk_expr(e);
                }
            }
            TStmt::Break | TStmt::Continue | TStmt::Item(_) | TStmt::Checks(_) => {}
            TStmt::Cases(count, body) => {
                if let Some(c) = count {
                    self.zonk_expr(c)
                }
                body.iter_mut().for_each(|s| self.zonk_stmt(s));
            }
            TStmt::Yield(e) | TStmt::LendOut(e) => self.zonk_expr(e),
            TStmt::Walk(_, of, body) => {
                *of = self.zonk_out(of);
                body.iter_mut().for_each(|s| self.zonk_stmt(s));
            }
            TStmt::Region {
                callee,
                recv,
                args,
                body,
                ..
            } => {
                let target = match callee {
                    Callee::Fn(f) => {
                        *f = self.written(|cx, z| cx.zonk_fnref_in(f, z));
                        Some(f.decl)
                    }
                    Callee::Trait(tr, method) => {
                        tr.args = tr.args.iter().map(|a| self.zonk_out(a)).collect();
                        self.items.t(tr.tr).methods.get(method).copied()
                    }
                    Callee::Value(c) => {
                        self.zonk_expr(c);
                        None
                    }
                };
                self.zonk_args(target, recv.as_deref_mut(), args);
                self.zonk_expr(body);
            }
        }
    }
    /// A called fn's type arguments, and the call noted for the instances it needs.
    fn zonk_called(&mut self, f: &mut FnRef, span: Span) {
        let at = self.b.item.at(span);
        *f = self.written(|cx, z| cx.zonk_fnref_in(f, z));
        self.b.close.calls.push((at, f.decl));
    }
    pub(super) fn zonk_expr(&mut self, e: &mut TExpr) {
        e.ty = self.zonk_out(&e.ty);
        match &mut e.kind {
            TK::WalkBuild(_, of, b) => {
                *of = self.zonk_out(of);
                self.zonk_expr(b);
            }
            TK::Field(b, _)
            | TK::Walked(b, _)
            | TK::Payload(b, _)
            | TK::Unwrapped(b)
            | TK::Tag(b)
            | TK::Variant(_, b)
            | TK::Inject(b)
            | TK::Widen(b)
            | TK::Owned(b)
            | TK::Positional(b)
            | TK::Pack(b)
            | TK::Elem(b)
            | TK::Not(b)
            | TK::CharOf(b)
            | TK::CodeOf(b)
            | TK::Neg(b)
            | TK::ToU64(b)
            | TK::ToI128(b)
            | TK::DomOrd(b)
            | TK::Ordinal(b) => self.zonk_expr(b),
            TK::DomLen(t) | TK::DomCounted(t) | TK::TypeValue(t) => *t = self.zonk_out(t),
            TK::HasBound(t, r) => {
                *t = self.zonk_out(t);
                for a in &mut r.args {
                    *a = self.zonk_out(a);
                }
            }
            TK::DomFrom(t, b, _) | TK::CutOrd(t, b) | TK::DomNth(t, b) | TK::DomHas(t, b) => {
                *t = self.zonk_out(t);
                self.zonk_expr(b);
            }
            TK::Call { f, recv, args } => {
                self.zonk_called(f, e.span);
                self.zonk_args(Some(f.decl), recv.as_deref_mut(), args);
            }
            TK::CallTrait {
                tr,
                recv,
                self_ty,
                targs,
                sets,
                args,
                method,
                ..
            } => {
                tr.args = tr.args.iter().map(|a| self.zonk_out(a)).collect();
                **self_ty = self.zonk_out(self_ty);
                *targs = targs.iter().map(|a| self.zonk_out(a)).collect();
                *sets = sets
                    .iter()
                    .map(|s| self.written(|cx, z| cx.zonk_set_in(s, z)))
                    .collect();
                let target = self.items.t(tr.tr).methods.get(method).copied();
                self.zonk_args(target, recv.as_deref_mut(), args);
            }
            TK::CallValue { callee, args } => {
                self.zonk_expr(callee);
                self.zonk_args(None, None, args);
            }
            TK::Struct(fs) => fs.iter_mut().for_each(|a| self.zonk_expr(a)),
            TK::Lambda { body, .. } => self.zonk_expr(body),
            TK::FnItem(f) => *f = self.written(|cx, z| cx.zonk_fnref_in(f, z)),
            TK::Bin(_, a, b) | TK::Cmp(_, a, b) | TK::Slot(a, b) => {
                self.zonk_expr(a);
                self.zonk_expr(b);
            }
            TK::If(a, b, c) => {
                self.zonk_expr(a);
                self.zonk_expr(b);
                self.zonk_expr(c);
            }
            TK::Block(ss, v) => {
                ss.iter_mut().for_each(|s| self.zonk_stmt(s));
                if let Some(v) = v {
                    self.zonk_expr(v)
                }
            }
            TK::Int(_)
            | TK::Float(_)
            | TK::Bool(_)
            | TK::Unit
            | TK::Unset
            | TK::Text(_)
            | TK::Var(_)
            | TK::ReadInt
            | TK::Itself(_)
            | TK::Error => {}
        }
    }
}

/// One writing-out of solved types: the set variables being written out, so one met again
/// inside its own closures is a cycle.
#[derive(Default)]
pub(super) struct Zonking {
    at: Vec<usize>,
    cyclic: bool,
    /// Written out for the finished tree: a walked field's virtual parameter is `Ty::Walked`.
    out: bool,
}
