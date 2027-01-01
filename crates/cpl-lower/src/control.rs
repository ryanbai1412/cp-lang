//! Control flow: branches, blocks, loops, and leaving a fn.
use super::*;

impl Lw<'_> {
    pub(super) fn if_(
        &mut self,
        e: &TExpr,
        site: Site,
        c: &TExpr,
        a: &TExpr,
        b: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let mk = |kind| at(e, site, kind);
        if matches!(b.kind, TK::Unit) {
            self.branch(c, a, None, &[], out);
            return mk(EK::Unit);
        }
        // During recovery a broken arm can give the whole chain an error
        // type. Its unit arms only have effects and never fill a result slot.
        let result = (!matches!(ty, Ty::Unit | Ty::Error(_))).then(|| self.temp(ty));
        let mut no = Vec::new();
        if super::cond::binds(c) {
            self.scoped(|lw| lw.arm(b, result, &mut no));
            self.branch(c, a, result, &no, out);
        } else {
            let cv = self.expr(c, out);
            let cv = self.spill(cv, out);
            // A lambda in either arm records the bound that guards it.
            let guard = if let TK::HasBound(t, r) = &c.kind {
                Some((t.clone(), r.tr, r.args.clone(), true))
            } else {
                None
            };
            let other = guard.clone().map(|(t, tr, args, _)| (t, tr, args, false));
            let mut yes = Vec::new();
            self.guarded(guard, |lw| lw.arm(a, result, &mut yes));
            self.guarded(other, |lw| lw.arm(b, result, &mut no));
            out.push(Stmt::If(cv, yes, no));
        }
        mk(result.map_or(EK::Unit, |l| EK::Copy(Place::Local(l))))
    }
    /// A returning or trapping branch has no value to assign.
    pub(super) fn arm(&mut self, e: &TExpr, result: Option<usize>, out: &mut Vec<Stmt<Ty>>) {
        let v = self.expr(e, out);
        if let Some(l) = result {
            if e.ty != Ty::Unit && !ends(out) {
                out.push(Stmt::Assign(Place::Local(l), v));
            }
        } else {
            self.effect(v, out);
        }
    }
    pub(super) fn block(
        &mut self,
        e: &TExpr,
        site: Site,
        ss: &[TStmt],
        v: Option<&TExpr>,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        self.lift
            .group_free
            .extend(group_free(self.infos, self.body.in_main, ss));
        self.scoped(|lw| {
            for s in ss {
                lw.stmt(s, out);
            }
            match v {
                Some(v) => lw.expr(v, out),
                None => mk(EK::Unit),
            }
        })
    }
    pub(super) fn while_(&mut self, c: &TExpr, b: &TExpr, out: &mut Vec<Stmt<Ty>>) {
        let mut body = Vec::new();
        self.branch(c, b, None, &[Stmt::Break], &mut body);
        let at = self.site(b.span);
        out.push(Stmt::Loop(body, vec![], at));
    }
    pub(super) fn for_(
        &mut self,
        v: &VarRef,
        lo: &TExpr,
        hi: &TExpr,
        b: &TExpr,
        through: bool,
        out: &mut Vec<Stmt<Ty>>,
    ) {
        // `for i in lo..hi` or `lo..=hi`: both ends are evaluated once, before the loop.
        let lov = self.expr(lo, out);
        let var = self.var(*v);
        // The start, kept for the fact that the variable is at or after it.
        let start = match lov.kind {
            EK::Int(_) => lov,
            _ => {
                let l = self.temp(Ty::Int);
                out.push(Stmt::Let(l, lov));
                Expr {
                    site: 0,
                    kind: EK::Copy(Place::Local(l)),
                    ty: Ty::Int,
                }
            }
        };
        out.push(Stmt::Assign(var.clone(), start.clone()));
        let hiv = self.expr(hi, out);
        let h = self.temp(Ty::Int);
        out.push(Stmt::Let(h, hiv));
        let read = |p: Place<Ty>| Expr {
            site: 0,
            kind: EK::Copy(p),
            ty: Ty::Int,
        };
        let cond = Expr {
            site: 0,
            kind: EK::Intr(
                if through { Intr::Le } else { Intr::Lt },
                vec![
                    Arg::Value(read(var.clone())),
                    Arg::Value(read(Place::Local(h))),
                ],
                0,
            ),
            ty: Ty::Bool,
        };
        let at_start = Expr {
            site: 0,
            kind: EK::Intr(
                Intr::Le,
                vec![Arg::Value(start), Arg::Value(read(var.clone()))],
                0,
            ),
            ty: Ty::Bool,
        };
        // `lo..=hi` ends once the variable has been `hi`, which may be the largest `Int`: `go`
        // says it has not, so the stepped value past `hi` is never read (R09.3.4).
        let go = through.then(|| self.temp(Ty::Bool));
        let mut body = Vec::new();
        if let Some(go) = go {
            out.push(Stmt::Let(go, flag(EK::Bool(true))));
            let going = flag(EK::Copy(Place::Local(go)));
            body.push(Stmt::If(going, vec![], vec![Stmt::Break]));
        }
        body.push(Stmt::If(cond, vec![], vec![Stmt::Break]));
        body.push(Stmt::Fact(at_start));
        let bv = self.expr(b, &mut body);
        self.effect(bv, &mut body);
        let at = self.site(b.span);
        out.push(Stmt::Loop(body, counter_step(var, h, go), at));
    }
    pub(super) fn return_(&mut self, e: Option<&TExpr>, out: &mut Vec<Stmt<Ty>>) {
        let v = e.map(|e| {
            let v = self.expr(e, out);
            let v = returned(&mut self.f, v, out);
            self.spill(v, out)
        });
        if !ends(out) {
            out.push(Stmt::Return(v));
        }
    }
    pub(super) fn yield_(&mut self, e: &TExpr, out: &mut Vec<Stmt<Ty>>) {
        let v = self.expr(e, out);
        let v = self.spill(v, out);
        out.push(Stmt::Yield(v));
    }
}

