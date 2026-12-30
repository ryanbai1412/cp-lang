//! The fns of core's `Domain` a range or domain value calls: positions to ordinals and counts.
use super::member::Called;
use super::range::DomainFn;
use super::*;
use cpl_ops::intrinsic::{DomainOp, Intrinsic};

impl Infer<'_> {
    /// The fn of core's `Domain` whose body is the intrinsic `op`.
    pub(super) fn domain_method(&self, op: DomainOp) -> Option<DomainFn> {
        let tr = self.rows.role_trait(Role::Positions)?;
        // In declaration order, so the fns it reads are the same each run.
        let (n, m) = (self.methods.trait_fns(tr).into_iter())
            .find(|&(_, m)| self.items.f(m).intrinsic == Some(Intrinsic::Domain(op)))?;
        let r = decls::TraitRef {
            tr,
            args: Vec::new(),
        };
        Some((r, self.items.text(n).to_string(), m))
    }
    /// `v.ord` of a value whose type implements `Domain`, through the trait.
    pub(super) fn ordinal(&mut self, v: TExpr, ord: &DomainFn) -> TExpr {
        let span = v.span;
        let (r, method, m) = ord.clone();
        self.reach(m);
        self.owe(v.ty.clone(), r.clone(), span, Origin::Bound);
        TExpr {
            kind: TK::CallTrait {
                ctx: self.trait_ctx(r.tr, &method),
                tr: r,
                method: Sym::of(&method),
                self_ty: Box::new(v.ty.clone()),
                targs: Box::default(),
                sets: Box::default(),
                recv: Some(Box::new(TArg::Value(v))),
                args: Vec::new(),
            },
            ty: Ty::Int,
            span,
        }
    }
    /// `D.count` of a type that implements `Domain`: its impl's, through the trait.
    pub(super) fn domain_count(&mut self, d: Ty, count: DomainFn, span: Span) -> TExpr {
        let (r, n, m) = count;
        self.b
            .close
            .obligations
            .push((d.clone(), r.clone(), self.b.item.at(span), Origin::Bound));
        let name = Called {
            id: None,
            text: &n,
            sym: self.syms.get(&n),
            span,
        };
        self.static_call(d, r, m, name, None, span)
    }
}
