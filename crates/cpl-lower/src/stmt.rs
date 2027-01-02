//! The one match over the typed tree's statements.
use super::*;

impl Lw<'_> {
    pub(super) fn stmt(&mut self, s: &TStmt, out: &mut Vec<Stmt<Ty>>) {
        match s {
            TStmt::Let(v, e) => self.let_(v, e, out),
            TStmt::Assign(p, e) => self.assign(p, e, out),
            TStmt::Expr(e) => {
                let v = self.expr(e, out);
                self.effect(v, out);
            }
            TStmt::While(c, b) => self.while_(c, b, out),
            TStmt::For(v, lo, hi, b, through) => self.for_(v, lo, hi, b, *through, out),
            TStmt::Return(e) => self.return_(e.as_ref(), out),
            TStmt::Assert(c, msg, span, kind, built) => {
                self.assert(c, msg, built.as_deref(), *span, *kind, out)
            }
            TStmt::Break => out.push(Stmt::Break),
            TStmt::Item(off) => self.scope.off = off.clone(),
            TStmt::Checks(kept) => self.scope.keeps = *kept,
            TStmt::Cases(count, body) => self.cases(count.as_ref(), body, out),
            TStmt::Continue => out.push(Stmt::Continue),
            TStmt::Yield(e) => self.yield_(e, out),
            TStmt::LendOut(p) => self.lend_out(p, out),
            TStmt::Walk(walk, of, body) => self.walk(*walk, of, body, out),
            TStmt::Region {
                callee,
                recv,
                args,
                var,
                lend,
                bound,
                body,
            } => {
                let r = Region {
                    callee,
                    recv: recv.as_deref(),
                    args,
                    var,
                    lend: *lend,
                    bound: *bound,
                    body,
                };
                self.region(r, out);
            }
        }
    }
    /// A walk checked once: its body as one `Stmt::Walk`, which link unrolls (check.md 5.3a).
    fn walk(&mut self, walk: u32, of: &Ty, body: &[TStmt], out: &mut Vec<Stmt<Ty>>) {
        let mut inner = Vec::new();
        self.scoped(|lw| body.iter().for_each(|s| lw.stmt(s, &mut inner)));
        let (gen, of) = (cpl_ir::ir::Walks, of.clone());
        out.push(Stmt::Walk {
            gen,
            walk,
            of,
            body: inner,
        });
    }
    /// A field-wise build checked once: `each` lowered inside a walk when it needs statements,
    /// its value kept in a local link gives a slot per field.
    pub(super) fn walk_build(
        &mut self,
        walk: u32,
        of: &Ty,
        each: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> EK<Ty> {
        let (gen, of) = (cpl_ir::ir::Walks, of.clone());
        let mut inner = Vec::new();
        let mut e = self.scoped(|lw| lw.expr(each, &mut inner));
        if !inner.is_empty() {
            let t = self.temp(e.ty.clone());
            inner.push(Stmt::Let(t, e));
            let body = inner;
            out.push(Stmt::Walk {
                gen,
                walk,
                of: of.clone(),
                body,
            });
            let (ty, site) = (each.ty.clone(), self.site(each.span));
            e = Expr {
                kind: EK::Move(Place::Local(t)),
                ty,
                site,
            };
        }
        EK::WalkBuild {
            gen,
            walk,
            of,
            each: Box::new(e),
        }
    }
    fn let_(&mut self, v: &VarRef, e: &TExpr, out: &mut Vec<Stmt<Ty>>) {
        if let TK::Lambda { id, params, body } = &e.kind {
            if self.infos[id].generic.is_some() {
                self.lambda(*id, params, body, e);
                self.f.retire(*v);
                return;
            }
        }
        // Bind an indexed read directly to the checker's temporary. A
        // second binding would copy the element out of the call result.
        let temp = matches!(v, VarRef::Local(l) if self.body.ttemps.get(*l) == Some(&true));
        let val = if let (true, TK::Elem(call)) = (temp, &e.kind) {
            self.initializer(call, out)
        } else {
            self.expr(e, out)
        };
        let place = self.bind(*v, e);
        // A value that never comes (`let x: Int = todo`) leaves nothing to store.
        if ends(out) {
            return;
        }
        match place.clone() {
            Place::Local(l) => out.push(Stmt::Let(l, val)),
            p => out.push(Stmt::Assign(p, val)),
        }
        held(&e.ty, place, out);
    }
    fn assign(&mut self, p: &TExpr, e: &TExpr, out: &mut Vec<Stmt<Ty>>) {
        let val = self.expr(e, out);
        let val = self.spill(val, out);
        let place = self.place(p, out);
        if ends(out) {
            return;
        }
        out.push(Stmt::Assign(place.clone(), val));
        held(&e.ty, place, out);
    }
    fn assert(
        &mut self,
        c: &TExpr,
        msg: &str,
        built: Option<&TExpr>,
        span: Span,
        kind: CheckKind,
        out: &mut Vec<Stmt<Ty>>,
    ) {
        let cv = self.expr(c, out);
        let cv = self.spill(cv, out);
        let site = self.site(span);
        self.checking(kind, out, |lw, out| match built {
            Some(m) => {
                let mut failed = Vec::new();
                let v = lw.expr(m, &mut failed);
                lw.effect(v, &mut failed);
                out.push(Stmt::If(cv, Vec::new(), failed));
            }
            None => out.push(Stmt::Check {
                kind,
                cond: cv,
                msg: msg.to_owned(),
                site,
            }),
        });
    }
    fn lend_out(&mut self, p: &TExpr, out: &mut Vec<Stmt<Ty>>) {
        let place = self.place(p, out);
        out.push(Stmt::LendOut(place));
    }
}

/// A value of `lo..=hi` stored at `p` is in it, however it was made (R03.1.4).
fn held(ty: &Ty, p: Place<Ty>, out: &mut Vec<Stmt<Ty>>) {
    let &Ty::Range(lo, hi) = ty else { return };
    let x = || Expr {
        site: 0,
        kind: EK::Copy(p.clone()),
        ty: Ty::Int,
    };
    let int = |v| Expr {
        site: 0,
        kind: EK::Int(v),
        ty: Ty::Int,
    };
    for (a, b) in [(int(lo), x()), (x(), int(hi))] {
        let le = EK::Intr(Intr::Le, vec![Arg::read(a), Arg::read(b)], 0);
        out.push(Stmt::Fact(Expr {
            site: 0,
            kind: le,
            ty: Ty::Bool,
        }));
    }
}
