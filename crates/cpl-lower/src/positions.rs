//! Domains and positions: a position's ordinal and integer, and a domain's membership tests.
//!
//! Their arithmetic wraps in every build: each result is a position's ordinal or integer, which
//! the position's type or the domain check beside it bounds, so there is no overflow to check.
use super::ops::out_of_range;
use super::*;

impl Lw<'_> {
    pub(super) fn ordinal(&mut self, site: Site, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let v = self.expr(x, out);
        let kind = match held(&x.ty) {
            Some(h) => EK::Intr(Intr::SubWrap, vec![Arg::Value(v), Arg::Value(h)], 0),
            None => v.kind,
        };
        Expr {
            site,
            kind,
            ty: Ty::Int,
        }
    }
    // A position is held as its ordinal; its integer is that plus the domain's start.
    pub(super) fn dom_ord(&mut self, site: Site, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let v = self.expr(x, out);
        let int = |kind| Expr {
            site,
            kind,
            ty: Ty::Int,
        };
        if matches!(x.ty, Ty::Int | Ty::Error(_)) {
            return int(v.kind);
        }
        // A parameter may be a domain that is a struct, as `Cut<D>`: its `ord` says it.
        use cpl_ir::ops::{DomainOp, Intrinsic};
        let ord = Some(Intrinsic::Domain(DomainOp::Ord));
        let member = match (&x.ty, self.items.role_trait(cpl_ty::roles::Role::Positions)) {
            (Ty::Param(_), Some(tr)) => (self.items.t(tr).methods.iter())
                .find(|&(_, &m)| self.items.f(m).intrinsic == ord)
                .map(|(&n, _)| (tr, n)),
            _ => None,
        };
        let v = match member {
            Some((tr, method)) => {
                let ord = Target::Trait {
                    tr,
                    args: Vec::new(),
                    method,
                    self_ty: x.ty.clone(),
                    ret: Ty::Int,
                    targs: Vec::new(),
                    sets: Vec::new(),
                    ctx: 0,
                };
                self.spill(int(EK::Call(ord, vec![Arg::Value(v)], site)), out)
            }
            _ => v,
        };
        let lo = Arg::Value(int(EK::DomLo(x.ty.clone())));
        let sum = int(EK::Intr(
            Intr::AddWrap,
            vec![Arg::Value(int(v.kind)), lo],
            0,
        ));
        self.spill(sum, out)
    }
    pub(super) fn dom_from(
        &mut self,
        e: &TExpr,
        site: Site,
        t: &Ty,
        x: &TExpr,
        kind: CheckKind,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let v = self.expr(x, out);
        let v = self.spill(v, out);
        let int = |kind| Expr {
            site,
            kind,
            ty: Ty::Int,
        };
        let op = |op, a: Expr<Ty>, b: Expr<Ty>, ty: Ty| Expr {
            site,
            kind: EK::Intr(op, vec![Arg::Value(a), Arg::Value(b)], 0),
            ty,
        };
        let check = |lw: &mut Self, cond: Expr<Ty>, out: &mut Vec<Stmt<Ty>>| {
            lw.checking(kind, out, |_, out| {
                out.push(Stmt::Check {
                    kind,
                    cond,
                    msg: out_of_range(kind).into(),
                    site,
                })
            })
        };
        let (lo, len) = (int(EK::DomLo(t.clone())), int(EK::DomLen(t.clone())));
        // With a position in the domain and `v` at or after the first, none of
        // the arithmetic below can overflow. The last position is worked out inside
        // its check, so a check the facts prove takes that arithmetic with it.
        check(
            self,
            op(Intr::Lt, int(EK::Int(0)), len.clone(), Ty::Bool),
            out,
        );
        check(self, op(Intr::Ge, v.clone(), lo.clone(), Ty::Bool), out);
        // The last position is exact arithmetic, not wrapped, so the facts can read the check.
        let last = op(Intr::Sub, len, int(EK::Int(1)), Ty::Int);
        let last = op(Intr::Add, lo.clone(), last, Ty::Int);
        check(self, op(Intr::Le, v.clone(), last, Ty::Bool), out);
        let ord = op(Intr::SubWrap, v, lo, Ty::Int);
        let ord = match held(t) {
            Some(h) => op(Intr::AddWrap, ord, h, Ty::Int),
            None => ord,
        };
        let ord = self.spill(ord, out);
        Expr {
            site,
            kind: ord.kind,
            ty,
        }
    }
    pub(super) fn cut_ord(
        &mut self,
        site: Site,
        t: &Ty,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let v = self.expr(x, out);
        let int = |kind| Expr {
            site,
            kind,
            ty: Ty::Int,
        };
        let op = |op, a: Expr<Ty>, b: Expr<Ty>, ty: Ty| Expr {
            site,
            kind: EK::Intr(op, vec![Arg::Value(a), Arg::Value(b)], 0),
            ty,
        };
        // Where `v - lo` wraps, the true difference is beyond every cut, and so is the wrapped one:
        // below 0, or above the largest Int less `lo`, which no `len` reaches.
        let ord = op(Intr::SubWrap, v, int(EK::DomLo(t.clone())), Ty::Int);
        let ord = self.spill(ord, out);
        let within = [
            op(Intr::Ge, ord.clone(), int(EK::Int(0)), Ty::Bool),
            op(Intr::Le, ord.clone(), int(EK::DomLen(t.clone())), Ty::Bool),
        ];
        self.checking(CheckKind::Domain, out, |_, out| {
            for cond in within {
                out.push(Stmt::Check {
                    kind: CheckKind::Domain,
                    cond,
                    msg: "cut outside the domain".into(),
                    site,
                });
            }
        });
        ord
    }
    pub(super) fn dom_has(
        &mut self,
        site: Site,
        t: &Ty,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let v = self.expr(x, out);
        let v = self.spill(v, out);
        let int = |kind| Expr {
            site,
            kind,
            ty: Ty::Int,
        };
        let op = |op, a: Expr<Ty>, b: Expr<Ty>, ty: Ty| Expr {
            site,
            kind: EK::Intr(op, vec![Arg::Value(a), Arg::Value(b)], 0),
            ty,
        };
        let (lo, len) = (int(EK::DomLo(t.clone())), int(EK::DomLen(t.clone())));
        // `v - lo` is read only once `v` is at or after the first. It may pass the largest Int
        // when `lo` is negative, but `Below` compares it unsigned, so the wrapped difference
        // answers exactly.
        let has = self.temp(Ty::Bool);
        out.push(Stmt::Let(
            has,
            op(Intr::Ge, v.clone(), lo.clone(), Ty::Bool),
        ));
        let ord = op(Intr::SubWrap, v, lo, Ty::Int);
        let within = op(Intr::Below, ord, len, Ty::Bool);
        let read = Expr {
            site,
            kind: EK::Copy(Place::Local(has)),
            ty: Ty::Bool,
        };
        let then = vec![Stmt::Assign(Place::Local(has), within)];
        out.push(Stmt::If(read.clone(), then, vec![]));
        read
    }
    pub(super) fn dom_nth(
        &mut self,
        e: &TExpr,
        site: Site,
        t: &Ty,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let v = self.expr(x, out);
        let v = self.spill(v, out);
        let len = Expr {
            site,
            kind: EK::DomLen(t.clone()),
            ty: Ty::Int,
        };
        let cond = Expr {
            site,
            kind: EK::Intr(Intr::Below, vec![Arg::Value(v.clone()), Arg::Value(len)], 0),
            ty: Ty::Bool,
        };
        self.checking(CheckKind::Domain, out, |_, out| {
            out.push(Stmt::Check {
                kind: CheckKind::Domain,
                cond,
                msg: "a position past the domain's end".into(),
                site,
            })
        });
        let kind = match held(t) {
            Some(h) => EK::Intr(Intr::AddWrap, vec![Arg::Value(v), Arg::Value(h)], 0),
            None => v.kind,
        };
        Expr { site, kind, ty }
    }
    pub(super) fn read_int(&mut self, e: &TExpr, site: Site, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = mk(EK::Intr(Intr::ReadInt, vec![], site));
        self.spill(v, out)
    }
}

/// What a position of `t` is held as, less its ordinal, when it may not be 0: a constant range's
/// first integer, or a type parameter's, which link knows (`EK::DomHeld`).
pub(super) fn held(t: &Ty) -> Option<Expr<Ty>> {
    let kind = match t {
        Ty::Param(_) => EK::DomHeld(t.clone()),
        Ty::Range(lo, _) if *lo != 0 => EK::Int(*lo),
        _ => return None,
    };
    Some(Expr {
        site: Default::default(),
        kind,
        ty: Ty::Int,
    })
}
