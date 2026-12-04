//! Struct, pack and union values.
use super::*;

impl Lw<'_> {
    pub(super) fn struct_lit(
        &mut self,
        e: &TExpr,
        fs: &[TExpr],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        self.make_struct(e, fs, false, out)
    }
    /// A variadic argument's values: a struct of them, built as a pack.
    pub(super) fn pack(&mut self, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        match &x.kind {
            TK::Struct(fs) => self.make_struct(x, fs, true, out),
            _ => self.expr(x, out),
        }
    }
    pub(super) fn variant(&mut self, i: usize, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> EK<Ty> {
        let v = self.expr(x, out);
        EK::MakeUnion(i, Box::new(v))
    }
    pub(super) fn tag(&mut self, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> EK<Ty> {
        EK::Tag(self.place(x, out))
    }
    /// A struct built from `fs`; `pack` when it is a variadic argument's (`TK::Pack`).
    pub(super) fn make_struct(
        &mut self,
        e: &TExpr,
        fs: &[TExpr],
        pack: bool,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let site = self.site(e.span);
        // A binding nothing can write and a place a pack reads are read where the struct is
        // made, so ownership can store them lent (`cpl_own::lent`).
        let held: Vec<bool> = (fs.iter())
            .map(|f| match f.kind {
                TK::Var(VarRef::Local(l)) => {
                    pack || !self.body.var_locals.get(l).copied().unwrap_or(true)
                }
                _ => pack && is_place(f),
            })
            .collect();
        let rest: Vec<&TExpr> = (fs.iter().zip(&held))
            .filter(|(_, h)| !**h)
            .map(|(f, _)| f)
            .collect();
        let mut rest = self.seq(&rest, out).into_iter();
        let mut xs = Vec::new();
        for (f, h) in fs.iter().zip(held) {
            match (h, rest.next()) {
                (false, Some(x)) => xs.push(x),
                (_, x) => {
                    rest = x.into_iter().chain(rest).collect::<Vec<_>>().into_iter();
                    let p = self.place(f, out);
                    xs.push(Expr {
                        site,
                        kind: EK::Copy(p),
                        ty: f.ty.clone(),
                    });
                }
            }
        }
        Expr {
            kind: EK::MakeStruct(xs),
            ty: e.ty.clone(),
            site,
        }
    }
}

/// Whether `e` names a place: a variable, or a field of one.
pub(super) fn is_place(e: &TExpr) -> bool {
    match &e.kind {
        TK::Var(_) => true,
        TK::Field(b, _) => is_place(b),
        _ => false,
    }
}
