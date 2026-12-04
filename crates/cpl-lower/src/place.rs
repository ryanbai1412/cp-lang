//! Places, and the order operands are read in: what a value is read from, when an operand
//! is saved before a later one runs, and how an argument is passed.
use super::*;

impl Lw<'_> {
    /// Makes an impure expression a statement of its own and returns a read of its result.
    pub(super) fn spill(&mut self, e: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        if pure(&e) {
            return e;
        }
        let t = self.temp(e.ty.clone());
        let (ty, site) = (e.ty.clone(), e.site);
        out.push(Stmt::Let(t, e));
        Expr {
            site,
            kind: EK::Copy(Place::Local(t)),
            ty,
        }
    }
    pub(super) fn effect(&mut self, e: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) {
        if !pure(&e) {
            out.push(Stmt::Expr(e));
        }
    }
    /// Lowers operands left to right. If a later one needs statements, earlier
    /// non-constant ones are saved first, so they are read before those statements run.
    pub(super) fn seq(&mut self, es: &[&TExpr], out: &mut Vec<Stmt<Ty>>) -> Vec<Expr<Ty>> {
        self.seq_by(es, out, Self::expr)
    }
    /// `seq`, lowering each with `lower`.
    pub(super) fn seq_by(
        &mut self,
        es: &[&TExpr],
        out: &mut Vec<Stmt<Ty>>,
        lower: impl Fn(&mut Self, &TExpr, &mut Vec<Stmt<Ty>>) -> Expr<Ty>,
    ) -> Vec<Expr<Ty>> {
        let mut done: Vec<Expr<Ty>> = Vec::new();
        // A binding nothing can write reads the same after any call, so it is not saved.
        let mut fixed: Vec<bool> = Vec::new();
        for e in es {
            let before = out.len();
            let mut tail = Vec::new();
            let v = lower(self, e, &mut tail);
            let v = self.spill(v, &mut tail);
            // Statements that only compute (arithmetic, a check) cannot write what an
            // earlier operand reads, so that operand stays a read of its place and is
            // not copied. A call can, so the operand is saved.
            if !tail.iter().all(writes_nothing) {
                for (d, _) in done.iter_mut().zip(&fixed).filter(|(_, &f)| !f) {
                    // A place that may be viewed stays passed: ownership takes the saved
                    // copy only where the call also writes the place.
                    if let EK::Pass(_, true, _) = d.kind {
                        let t = self.temp(d.ty.clone());
                        out.push(Stmt::Let(t, d.clone()));
                    } else if !constant(d) {
                        let t = self.temp(d.ty.clone());
                        let ty = d.ty.clone();
                        let old = std::mem::replace(
                            d,
                            Expr {
                                site: 0,
                                kind: EK::Copy(Place::Local(t)),
                                ty,
                            },
                        );
                        out.push(Stmt::Let(t, old));
                    }
                }
            }
            let _ = before;
            out.extend(tail);
            fixed.push(matches!(e.kind, TK::Var(VarRef::Local(l))
                if !self.body.var_locals.get(l).copied().unwrap_or(true)));
            done.push(v);
        }
        done
    }
    pub(super) fn place(&mut self, e: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Place<Ty> {
        match &e.kind {
            TK::Var(v) => self.var(*v),
            TK::Field(b, i) => Place::Field(Box::new(self.place(b, out)), *i),
            TK::Payload(b, i) => Place::Variant(Box::new(self.place(b, out)), *i),
            TK::Unwrapped(b) => {
                let p = self.place(b, out);
                if self.keeps(CheckKind::Unwrap) {
                    let flag = Expr {
                        site: 0,
                        kind: EK::Copy(Place::Field(Box::new(p.clone()), 0)),
                        ty: Ty::Bool,
                    };
                    let cond = self.spill(flag, out);
                    let site = self.site(e.span);
                    out.push(Stmt::Check {
                        kind: CheckKind::Unwrap,
                        cond,
                        msg: "the value is None".to_string(),
                        site,
                    });
                }
                Place::Field(Box::new(p), 1)
            }
            TK::Slot(b, i) => {
                let iv = self.expr(i, out);
                let t = self.temp(Ty::Int);
                out.push(Stmt::Let(t, iv));
                Place::Slot(Box::new(self.place(b, out)), t)
            }
            _ => {
                let v = self.expr(e, out);
                let t = self.temp(v.ty.clone());
                out.push(Stmt::Let(t, v));
                Place::Local(t)
            }
        }
    }
    pub(super) fn args(
        &mut self,
        recv: Option<&TArg>,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Vec<Arg<Ty>> {
        let all: Vec<&TArg> = recv.into_iter().chain(args.iter()).collect();
        let values: Vec<&TExpr> = (all.iter())
            .filter_map(|a| match a {
                TArg::Value(v) => Some(v),
                TArg::Mut(_) => None,
            })
            .collect();
        let mut vals = self.seq_by(&values, out, Self::operand).into_iter();
        let mut lowered = Vec::with_capacity(all.len());
        for a in all {
            match a {
                TArg::Value(_) => {
                    let Some(x) = vals.next() else { continue };
                    lowered.push(Arg::Value(x));
                }
                TArg::Mut(p) => lowered.push(Arg::Lend(self.place(p, out))),
            }
        }
        lowered
    }
    /// A by-value argument. A heap one that is a place is passed (`EK::Pass`): after link,
    /// ownership makes it a view from when the call starts (R11), or a copy in its turn where
    /// the call also writes it (R4). A type parameter could be plain or heap, so it is not viewed.
    pub(super) fn operand(&mut self, v: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let generic = matches!(v.ty, Ty::Param(_));
        let viewable = matches!(
            v.kind,
            TK::Var(_) | TK::Field(..) | TK::Payload(..) | TK::Unwrapped(_)
        );
        if !(viewable || matches!(v.kind, TK::Slot(..)))
            || !generic && v.ty.copied(&cpl_items::fields::fields(self.items))
        {
            return self.expr(v, out);
        }
        let site = self.site(v.span);
        let p = self.place(v, out);
        Expr {
            site: 0,
            kind: EK::Pass(p, viewable && !generic, site),
            ty: v.ty.clone(),
        }
    }
    // A value read before any place is written (R01.6.4): a copy taken here, never a
    // view, since the writes that follow change its place. A call's heap result may
    // lend its arguments, so it is saved as a copy of the temp that holds it.
    pub(super) fn owned(&mut self, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        match self.operand(x, out) {
            Expr {
                kind: EK::Pass(p, true, s),
                site,
                ty,
            } => Expr {
                kind: EK::Pass(p, false, s),
                site,
                ty,
            },
            v @ Expr {
                kind: EK::Call(..) | EK::Copy(_),
                ..
            } if !x.ty.copied(&cpl_items::fields::fields(self.items)) => {
                let (ty, site) = (v.ty.clone(), v.site);
                let p = match v.kind {
                    EK::Copy(p) => p,
                    _ => {
                        let t = self.temp(ty.clone());
                        out.push(Stmt::Let(t, v));
                        Place::Local(t)
                    }
                };
                let saved = self.temp(ty.clone());
                let kind = EK::Pass(p, false, site);
                let copy = Expr {
                    site: 0,
                    kind,
                    ty: ty.clone(),
                };
                out.push(Stmt::Let(saved, copy));
                Expr {
                    site,
                    kind: EK::Copy(Place::Local(saved)),
                    ty,
                }
            }
            v => v,
        }
    }
}

pub(super) fn writes_nothing<T: IrStage>(s: &Stmt<T>) -> bool {
    fn quiet<T: IrStage>(e: &Expr<T>) -> bool {
        match &e.kind {
            EK::Intr(i, args, _) => {
                !i.effectful() && args.iter().all(|a| matches!(a, Arg::Value(v) if quiet(v)))
            }
            _ => pure(e),
        }
    }
    match s {
        Stmt::Let(_, e) => quiet(e),
        Stmt::Check { .. } => true,
        _ => false,
    }
}

pub(super) fn constant<T: IrStage>(e: &Expr<T>) -> bool {
    matches!(e.kind, EK::Int(_) | EK::F64(_) | EK::Bool(_) | EK::Unit)
}
