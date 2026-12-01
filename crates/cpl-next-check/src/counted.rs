//! A domain's positions and a sequence's count read as `Int`s, and the domain a list's count
//! makes (R04.3.4, R04.4.30).
use super::*;
use cpl_next_decls::decls::Role;
use cpl_next_ops::intrinsic::{DomainOp, Intrinsic};

impl Infer<'_> {
    /// Two compared operands, an anonymous range's position (or `?` one) beside an `Int` (or
    /// `?Int`), both read as `Int`s: its positions are the `Int`s in it (R04.4.30).
    pub(super) fn compared_ints(&mut self, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        if self.anonymous_position(&l.ty) && self.int_or_optional(&r.ty) {
            return (self.int_read(l), r);
        }
        if self.anonymous_position(&r.ty) && self.int_or_optional(&l.ty) {
            return (l, self.int_read(r));
        }
        (l, r)
    }
    /// Whether `t` is an anonymous range's position, or `?` one.
    fn anonymous_position(&self, t: &Ty) -> bool {
        let inner = self.optional_of(t).unwrap_or_else(|| self.shallow(t));
        matches!(self.shallow(&inner), Ty::Dom(d) if self.domains[&d].anonymous())
    }
    fn int_or_optional(&self, t: &Ty) -> bool {
        let inner = self.optional_of(t).unwrap_or_else(|| self.shallow(t));
        self.shallow(&inner) == Ty::Int
    }
    /// An anonymous range's position as its `Int`; a `?` one as a `?Int`, mapped where present.
    fn int_read(&mut self, e: TExpr) -> TExpr {
        let Some(inner) = self.optional_of(&e.ty) else {
            return self.coerce(e, &Ty::Int);
        };
        let (span, int) = (e.span, self.optional_ty(Ty::Int));
        let (hold, flag, val) = self.opened(e, inner);
        let present = self.coerce(val, &Ty::Int);
        let present = self.some(present, int.clone());
        let absent = self.none_value(Some(&int), span);
        let kind = TK::If(Box::new(flag), Box::new(present), Box::new(absent));
        super::expr::block(
            hold,
            TExpr {
                kind,
                ty: int,
                span,
            },
        )
    }
    /// A position of a domain: of a declared one, or of a type parameter used as one.
    pub(super) fn is_position(&self, t: &Ty) -> bool {
        let (t, positions) = (self.shallow(t), self.rows.role_trait(Role::Positions));
        if let Ty::Param(i) = t {
            return (self.bound_traits(i).iter()).any(|b| Some(b.tr) == positions);
        }
        matches!(t, Ty::Dom(_))
    }
    /// A position's integer. On a type parameter that is its `Domain` impl's `dom_ord` member,
    /// reached here so the impl an instance runs is checked (R04.2.15).
    pub(super) fn position_int(&mut self, e: TExpr) -> TExpr {
        if matches!(self.shallow(&e.ty), Ty::Param(_)) {
            let items = self.items;
            let ord = (self.rows.role_trait(Role::Positions).iter())
                .flat_map(|tr| items.t(*tr).methods.values())
                .find(|&&m| items.f(m).intrinsic == Some(Intrinsic::Domain(DomainOp::Ord)));
            if let Some(&m) = ord {
                self.reach(m);
            }
        }
        TExpr {
            span: e.span,
            kind: TK::DomOrd(Box::new(e)),
            ty: Ty::Int,
        }
    }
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
