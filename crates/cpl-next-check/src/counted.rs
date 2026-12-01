//! Counts read through the `@role(counted)` trait, and the domain a list's count makes.
use super::*;
use cpl_next_decls::decls::Role;

impl Infer<'_> {
    /// The domain of its own a list keys where `[D]T` is wanted and nothing fixed `D`: `0..` its
    /// length, the list held once in `out` and read as that hold (R04.8.10).
    pub(super) fn own_domain(&mut self, d: &Ty, list: TExpr, out: &mut Vec<TStmt>) -> TExpr {
        let span = list.span;
        let list = if matches!(list.kind, TK::Var(_)) {
            list
        } else {
            self.hold(list, "$listed", out)
        };
        let counted = self.rows.role_trait(Role::Counted);
        let Some(count) = counted.and_then(|tr| self.count_of(tr, list.clone(), out)) else {
            return list;
        };
        let zero = TExpr {
            kind: TK::Int(0),
            ty: Ty::Int,
            span,
        };
        let (lo, end, within) = self.typed_ends(zero, count, false);
        let i = self.declare_anonymous(lo, end, within, Shown::RunTimeEnds, span, out);
        self.unify(d, &Ty::Dom(i));
        list
    }
    /// `xs`'s count through its impl of the `@role(counted)` trait `tr`, `xs` read once in `out`.
    pub(super) fn count_of(
        &mut self,
        tr: TraitId,
        xs: TExpr,
        out: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        let (span, ty) = (xs.span, xs.ty.clone());
        let &(n, m) = self.methods.trait_fns(tr).first()?;
        let method = self.items.text(n);
        // A variable is read where it is; any other value is held first, so it runs once.
        let recv = if matches!(xs.kind, TK::Var(_)) {
            xs
        } else {
            let v = self.temp(&format!("$counted{}", self.dom_nth()), ty.clone());
            out.push(TStmt::Let(v, xs));
            TExpr {
                kind: TK::Var(v),
                ty: ty.clone(),
                span,
            }
        };
        self.reach(m);
        let r = decls::TraitRef { tr, args: vec![] };
        (self.b.obligations).push((ty.clone(), r.clone(), self.b.item.at(span), Origin::Bound));
        let kind = TK::CallTrait {
            ctx: self.trait_ctx(r.tr, method),
            tr: r,
            method: Sym::of(method),
            recv: Some(Box::new(TArg::Value(recv))),
            self_ty: Box::new(ty.clone()),
            targs: Box::new([]),
            sets: Box::default(),
            args: vec![],
        };
        let ty = self.trait_ret(m, vec![ty]);
        Some(TExpr { kind, ty, span })
    }
}
