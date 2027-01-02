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
                _ => pack && deferred_field(f),
            })
            .collect();
        let mut s = self.seq_start();
        let fields: Vec<Field> = (fs.iter().zip(held))
            .map(|(f, h)| match h {
                true => Field::Held(f),
                false => Field::Value(self.push(&mut s, f, out, Self::expr)),
            })
            .collect();
        let mut done = s.finish();
        let xs = (fields.into_iter())
            .map(|f| match f {
                Field::Value(slot) => done.take(slot),
                Field::Held(f) => {
                    let p = self.place(f, out);
                    Expr {
                        site,
                        kind: EK::Copy(p),
                        ty: f.ty.clone(),
                    }
                }
            })
            .collect();
        Expr {
            kind: EK::MakeStruct(xs),
            ty: e.ty.clone(),
            site,
        }
    }
}

/// A struct's field as it is built: read where the struct is made, or an operand's value.
enum Field<'e> {
    Held(&'e TExpr),
    Value(super::place::Slot),
}

/// Walked fields, like plain fields, select a part without running user code.
fn deferred_field(e: &TExpr) -> bool {
    let mut root = e.field_root();
    while let TK::Walked(base, _) = &root.kind {
        root = base.field_root();
    }
    matches!(root.kind, TK::Var(_))
}
