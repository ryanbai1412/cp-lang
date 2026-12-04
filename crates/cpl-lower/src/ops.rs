//! Operators: lazy `and`/`or`, arithmetic with its checks, comparisons and conversions.
use super::*;

impl Lw<'_> {
    /// `l and r` or `l or r`: the right side runs only when the left does not decide.
    pub(super) fn lazy(
        &mut self,
        site: Site,
        op: BinOp,
        l: &TExpr,
        r: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let t = self.temp(Ty::Bool);
        let lv = self.expr(l, out);
        out.push(Stmt::Let(t, lv));
        let mut rs = Vec::new();
        let rv = self.expr(r, &mut rs);
        rs.push(Stmt::Assign(Place::Local(t), rv));
        let c = Expr {
            site,
            kind: EK::Copy(Place::Local(t)),
            ty: Ty::Bool,
        };
        if op == BinOp::And {
            out.push(Stmt::If(c.clone(), rs, vec![]));
        } else {
            out.push(Stmt::If(c.clone(), vec![], rs));
        }
        c
    }
    pub(super) fn bin(
        &mut self,
        e: &TExpr,
        site: Site,
        op: BinOp,
        l: &TExpr,
        r: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let i = match op {
            BinOp::And | BinOp::Or => return self.lazy(site, op, l, r, out),
            BinOp::Add => Ok(Intr::Add),
            BinOp::Sub => Ok(Intr::Sub),
            BinOp::Mul => Ok(Intr::Mul),
            BinOp::Div => Ok(Intr::Div),
            BinOp::Rem => Ok(Intr::Rem),
            BinOp::BitAnd => Ok(Intr::BitAnd),
            BinOp::BitOr => Ok(Intr::BitOr),
            BinOp::BitXor => Ok(Intr::BitXor),
            BinOp::Pow => Ok(Intr::Pow),
            BinOp::Shl => Ok(Intr::Shl),
            BinOp::Shr => Ok(Intr::Shr),
            // The checker keeps `??` after its own error.
            BinOp::Coalesce => Err(Unbuilt::Operator),
            BinOp::Spaceship => Err(Unbuilt::Bug(
                "`<=>` reaches lower; the checker types it as an error".into(),
            )),
        };
        let mk = |kind| at(e, site, kind);
        let [a, b] = self.seq([l, r], out);
        let i = i.unwrap_or_else(|u| {
            self.refuse_node(u, e);
            Intr::Add
        });
        // Where a check is off, the operation is the one defining its result (R09.3).
        let i = match e.ty == Ty::Int && !self.scope.kept.keeps(CheckName::Overflow) {
            true => i.wrapping(),
            false => i,
        };
        let unchecked_div =
            cpl_ir::ops::divides(i) && e.ty != Ty::F64 && !self.scope.kept.keeps(CheckName::Div);
        if unchecked_div {
            self.divided_or_0(i, a, b, e, site, out)
        } else {
            let v = mk(EK::Intr(i, vec![Arg::Value(a), Arg::Value(b)], site));
            self.spill(v, out)
        }
    }
    pub(super) fn cmp(
        &mut self,
        e: &TExpr,
        site: Site,
        op: CmpOp,
        l: &TExpr,
        r: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let [a, b] = self.seq([l, r], out);
        let i = match op {
            CmpOp::Eq => Intr::Eq,
            CmpOp::Ne => Intr::Ne,
            CmpOp::Lt => Intr::Lt,
            CmpOp::Le => Intr::Le,
            CmpOp::Gt => Intr::Gt,
            CmpOp::Ge => Intr::Ge,
            CmpOp::In | CmpOp::NotIn => {
                let what = "`in` reaches lower; the checker rewrites it as a search".to_string();
                self.refuse_node(Unbuilt::Bug(what), e);
                Intr::Ge
            }
        };
        mk(EK::Intr(i, vec![Arg::Value(a), Arg::Value(b)], site))
    }
    pub(super) fn char_of(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        mk(EK::Intr(Intr::CharOf, vec![Arg::Value(v)], site))
    }
    pub(super) fn code_of(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        mk(EK::Intr(Intr::CodeOf, vec![Arg::Value(v)], site))
    }
    pub(super) fn u64_of(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        mk(EK::Intr(Intr::ToU64, vec![Arg::Value(v)], site))
    }
    pub(super) fn i128_of(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        mk(EK::Intr(Intr::ToI128, vec![Arg::Value(v)], site))
    }
    pub(super) fn not(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        mk(EK::Intr(Intr::Not, vec![Arg::Value(v)], site))
    }
    pub(super) fn neg(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let v = self.expr(x, out);
        // Where `overflow` is off, `-x` is `0 - x` wrapped, as `a - b` is (R09.3.4).
        let v = match e.ty == Ty::Int && !self.scope.kept.keeps(CheckName::Overflow) {
            true => {
                let zero = Arg::Value(mk(EK::Int(0)));
                mk(EK::Intr(Intr::SubWrap, vec![zero, Arg::Value(v)], site))
            }
            false => mk(EK::Intr(Intr::Neg, vec![Arg::Value(v)], site)),
        };
        self.spill(v, out)
    }
    /// `a / b` or `a % b` where `div` checks are off: by zero it is 0 (R09.3.6), as IR every
    /// An integer widened to a wider one, read once.
    pub(super) fn widen(
        &mut self,
        e: &TExpr,
        site: Site,
        x: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let v = self.expr(x, out);
        let v = self.spill(v, out);
        at(e, site, EK::Widen(Box::new(v)))
    }
    /// backend runs alike. `b ^ b` is the zero of `b`'s type, and `b` itself the result then.
    pub(super) fn divided_or_0(
        &mut self,
        op: Intr,
        a: Expr<Ty>,
        b: Expr<Ty>,
        e: &TExpr,
        site: Site,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let b = self.spill(b, out);
        let ex = |kind, ty: Ty| Expr { site, kind, ty };
        let r = self.temp(ty.clone());
        out.push(Stmt::Let(r, b.clone()));
        let pair = |x: &Expr<Ty>, y: Expr<Ty>| vec![Arg::Value(x.clone()), Arg::Value(y)];
        let zero = ex(EK::Intr(Intr::BitXor, pair(&b, b.clone()), 0), ty.clone());
        let nonzero = ex(EK::Intr(Intr::Ne, pair(&b, zero), 0), Ty::Bool);
        let q = ex(EK::Intr(op, pair(&a, b), site), ty.clone());
        out.push(Stmt::If(
            nonzero,
            vec![Stmt::Assign(Place::Local(r), q)],
            vec![],
        ));
        ex(EK::Copy(Place::Local(r)), ty)
    }
}

/// What a failed bounds check of `kind` says.
pub(super) fn out_of_range(kind: CheckKind) -> &'static str {
    match kind {
        CheckKind::Key => "key outside the array",
        CheckKind::Domain
        | CheckKind::RangeStore
        | CheckKind::ReadRange
        | CheckKind::Assert
        | CheckKind::Unwrap
        | CheckKind::Todo
        | CheckKind::Untyped => "value outside the domain",
    }
}