/// `tf`'s body lowered, ending in the return of its value.
pub(super) fn finish(lw: &mut Lw, tf: &TypedFn) -> Vec<Stmt<Ty>> {
    let mut body = Vec::new();
    let v = lw.expr(&tf.body, &mut body);
    // A body that ends in `return` or a trap has no value of its own. (The design wants a
    // "never" type here.)
    if ends(&body) {
    } else if tf.ret != Ty::Unit {
        let v = returned(&mut lw.f, v, &mut body);
        body.push(Stmt::Return(Some(v)));
    } else {
        lw.effect(v, &mut body);
    }
    body
}

/// `v` returned as `f`'s result type. A body domain the result names as its fresh `C`
/// (R02.9.3) is the body's own type until here: the value is held in a new local, then read as `C`.
pub(super) fn returned(f: &mut Frame, v: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
    if v.ty == *f.ret() {
        return v;
    }
    let (t, site) = (f.temp(v.ty.clone()), v.site);
    out.push(Stmt::Let(t, v));
    Expr {
        site,
        kind: EK::Copy(Place::Local(t)),
        ty: f.ret().clone(),
    }
}

fn flag(kind: EK<Ty>) -> Expr<Ty> {
    Expr {
        site: 0,
        kind,
        ty: Ty::Bool,
    }
}

/// A `for` counter's step, after setting the flag that ends a `lo..=hi` once it has been `hi`.
/// The step needs no check: it is from below `hi`, or from `hi` itself past the end the flag
/// has made, where it wraps unsigned, with no overflow in C++.
fn counter_step(var: Place<Ty>, h: usize, go: Option<usize>) -> Vec<Stmt<Ty>> {
    let read = |p: Place<Ty>| {
        Arg::Value(Expr {
            site: 0,
            kind: EK::Copy(p),
            ty: Ty::Int,
        })
    };
    let mut next = Vec::new();
    if let Some(go) = go {
        let left = EK::Intr(Intr::Ne, vec![read(var.clone()), read(Place::Local(h))], 0);
        next.push(Stmt::Assign(Place::Local(go), flag(left)));
    }
    let one = Arg::Value(Expr {
        site: 0,
        kind: EK::Int(1),
        ty: Ty::Int,
    });
    let step = Expr {
        site: 0,
        kind: EK::Intr(Intr::AddWrap, vec![read(var.clone()), one], 0),
        ty: Ty::Int,
    };
    next.push(Stmt::Assign(var, step));
    next
}
